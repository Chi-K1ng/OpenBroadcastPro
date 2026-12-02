//! A loaded piece of audio. It is decoded in the background into memory at the engine's
//! rate so decks can start at once, jump anywhere, and look ahead for crossfade points.
use parking_lot::{Mutex, RwLock};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const SR: u32 = 44100;
pub const CHUNK: usize = 16384;
/// Length of one level-analysis window.
pub const WIN_MS: usize = 10;
pub const WIN: usize = SR as usize * WIN_MS / 1000;

pub struct Track {
    pub live: bool,
    chunks: RwLock<Vec<Arc<Vec<i16>>>>,
    pub frames: AtomicUsize,
    pub hint: AtomicUsize,
    pub done: AtomicBool,
    pub abandon: AtomicBool,
    pub error: Mutex<Option<String>>,
    pub levels: RwLock<Vec<f32>>,
    pub rate: AtomicU32,
    pub channels: AtomicU32,
    pub kbps: AtomicU32,
    bpm: Mutex<Option<f32>>,
}

impl Track {
    fn blank(live: bool) -> Track {
        Track {
            live,
            chunks: RwLock::new(vec![]),
            frames: AtomicUsize::new(0),
            hint: AtomicUsize::new(0),
            done: AtomicBool::new(false),
            abandon: AtomicBool::new(false),
            error: Mutex::new(None),
            levels: RwLock::new(vec![]),
            rate: AtomicU32::new(SR),
            channels: AtomicU32::new(2),
            kbps: AtomicU32::new(0),
            bpm: Mutex::new(None),
        }
    }

    pub fn open(path: &str) -> Arc<Track> {
        let url = path.starts_with("http://") || path.starts_with("https://");
        let t = Arc::new(Track::blank(url));
        let w = Arc::downgrade(&t);
        let p = path.to_string();
        std::thread::Builder::new()
            .name("decode".into())
            .spawn(move || {
                let t2 = match w.upgrade() {
                    Some(t) => t,
                    None => return,
                };
                let r = if url { decode_url(&t2, &p) } else { decode_file(&t2, &p) };
                if let Err(e) = r {
                    *t2.error.lock() = Some(e);
                }
                t2.done.store(true, Release);
            })
            .ok();
        t
    }

    /// Audio that already sits in memory (voice recordings).
    pub fn from_samples(s: &[i16]) -> Arc<Track> {
        let t = Track::blank(false);
        let mut p = Pusher::new(&t);
        for f in s.chunks_exact(2) {
            p.frame(f[0], f[1]);
        }
        p.finish();
        t.done.store(true, Release);
        Arc::new(t)
    }

    pub fn len(&self) -> usize {
        self.frames.load(Acquire)
    }
    /// Best known duration in frames.
    pub fn total(&self) -> usize {
        if self.done.load(Acquire) {
            self.len()
        } else {
            self.len().max(self.hint.load(Relaxed))
        }
    }
    pub fn is_done(&self) -> bool {
        self.done.load(Acquire)
    }
    pub fn failed(&self) -> bool {
        self.is_done() && self.len() == 0
    }

    pub fn reader(&self) -> Reader<'_> {
        Reader { t: self, idx: usize::MAX, cur: None }
    }

    /// Drops audio of an endless stream that has already been played.
    pub fn release_before(&self, frame: usize) {
        let k = frame / CHUNK;
        let mut c = self.chunks.write();
        for i in (0..k.min(c.len())).rev() {
            if c[i].is_empty() {
                break;
            }
            c[i] = Arc::new(vec![]);
        }
    }

    /// Loud windows, with lone clicks of up to `blip` ms left out (see MECHANICS.md, gap killer).
    fn loud(&self, db: f32, blip: u32) -> Vec<bool> {
        let g = 10f32.powf(db / 20.0);
        let mut v: Vec<bool> = self.levels.read().iter().map(|x| *x >= g).collect();
        if blip == 0 {
            return v;
        }
        // A click can straddle two windows; it counts as lone with 100 ms of quiet around it.
        let most = (blip as usize).div_ceil(WIN_MS) + 1;
        let quiet = 100 / WIN_MS;
        let mut i = 0;
        while i < v.len() {
            if !v[i] {
                i += 1;
                continue;
            }
            let mut e = i;
            while e < v.len() && v[e] {
                e += 1;
            }
            let before = v[i.saturating_sub(quiet)..i].iter().all(|x| !x);
            let after = v[e..(e + quiet).min(v.len())].iter().all(|x| !x);
            if e - i <= most && before && after {
                v[i..e].fill(false);
            }
            i = e;
        }
        v
    }
    /// First frame that is louder than `db`.
    pub fn front(&self, db: f32, blip: u32) -> usize {
        match self.loud(db, blip).iter().position(|v| *v) {
            Some(i) => i.saturating_sub(1) * WIN,
            None => 0,
        }
    }
    /// End of the last window that is louder than `db`. Only meaningful once decoded.
    pub fn back(&self, db: f32, blip: u32) -> usize {
        match self.loud(db, blip).iter().rposition(|v| *v) {
            Some(i) => ((i + 1) * WIN).min(self.len()),
            None => self.len(),
        }
    }
    /// Start of the first silence longer than `secs` (in frames), if there is one.
    pub fn long_gap(&self, db: f32, secs: u32) -> Option<usize> {
        let g = 10f32.powf(db / 20.0);
        let need = (secs as usize * SR as usize) / WIN;
        let l = self.levels.read();
        let mut run = 0;
        for (i, v) in l.iter().enumerate() {
            if *v < g {
                run += 1;
                if run >= need.max(1) && i > need {
                    return Some((i + 1 - run) * WIN);
                }
            } else {
                run = 0;
            }
        }
        None
    }
    /// `n` peak values covering the whole track, for the waveform strip.
    pub fn wave(&self, n: usize) -> Vec<f32> {
        let l = self.levels.read();
        let total = (self.total() / WIN).max(1);
        (0..n)
            .map(|i| {
                let a = i * total / n;
                let b = ((i + 1) * total / n).max(a + 1);
                l.iter().skip(a).take(b - a).cloned().fold(0.0, f32::max)
            })
            .collect()
    }

    /// Beats per minute from the rhythm of the loudness changes; None until known.
    pub fn bpm(&self) -> Option<f32> {
        if let Some(b) = *self.bpm.lock() {
            return Some(b);
        }
        if !self.is_done() {
            return None;
        }
        let b = self.detect_bpm();
        *self.bpm.lock() = Some(b);
        Some(b)
    }
    fn detect_bpm(&self) -> f32 {
        // Energy onsets at 441-frame hops over up to 60 s from a third of the way in.
        let hop = 441usize;
        let total = self.len() / hop;
        if total < 1500 {
            return 0.0;
        }
        let n = total.min(6000);
        let start = (total - n) / 3;
        let mut r = self.reader();
        let mut env = Vec::with_capacity(n);
        let (mut lp, mut prev) = (0f32, 0f32);
        for k in 0..n {
            let mut e = 0.0;
            for i in (0..hop).step_by(2) {
                let (a, b) = r.get((start + k) * hop + i);
                lp += 0.06 * ((a + b) * 0.5 - lp);
                e += lp * lp;
            }
            let e = (e / hop as f32).sqrt();
            env.push((e - prev).max(0.0));
            prev = e;
        }
        let m = env.iter().sum::<f32>() / n as f32;
        env.iter_mut().for_each(|v| *v -= m);
        let fps = SR as f32 / hop as f32;
        let mut best = (0.0f32, 0.0f32);
        let mut bpm = 70.0f32;
        while bpm < 180.0 {
            let lag = fps * 60.0 / bpm;
            let mut s = 0.0;
            for mult in [1.0f32, 2.0, 4.0] {
                let l = lag * mult;
                let li = l as usize;
                let fr = l - li as f32;
                if li + 1 >= n {
                    break;
                }
                let mut c = 0.0;
                for i in 0..n - li - 1 {
                    c += env[i] * (env[i + li] * (1.0 - fr) + env[i + li + 1] * fr);
                }
                s += c / (n - li) as f32;
            }
            // Prefer ordinary tempos.
            let w = 1.0 - ((bpm - 118.0) / 180.0).powi(2);
            if s * w > best.0 {
                best = (s * w, bpm);
            }
            bpm += 0.25;
        }
        best.1
    }
}

pub struct Reader<'a> {
    t: &'a Track,
    idx: usize,
    cur: Option<Arc<Vec<i16>>>,
}
impl Reader<'_> {
    #[inline]
    pub fn get(&mut self, f: usize) -> (f32, f32) {
        let c = f / CHUNK;
        if c != self.idx || self.cur.is_none() {
            self.cur = self.t.chunks.read().get(c).cloned();
            self.idx = c;
        }
        match &self.cur {
            Some(v) => {
                let i = (f % CHUNK) * 2;
                if i + 1 < v.len() {
                    (v[i] as f32 / 32768.0, v[i + 1] as f32 / 32768.0)
                } else {
                    (0.0, 0.0)
                }
            }
            None => (0.0, 0.0),
        }
    }
    #[inline]
    pub fn at(&mut self, p: f64) -> (f32, f32) {
        if p < 0.0 {
            return (0.0, 0.0);
        }
        let i = p as usize;
        let fr = (p - i as f64) as f32;
        let a = self.get(i);
        if fr < 1e-6 {
            return a;
        }
        let b = self.get(i + 1);
        (a.0 + (b.0 - a.0) * fr, a.1 + (b.1 - a.1) * fr)
    }
}

struct Pusher<'a> {
    t: &'a Track,
    buf: Vec<i16>,
    peak: i32,
    n: usize,
    lv: Vec<f32>,
}
impl<'a> Pusher<'a> {
    fn new(t: &'a Track) -> Self {
        Pusher { t, buf: Vec::with_capacity(CHUNK * 2), peak: 0, n: 0, lv: vec![] }
    }
    #[inline]
    fn frame(&mut self, l: i16, r: i16) {
        self.buf.push(l);
        self.buf.push(r);
        self.peak = self.peak.max((l as i32).abs()).max((r as i32).abs());
        self.n += 1;
        if self.n == WIN {
            self.lv.push(self.peak as f32 / 32768.0);
            self.peak = 0;
            self.n = 0;
        }
        if self.buf.len() == CHUNK * 2 {
            self.flush();
        }
    }
    fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let n = self.buf.len() / 2;
        let b = std::mem::replace(&mut self.buf, Vec::with_capacity(CHUNK * 2));
        self.t.chunks.write().push(Arc::new(b));
        self.t.levels.write().append(&mut self.lv);
        self.t.frames.fetch_add(n, AcqRel);
    }
    fn finish(&mut self) {
        if self.n > 0 {
            self.lv.push(self.peak as f32 / 32768.0);
        }
        self.flush();
    }
}

/// Converts any rate to the engine's rate (cubic interpolation).
pub struct Resampler {
    ratio: f64,
    pos: f64,
    h: [(f32, f32); 4],
}
impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Resampler { ratio: from as f64 / to as f64, pos: 0.0, h: [(0.0, 0.0); 4] }
    }
    #[inline]
    pub fn push(&mut self, l: f32, r: f32, mut out: impl FnMut(f32, f32)) {
        if (self.ratio - 1.0).abs() < 1e-9 {
            out(l, r);
            return;
        }
        self.h = [self.h[1], self.h[2], self.h[3], (l, r)];
        while self.pos < 1.0 {
            let t = self.pos as f32;
            let c = |a: f32, b: f32, c: f32, d: f32| {
                let k0 = b;
                let k1 = 0.5 * (c - a);
                let k2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
                let k3 = 0.5 * (d - a) + 1.5 * (b - c);
                ((k3 * t + k2) * t + k1) * t + k0
            };
            out(
                c(self.h[0].0, self.h[1].0, self.h[2].0, self.h[3].0),
                c(self.h[0].1, self.h[1].1, self.h[2].1, self.h[3].1),
            );
            self.pos += self.ratio;
        }
        self.pos -= 1.0;
    }
}

struct HttpSource {
    r: Box<dyn Read + Send + Sync>,
}
impl Read for HttpSource {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.r.read(b)
    }
}
impl Seek for HttpSource {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "stream"))
    }
}
impl MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

fn decode_url(t: &Arc<Track>, url: &str) -> Result<(), String> {
    let a = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .build();
    let r = a.get(url).set("User-Agent", "StudioBroadcaster/1.0").call().map_err(|e| e.to_string())?;
    let mut h = Hint::new();
    h.with_extension(match r.content_type() {
        "audio/aac" | "audio/aacp" => "aac",
        "application/ogg" | "audio/ogg" => "ogg",
        "audio/flac" => "flac",
        "audio/wav" | "audio/x-wav" => "wav",
        _ => "mp3",
    });
    if let Some(n) = r.header("content-length").and_then(|s| s.parse::<u64>().ok()) {
        t.hint.store((n / 16000 * SR as u64) as usize, Relaxed);
    }
    let s = HttpSource { r: Box::new(r.into_reader()) };
    decode(t, MediaSourceStream::new(Box::new(s), Default::default()), h, None)
}

fn decode_file(t: &Arc<Track>, p: &str) -> Result<(), String> {
    let f = File::open(p).map_err(|e| e.to_string())?;
    let len = f.metadata().map(|m| m.len()).ok();
    let mut h = Hint::new();
    if let Some(e) = std::path::Path::new(p).extension().and_then(|e| e.to_str()) {
        h.with_extension(&e.to_lowercase());
    }
    decode(t, MediaSourceStream::new(Box::new(f), Default::default()), h, len)
}

fn decode(t: &Arc<Track>, mss: MediaSourceStream, hint: Hint, bytes: Option<u64>) -> Result<(), String> {
    let pr = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions { enable_gapless: true, ..Default::default() },
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("not a playable file ({e})"))?;
    let mut fmt = pr.format;
    let tr = fmt
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .or(fmt.tracks().first())
        .ok_or("no audio in file")?;
    let id = tr.id;
    let cp = tr.codec_params.clone();
    let mut dec = symphonia::default::get_codecs()
        .make(&cp, &DecoderOptions::default())
        .map_err(|e| format!("format not supported ({e})"))?;
    if let (Some(n), Some(sr)) = (cp.n_frames, cp.sample_rate) {
        t.hint.store((n as f64 * SR as f64 / sr as f64) as usize, Relaxed);
        if let Some(b) = bytes {
            if n > 0 {
                t.kbps.store((b as f64 * 8.0 * sr as f64 / n as f64 / 1000.0).round() as u32, Relaxed);
            }
        }
    }
    let mut rs: Option<(u32, Resampler)> = None;
    let mut p = Pusher::new(t);
    let mut sb: Option<(SampleBuffer<f32>, u64)> = None;
    let mut bad = 0;
    loop {
        if t.abandon.load(Relaxed) || Arc::strong_count(t) <= 1 {
            break;
        }
        let pk = match fmt.next_packet() {
            Ok(p) => p,
            Err(_) => break,
        };
        if pk.track_id() != id {
            continue;
        }
        let ab = match dec.decode(&pk) {
            Ok(a) => a,
            Err(symphonia::core::errors::Error::DecodeError(_)) if bad < 500 => {
                bad += 1;
                continue;
            }
            Err(_) => break,
        };
        let spec = *ab.spec();
        let ch = spec.channels.count().max(1);
        if rs.as_ref().map(|r| r.0) != Some(spec.rate) {
            rs = Some((spec.rate, Resampler::new(spec.rate, SR)));
            t.rate.store(spec.rate, Relaxed);
            t.channels.store(ch as u32, Relaxed);
        }
        let cap = ab.capacity() as u64;
        if sb.as_ref().map(|s| s.1 < cap).unwrap_or(true) {
            sb = Some((SampleBuffer::new(cap, spec), cap));
        }
        let b = &mut sb.as_mut().unwrap().0;
        b.copy_interleaved_ref(ab);
        let r = &mut rs.as_mut().unwrap().1;
        for f in b.samples().chunks_exact(ch) {
            let (l, rr) = if ch == 1 { (f[0], f[0]) } else { (f[0], f[1]) };
            r.push(l, rr, |a, b| {
                p.frame((a.clamp(-1.0, 1.0) * 32767.0) as i16, (b.clamp(-1.0, 1.0) * 32767.0) as i16)
            });
        }
        // A web stream never ends: keep about ten minutes ahead at most and wait for playback.
        if t.live && p.t.len() > SR as usize * 3600 * 48 {
            break;
        }
    }
    p.finish();
    if t.kbps.load(Relaxed) == 0 {
        if let Some(b) = bytes {
            let secs = t.len() as f64 / SR as f64;
            if secs > 0.0 {
                t.kbps.store((b as f64 * 8.0 / secs / 1000.0).round() as u32, Relaxed);
            }
        }
    }
    if t.len() == 0 {
        return Err("no sound could be read".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_killer_skips_blips() {
        // 1 s silence with a 5 ms click at 0.3 s, 2 s of sound, 1 s silence with a click at its middle.
        let mut v = vec![0i16; SR as usize * 4 * 2];
        let mut put = |from: f64, to: f64| {
            for f in (from * SR as f64) as usize..(to * SR as f64) as usize {
                v[f * 2] = 20000;
                v[f * 2 + 1] = 20000;
            }
        };
        put(0.3, 0.305);
        put(1.0, 3.0);
        put(3.5, 3.505);
        let t = Track::from_samples(&v);
        let s = |f: usize| f as f64 / SR as f64;
        assert!((s(t.front(-20.0, 10)) - 1.0).abs() < 0.03 && (s(t.back(-24.0, 10)) - 3.0).abs() < 0.03);
        assert!(s(t.front(-20.0, 0)) < 0.31 && s(t.back(-24.0, 0)) > 3.49);
    }
}
