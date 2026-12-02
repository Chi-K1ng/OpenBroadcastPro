//! Ogg Vorbis encoding. A new song starts a new chained stream so its title travels with the sound.
use crate::config::EncCfg;
use crate::track::{Resampler, SR};
use parking_lot::Mutex;
use std::io::Write;
use std::num::{NonZeroU32, NonZeroU8};
use std::sync::Arc;
use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoder, VorbisEncoderBuilder};

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);
impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub struct Ogg {
    e: Option<VorbisEncoder<Buf>>,
    out: Buf,
    rate: u32,
    mono: bool,
    kbps: u32,
    serial: i32,
    rs: Resampler,
    l: Vec<f32>,
    r: Vec<f32>,
}
impl Ogg {
    pub fn new(c: &EncCfg, title: Option<(String, String)>) -> Result<Ogg, String> {
        let mut o = Ogg { e: None, out: Buf::default(), rate: c.samplerate, mono: c.mono, kbps: c.bitrate, serial: (c.id as i32) & 0x3fff_ffff, rs: Resampler::new(SR, c.samplerate), l: vec![], r: vec![] };
        o.open(title)?;
        Ok(o)
    }
    fn open(&mut self, title: Option<(String, String)>) -> Result<(), String> {
        self.serial = self.serial.wrapping_add(1);
        let rate = NonZeroU32::new(self.rate).ok_or("bad sampling rate")?;
        let ch = NonZeroU8::new(if self.mono { 1 } else { 2 }).ok_or("bad channels")?;
        let mut b = VorbisEncoderBuilder::new_with_serial(rate, ch, self.out.clone(), self.serial);
        let br = NonZeroU32::new(self.kbps.max(32) * 1000).ok_or("bad bitrate")?;
        b.bitrate_management_strategy(VorbisBitrateManagementStrategy::Abr { average_bitrate: br });
        if let Some((a, t)) = title {
            if !a.is_empty() {
                let _ = b.comment_tag("ARTIST", a);
            }
            let _ = b.comment_tag("TITLE", t);
        }
        let _ = b.comment_tag("ENCODER", "Open Broadcast Pro");
        self.e = Some(b.build().map_err(|e| format!("Ogg Vorbis settings: {e}"))?);
        Ok(())
    }
    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut *self.out.0.lock())
    }
    pub fn encode(&mut self, s: &[i16]) -> Result<Vec<u8>, String> {
        let (l, r) = (&mut self.l, &mut self.r);
        for f in s.chunks_exact(2) {
            self.rs.push(f[0] as f32 / 32768.0, f[1] as f32 / 32768.0, |a, b| {
                l.push(a);
                r.push(b);
            });
        }
        if self.l.len() >= 2048 {
            let e = self.e.as_mut().ok_or("encoder closed")?;
            let r = if self.mono {
                let m: Vec<f32> = self.l.iter().zip(&self.r).map(|(a, b)| (a + b) * 0.5).collect();
                e.encode_audio_block([m])
            } else {
                e.encode_audio_block([&self.l, &self.r])
            };
            r.map_err(|e| format!("encoding failed ({e})"))?;
            self.l.clear();
            self.r.clear();
        }
        Ok(self.take())
    }
    /// Ends the current stream and starts a new one carrying the new title.
    pub fn retitle(&mut self, artist: String, title: String) -> Result<Vec<u8>, String> {
        if let Some(e) = self.e.take() {
            e.finish().map_err(|e| e.to_string())?;
        }
        self.open(Some((artist, title)))?;
        Ok(self.take())
    }
    pub fn finish(&mut self) -> Vec<u8> {
        if let Some(e) = self.e.take() {
            let _ = e.finish();
        }
        self.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_song_starts_a_new_stream() {
        let mut o = Ogg::new(&EncCfg { kind: crate::config::EncKind::Ogg, ..Default::default() }, Some(("A".into(), "One".into()))).unwrap();
        let tone: Vec<i16> = (0..44100 * 2).map(|i| ((i as f32 * 0.03).sin() * 9000.0) as i16).collect();
        let mut out = o.encode(&tone).unwrap();
        out.extend(o.retitle("B".into(), "Two".into()).unwrap());
        out.extend(o.encode(&tone).unwrap());
        out.extend(o.finish());
        let pages = out.windows(4).filter(|w| w == b"OggS").count();
        let heads = out.windows(7).filter(|w| w == b"\x01vorbis").count();
        assert!(pages > 4 && heads == 2, "{pages} pages, {heads} streams");
        assert!(out.windows(9).any(|w| w == b"TITLE=Two"));
    }
}
