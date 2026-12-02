//! AAC encoding with the encoder that ships with Windows (Media Foundation), as ADTS frames
//! that streaming servers and players accept directly.
use crate::config::EncCfg;
use crate::track::{Resampler, SR};

pub const RATES: [u32; 2] = [44100, 48000];
/// The Windows AAC encoder offers these average bitrates (kbps).
pub const BITRATES: [u32; 4] = [96, 128, 160, 192];

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::*;

    pub struct Aac {
        t: IMFTransform,
        rs: Resampler,
        ch: usize,
        rate: u32,
        buf: Vec<i16>,
        time: i64,
    }
    // The encoder is created, used and dropped on the encoder's own thread.
    unsafe impl Send for Aac {}

    fn e(w: windows::core::Error) -> String {
        format!("Windows AAC encoder: {}", w.message())
    }
    impl Aac {
        pub fn new(c: &EncCfg) -> Result<Aac, String> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(e)?;
                let want = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: MFAudioFormat_AAC };
                let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
                let mut n = 0u32;
                MFTEnumEx(MFT_CATEGORY_AUDIO_ENCODER, MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER, None, Some(&want), &mut list, &mut n).map_err(e)?;
                if n == 0 || list.is_null() {
                    return Err("this copy of Windows has no AAC encoder".into());
                }
                let acts = std::slice::from_raw_parts_mut(list, n as usize);
                let first = acts[0].clone();
                for a in acts.iter_mut() {
                    a.take();
                }
                CoTaskMemFree(Some(list as *const _));
                let t: IMFTransform = first.ok_or("no AAC encoder")?.ActivateObject().map_err(e)?;
                let rate = if RATES.contains(&c.samplerate) { c.samplerate } else { 44100 };
                let ch: u32 = if c.mono { 1 } else { 2 };
                let kbps = if BITRATES.contains(&c.bitrate) { c.bitrate } else { 128 };
                let o = MFCreateMediaType().map_err(e)?;
                o.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
                o.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).map_err(e)?;
                o.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(e)?;
                o.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate).map_err(e)?;
                o.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch).map_err(e)?;
                o.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, kbps * 1000 / 8).map_err(e)?;
                o.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 1).map_err(e)?; // ADTS
                t.SetOutputType(0, &o, 0).map_err(e)?;
                let i = MFCreateMediaType().map_err(e)?;
                i.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
                i.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(e)?;
                i.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(e)?;
                i.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate).map_err(e)?;
                i.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch).map_err(e)?;
                i.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, ch * 2).map_err(e)?;
                i.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * ch * 2).map_err(e)?;
                t.SetInputType(0, &i, 0).map_err(e)?;
                t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(e)?;
                t.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(e)?;
                Ok(Aac { t, rs: Resampler::new(SR, rate), ch: ch as usize, rate, buf: vec![], time: 0 })
            }
        }
        fn pull(&mut self, out: &mut Vec<u8>) -> Result<(), String> {
            unsafe {
                loop {
                    let info = self.t.GetOutputStreamInfo(0).map_err(e)?;
                    let size = info.cbSize.max(8192);
                    let b = MFCreateMemoryBuffer(size).map_err(e)?;
                    let s = MFCreateSample().map_err(e)?;
                    s.AddBuffer(&b).map_err(e)?;
                    let mut db = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: std::mem::ManuallyDrop::new(Some(s.clone())), dwStatus: 0, pEvents: std::mem::ManuallyDrop::new(None) }];
                    let mut status = 0u32;
                    let r = self.t.ProcessOutput(0, &mut db, &mut status);
                    std::mem::ManuallyDrop::drop(&mut db[0].pSample);
                    std::mem::ManuallyDrop::drop(&mut db[0].pEvents);
                    match r {
                        Err(x) if x.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                        Err(x) => return Err(e(x)),
                        Ok(()) => {}
                    }
                    let c = s.ConvertToContiguousBuffer().map_err(e)?;
                    let mut p: *mut u8 = std::ptr::null_mut();
                    let mut len = 0u32;
                    c.Lock(&mut p, None, Some(&mut len)).map_err(e)?;
                    out.extend_from_slice(std::slice::from_raw_parts(p, len as usize));
                    c.Unlock().map_err(e)?;
                }
            }
        }
        fn push(&mut self, pcm: &[i16]) -> Result<Vec<u8>, String> {
            let mut out = vec![];
            unsafe {
                let bytes = pcm.len() * 2;
                let b = MFCreateMemoryBuffer(bytes as u32).map_err(e)?;
                let mut p: *mut u8 = std::ptr::null_mut();
                b.Lock(&mut p, None, None).map_err(e)?;
                std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, p, bytes);
                b.Unlock().map_err(e)?;
                b.SetCurrentLength(bytes as u32).map_err(e)?;
                let s = MFCreateSample().map_err(e)?;
                s.AddBuffer(&b).map_err(e)?;
                let frames = (pcm.len() / self.ch) as i64;
                let dur = frames * 10_000_000 / self.rate as i64;
                s.SetSampleTime(self.time).map_err(e)?;
                s.SetSampleDuration(dur).map_err(e)?;
                self.time += dur;
                loop {
                    match self.t.ProcessInput(0, &s, 0) {
                        Ok(()) => break,
                        Err(x) if x.code() == MF_E_NOTACCEPTING => self.pull(&mut out)?,
                        Err(x) => return Err(e(x)),
                    }
                }
            }
            self.pull(&mut out)?;
            Ok(out)
        }
        pub fn encode(&mut self, s: &[i16]) -> Result<Vec<u8>, String> {
            let (buf, mono) = (&mut self.buf, self.ch == 1);
            for f in s.chunks_exact(2) {
                self.rs.push(f[0] as f32, f[1] as f32, |l, r| {
                    if mono {
                        buf.push(((l + r) * 0.5).clamp(-32768.0, 32767.0) as i16);
                    } else {
                        buf.push(l.clamp(-32768.0, 32767.0) as i16);
                        buf.push(r.clamp(-32768.0, 32767.0) as i16);
                    }
                });
            }
            if self.buf.len() < 1024 * self.ch * 4 {
                return Ok(vec![]);
            }
            let pcm = std::mem::take(&mut self.buf);
            self.push(&pcm)
        }
        pub fn finish(&mut self) -> Vec<u8> {
            let mut out = vec![];
            let pcm = std::mem::take(&mut self.buf);
            if !pcm.is_empty() {
                if let Ok(o) = self.push(&pcm) {
                    out = o;
                }
            }
            unsafe {
                let _ = self.t.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                let _ = self.t.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
            }
            let _ = self.pull(&mut out);
            out
        }
    }
    impl Drop for Aac {
        fn drop(&mut self) {
            unsafe {
                let _ = self.t.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            }
        }
    }
}
#[cfg(windows)]
pub use imp::Aac;

#[cfg(not(windows))]
pub struct Aac;
#[cfg(not(windows))]
impl Aac {
    pub fn new(_: &EncCfg) -> Result<Aac, String> {
        Err("AAC needs Windows".into())
    }
    pub fn encode(&mut self, _: &[i16]) -> Result<Vec<u8>, String> {
        Ok(vec![])
    }
    pub fn finish(&mut self) -> Vec<u8> {
        vec![]
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::config::EncKind;
    #[test]
    fn encodes_adts() {
        let mut a = Aac::new(&EncCfg { kind: EncKind::Aac, bitrate: 128, ..Default::default() }).unwrap();
        let tone: Vec<i16> = (0..44100 * 2 * 2).map(|i| (((i / 2) as f32 * 0.04).sin() * 9000.0) as i16).collect();
        let mut out = vec![];
        for c in tone.chunks(882) {
            out.extend(a.encode(c).unwrap());
        }
        out.extend(a.finish());
        assert!(out.len() > 20_000, "{} bytes", out.len());
        assert!(out[0] == 0xFF && out[1] & 0xF0 == 0xF0, "ADTS frames");
    }
}
