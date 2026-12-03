//! The sound engine: decks, sound effects and microphone mixed to the air and cue outputs.
//! One thread mixes 10 ms blocks; device callbacks only pull from small buffers.
use crate::dsp::*;
use crate::track::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BLOCK: usize = 441;
pub const DECKS: usize = 5;
pub const DECK_NAMES: [&str; DECKS] = ["Deck A", "Deck B", "Aux 1", "Aux 2", "Aux 3"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum St {
    Empty,
    Stopped,
    Playing,
    Paused,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After {
    Nothing,
    Stop,
    Pause,
    Eject,
}
#[derive(Clone)]
pub struct Fade {
    pub inn: bool,
    pub total: usize,
    pub at: usize,
    pub level: f32,
    pub curve: Curve,
    pub after: After,
}
#[derive(Clone)]
pub enum Source {
    None,
    Track(Arc<Track>),
    Mic,
}

pub struct Deck {
    pub src: Source,
    pub song: Option<u64>,
    pub title: String,
    pub artist: String,
    pub picture: String,
    pub request: Option<u64>,
    pub state: St,
    pub pos: f64,
    pub vol: f32,
    pub pitch: f32,
    pub tempo: f32,
    pub air: bool,
    pub cue: bool,
    pub looped: bool,
    pub gain: f32,
    pub fade: Option<Fade>,
    pub fade_gain: f32,
    pub xgain: f32,
    pub eq_set: EqSet,
    pub agc_set: AgcSet,
    eq: Eq,
    agc: Agc,
    st: Stretch,
    pub vu: [f32; 2],
    pub start: Option<usize>,
    pub intro: usize,
    pub outro: Option<usize>,
    pub end: Option<usize>,
    pub xfade: Option<usize>,
    pub bpm: f32,
    pub kind: char,
    pub has_started: bool,
    pub next_started: bool,
    pub ended: bool,
    pub kbps: u32,
    pub mic_left: Option<usize>,
}
impl Deck {
    fn new() -> Self {
        Deck {
            src: Source::None,
            song: None,
            title: String::new(),
            artist: String::new(),
            picture: String::new(),
            request: None,
            state: St::Empty,
            pos: 0.0,
            vol: 255.0,
            pitch: 0.0,
            tempo: 0.0,
            air: true,
            cue: false,
            looped: false,
            gain: 0.0,
            fade: None,
            fade_gain: 1.0,
            xgain: 1.0,
            eq_set: EqSet::default(),
            agc_set: AgcSet { on: false, ..Default::default() },
            eq: Eq::default(),
            agc: Agc::default(),
            st: Stretch::default(),
            vu: [0.0; 2],
            start: None,
            intro: 0,
            outro: None,
            end: None,
            xfade: None,
            bpm: 0.0,
            kind: 'S',
            has_started: false,
            next_started: false,
            ended: false,
            kbps: 0,
            mic_left: None,
        }
    }
    pub fn track(&self) -> Option<&Arc<Track>> {
        match &self.src {
            Source::Track(t) => Some(t),
            _ => None,
        }
    }
    pub fn rate(&self) -> f64 {
        1.0 + self.tempo as f64 / 100.0 + self.pitch as f64 / 100.0
    }
    pub fn live(&self) -> bool {
        match &self.src {
            Source::Mic => true,
            Source::Track(t) => t.live && !t.is_done(),
            _ => false,
        }
    }
    /// Where the song ends, in frames.
    pub fn end_frame(&self) -> usize {
        match &self.src {
            Source::Track(t) => {
                let n = t.total();
                self.end.unwrap_or(n).min(n)
            }
            Source::Mic => self.mic_left.unwrap_or(0),
            _ => 0,
        }
    }
    pub fn start_frame(&self) -> usize {
        self.start.unwrap_or(0)
    }
    pub fn cur_s(&self) -> f64 {
        (self.pos - self.start_frame() as f64).max(0.0) / SR as f64
    }
    pub fn dur_s(&self) -> f64 {
        self.end_frame().saturating_sub(self.start_frame()) as f64 / SR as f64
    }
    pub fn rem_s(&self) -> f64 {
        (self.end_frame() as f64 - self.pos).max(0.0) / SR as f64
    }
    pub fn loaded(&self) -> bool {
        !matches!(self.src, Source::None)
    }
    pub fn active(&self) -> bool {
        self.state == St::Playing || self.state == St::Paused
    }
    pub fn seek(&mut self, f: f64) {
        self.pos = f.max(0.0);
        self.st.reset();
        self.ended = false;
    }
    pub fn load(&mut self, src: Source, title: &str, artist: &str) {
        let keep = (self.vol, self.air, self.cue, self.eq_set.clone(), self.agc_set.clone(), self.looped);
        *self = Deck::new();
        (self.vol, self.air, self.cue, self.eq_set, self.agc_set, self.looped) = keep;
        self.src = src;
        self.title = title.into();
        self.artist = artist.into();
        self.state = St::Stopped;
    }
    pub fn eject(&mut self) {
        if let Source::Track(t) = &self.src {
            t.abandon.store(true, Relaxed);
        }
        self.load(Source::None, "", "");
        self.state = St::Empty;
    }
    pub fn play(&mut self) {
        match self.state {
            St::Empty => {}
            St::Paused => self.state = St::Playing,
            St::Playing => {}
            St::Stopped => {
                if let Some(s) = self.start {
                    if self.pos < s as f64 {
                        self.pos = s as f64;
                    }
                }
                self.fade = None;
                self.fade_gain = 1.0;
                self.st.reset();
                self.ended = false;
                self.state = St::Playing;
                self.has_started = true;
            }
        }
    }
    pub fn pause(&mut self) {
        if self.state == St::Playing {
            self.state = St::Paused;
        } else if self.state == St::Paused {
            self.state = St::Playing;
        }
    }
    pub fn stop(&mut self) {
        if self.state != St::Empty {
            self.state = St::Stopped;
            self.pos = self.start_frame() as f64;
            self.fade = None;
            self.fade_gain = 1.0;
            self.st.reset();
        }
    }
    pub fn fade_to(&mut self, inn: bool, ms: u32, level: f32, curve: Curve, after: After) {
        let total = (ms as usize * SR as usize / 1000).max(1);
        self.fade = Some(Fade { inn, total, at: 0, level, curve, after });
        if inn {
            self.fade_gain = curve_pct(curve, 0.0, true, level) / 100.0;
        }
    }
    fn render(&mut self, mic: &[f32], out: &mut [f32]) -> bool {
        out.fill(0.0);
        if self.state != St::Playing {
            self.vu = [self.vu[0] * 0.8, self.vu[1] * 0.8];
            return false;
        }
        match &self.src {
            Source::None => return false,
            Source::Mic => {
                out.copy_from_slice(mic);
                self.pos += BLOCK as f64;
                if let Some(n) = self.mic_left {
                    if self.pos as usize >= n {
                        self.ended = true;
                    }
                }
            }
            Source::Track(t) => {
                let t = t.clone();
                if t.live && !t.is_done() && (t.len() as f64) < self.pos + SR as f64 * 0.5 {
                    return false; // waiting for the stream
                }
                let mut r = t.reader();
                let end = if t.is_done() { self.end_frame() as f64 } else { f64::MAX };
                let have = t.len() as f64;
                let (pt, tm) = (1.0 + self.pitch as f64 / 100.0, 1.0 + self.tempo as f64 / 100.0);
                let plain = self.tempo.abs() < 0.01;
                for f in out.chunks_exact_mut(2) {
                    if self.pos >= end {
                        if self.looped {
                            self.pos = self.start.unwrap_or(0) as f64;
                            self.st.reset();
                        } else {
                            self.ended = true;
                            break;
                        }
                    }
                    if self.pos + 4.0 * SW_AHEAD as f64 > have && !t.is_done() {
                        break;
                    }
                    let (l, rr) = if plain {
                        let v = r.at(self.pos);
                        self.pos += pt;
                        v
                    } else {
                        self.st.next(&mut r, &mut self.pos, tm, pt)
                    };
                    f[0] = l;
                    f[1] = rr;
                }
                if t.live {
                    t.release_before((self.pos as usize).saturating_sub(SR as usize * 20));
                }
            }
        }
        self.eq.set(&self.eq_set);
        self.eq.run(out);
        self.agc.set(&self.agc_set);
        self.agc.run(out);
        // Fader, fades and per-song gain.
        let base = fader_gain(self.vol) * (1.0 + self.gain / 255.0).max(0.0) * self.xgain;
        let mut after = After::Nothing;
        if let Some(fd) = &mut self.fade {
            for f in out.chunks_exact_mut(2) {
                let g = curve_pct(fd.curve, fd.at as f32 / fd.total as f32, fd.inn, fd.level) / 100.0;
                self.fade_gain = g;
                f[0] *= base * g;
                f[1] *= base * g;
                fd.at += 1;
                if fd.at > fd.total {
                    fd.at = fd.total;
                }
            }
            if fd.at >= fd.total {
                after = fd.after;
                let inn = fd.inn;
                self.fade = None;
                if inn {
                    self.fade_gain = 1.0;
                }
            }
        } else {
            let g = base * self.fade_gain;
            out.iter_mut().for_each(|s| *s *= g);
        }
        self.vu = vu(out, self.vu);
        match after {
            After::Nothing => {}
            After::Stop => {
                self.stop();
                self.ended = true;
                self.state = St::Stopped;
            }
            After::Pause => {
                self.state = St::Paused;
                self.fade_gain = 1.0;
            }
            After::Eject => self.ended = true,
        }
        true
    }
}
const SW_AHEAD: usize = 3072;

fn vu(b: &[f32], old: [f32; 2]) -> [f32; 2] {
    let mut p = [0f32; 2];
    for f in b.chunks_exact(2) {
        p[0] = p[0].max(f[0].abs());
        p[1] = p[1].max(f[1].abs());
    }
    [p[0].max(old[0] * 0.93), p[1].max(old[1] * 0.93)]
}

pub struct FxVoice {
    pub t: Arc<Track>,
    pub pos: usize,
    pub slot: u64,
}

pub struct State {
    pub decks: Vec<Deck>,
    pub fx: Vec<FxVoice>,
    pub fx_vol: f32,
    pub fx_air: bool,
    pub fx_cue: bool,
    pub fx_eq: EqSet,
    fx_eqr: Eq,
    pub main_on: bool,
    pub cue_on: bool,
    pub main_vol: f32,
    pub cue_vol: f32,
    pub mute: bool,
    pub out_eq: EqSet,
    out_eqr: Eq,
    pub out_agc: AgcSet,
    out_agcr: Agc,
    pub agc_reduce: f32,
    pub vu: [f32; 2],
    // Voice FX
    pub mic_on: bool,
    pub talk: bool,
    pub lock_talk: bool,
    pub auto_fade: bool,
    pub music_vol: f32,
    pub mic_vol: f32,
    pub mic_speed: f32,
    pub mic_air: bool,
    pub mic_cue: bool,
    pub mic_eq: EqSet,
    mic_eqr: Eq,
    mic_pitch: [VoicePitch; 2],
    pub mic_vu: [f32; 2],
    pub duck: f32,
    pub fade_out: (u32, f32, Curve),
    pub fade_in: (u32, f32, Curve),
    duck_t: f32,
    pub voice_mode: u8,
    // Voice recorder
    pub recording: bool,
    pub rec: Vec<i16>,
    pub rec_vu: [f32; 2],
    pub rec_play: Option<(Arc<Track>, usize)>,
    // Outputs
    pub taps: Vec<(u64, SyncSender<Arc<Vec<i16>>>)>,
    pub viz: VecDeque<f32>,
    pub blocks: u64,
}

pub struct Devices {
    pub main: String,
    pub cue: String,
    pub mic: String,
}
pub struct Engine {
    pub st: Mutex<State>,
    pub dev: Mutex<Devices>,
    pub reopen: AtomicBool,
    pub quit: AtomicBool,
    pub silent: bool,
    pub out_info: Mutex<String>,
    pub mic_info: Mutex<String>,
    pub out_err: AtomicU32,
}

pub fn output_devices() -> Vec<String> {
    cpal::default_host().output_devices().map(|d| d.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
}
pub fn input_devices() -> Vec<String> {
    cpal::default_host().input_devices().map(|d| d.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
}

type Ring = Arc<Mutex<VecDeque<f32>>>;

impl Engine {
    pub fn start(silent: bool) -> Arc<Engine> {
        let e = Arc::new(Engine {
            st: Mutex::new(State {
                decks: (0..DECKS).map(|_| Deck::new()).collect(),
                fx: vec![],
                fx_vol: 255.0,
                fx_air: true,
                fx_cue: false,
                fx_eq: EqSet::default(),
                fx_eqr: Eq::default(),
                main_on: true,
                cue_on: true,
                main_vol: 200.0,
                cue_vol: 200.0,
                mute: false,
                out_eq: EqSet::default(),
                out_eqr: Eq::default(),
                out_agc: AgcSet::default(),
                out_agcr: Agc::default(),
                agc_reduce: 0.0,
                vu: [0.0; 2],
                mic_on: false,
                talk: false,
                lock_talk: false,
                auto_fade: true,
                music_vol: 255.0,
                mic_vol: 255.0,
                mic_speed: 0.0,
                mic_air: true,
                mic_cue: false,
                mic_eq: EqSet::default(),
                mic_eqr: Eq::default(),
                mic_pitch: Default::default(),
                mic_vu: [0.0; 2],
                duck: 1.0,
                fade_out: (1000, 80.0, Curve::SCurve),
                fade_in: (1000, 80.0, Curve::SCurve),
                duck_t: 0.0,
                voice_mode: 1,
                recording: false,
                rec: vec![],
                rec_vu: [0.0; 2],
                rec_play: None,
                taps: vec![],
                viz: VecDeque::from(vec![0.0; 2048]),
                blocks: 0,
            }),
            dev: Mutex::new(Devices { main: String::new(), cue: String::new(), mic: String::new() }),
            reopen: AtomicBool::new(true),
            quit: AtomicBool::new(false),
            silent,
            out_info: Mutex::new("starting".into()),
            mic_info: Mutex::new("off".into()),
            out_err: AtomicU32::new(0),
        });
        let e2 = e.clone();
        std::thread::Builder::new().name("mixer".into()).spawn(move || e2.run()).expect("mixer thread");
        e
    }

    fn run(self: Arc<Self>) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Threading::*;
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        let err = Arc::new(AtomicBool::new(false));
        let mut main: Option<(cpal::Stream, Ring)> = None;
        let mut cue: Option<(cpal::Stream, Ring)> = None;
        let mut mic: Option<(cpal::Stream, Ring)> = None;
        let mut next = Instant::now();
        let mut last_try = Instant::now() - Duration::from_secs(10);
        let mut mic_fail = Instant::now() - Duration::from_secs(60);
        let (mut a, mut c) = (vec![0f32; BLOCK * 2], vec![0f32; BLOCK * 2]);
        let mut micb = vec![0f32; BLOCK * 2];
        let mut last_fill = Instant::now();
        // The Windows default output in use, followed when it changes (headphones plugged in...).
        let mut followed: Option<String> = None;
        let mut last_look = Instant::now();
        while !self.quit.load(Relaxed) {
            if main.is_some() && last_look.elapsed() > Duration::from_secs(2) {
                last_look = Instant::now();
                if self.dev.lock().main.is_empty() {
                    let now = cpal::default_host().default_output_device().and_then(|d| d.name().ok());
                    if followed.is_some() && now.is_some() && now != followed {
                        main = None;
                        cue = None;
                        last_try = Instant::now() - Duration::from_secs(10);
                    }
                    followed = now;
                } else {
                    followed = None;
                }
            }
            if err.swap(false, AcqRel) {
                main = None;
                cue = None;
                self.out_err.fetch_add(1, Relaxed);
            }
            if self.reopen.swap(false, AcqRel) {
                main = None;
                cue = None;
                mic = None;
                last_try = Instant::now() - Duration::from_secs(10);
            }
            if main.is_none() && !self.silent && last_try.elapsed() > Duration::from_secs(3) {
                last_try = Instant::now();
                let (m, q) = {
                    let d = self.dev.lock();
                    (d.main.clone(), d.cue.clone())
                };
                match open_out(&m, err.clone()) {
                    Ok((s, r, i)) => {
                        *self.out_info.lock() = i;
                        main = Some((s, r));
                        last_fill = Instant::now();
                    }
                    Err(e) => *self.out_info.lock() = format!("no sound output ({e})"),
                }
                if !q.is_empty() && q != m {
                    cue = open_out(&q, err.clone()).ok().map(|(s, r, _)| (s, r));
                }
            }
            let want_mic = {
                let s = self.st.lock();
                s.mic_on || s.recording || s.decks.iter().any(|d| matches!(d.src, Source::Mic) && d.active())
            };
            if want_mic && mic.is_none() && !self.silent && mic_fail.elapsed() > Duration::from_secs(5) {
                let n = self.dev.lock().mic.clone();
                match open_in(&n, err.clone()) {
                    Ok((s, r, i)) => {
                        *self.mic_info.lock() = i;
                        mic = Some((s, r));
                    }
                    Err(e) => {
                        mic_fail = Instant::now();
                        *self.mic_info.lock() = format!("no microphone ({e})");
                    }
                }
            } else if !want_mic && mic.is_some() {
                mic = None;
                *self.mic_info.lock() = "off".into();
            }
            // Keep about 60 ms ready for the sound card; without one, follow the clock.
            let ready = match &main {
                Some((_, r)) => {
                    let n = r.lock().len();
                    if n < BLOCK * 2 * 6 {
                        last_fill = Instant::now();
                        true
                    } else {
                        // A card that stops asking for sound has gone away.
                        if last_fill.elapsed() > Duration::from_secs(2) {
                            main = None;
                        }
                        false
                    }
                }
                None => {
                    if Instant::now() >= next {
                        next += Duration::from_millis(10);
                        if next + Duration::from_millis(200) < Instant::now() {
                            next = Instant::now();
                        }
                        true
                    } else {
                        false
                    }
                }
            };
            if !ready {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            micb.fill(0.0);
            if let Some((_, r)) = &mic {
                let mut r = r.lock();
                while r.len() > BLOCK * 2 * 14 {
                    r.pop_front();
                    r.pop_front();
                }
                if r.len() >= BLOCK * 2 {
                    for v in micb.iter_mut() {
                        *v = r.pop_front().unwrap_or(0.0);
                    }
                }
            }
            let separate = cue.is_some();
            self.st.lock().mix(&mut micb, &mut a, &mut c, separate);
            if let Some((_, r)) = &main {
                r.lock().extend(a.iter());
            }
            if let Some((_, r)) = &cue {
                let mut r = r.lock();
                if r.len() < BLOCK * 2 * 14 {
                    r.extend(c.iter());
                }
            }
        }
    }
}

impl State {
    fn mix(&mut self, mic: &mut [f32], main: &mut [f32], cue: &mut [f32], separate: bool) {
        self.blocks += 1;
        let mut air = vec![0f32; BLOCK * 2];
        let mut cu = vec![0f32; BLOCK * 2];
        let mut tmp = vec![0f32; BLOCK * 2];
        // Microphone chain.
        self.rec_vu = vu(mic, self.rec_vu);
        if self.recording {
            self.rec.extend(mic.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16));
        } else {
            self.rec_vu = [self.rec_vu[0] * 0.9, self.rec_vu[1] * 0.9];
        }
        let talking = self.mic_on && (self.talk || self.lock_talk);
        let mut voice = mic.to_vec();
        if self.mic_on {
            self.mic_eqr.set(&self.mic_eq);
            self.mic_eqr.run(&mut voice);
            if self.mic_speed.abs() > 0.05 {
                let k = 1.0 + self.mic_speed / 100.0;
                for f in voice.chunks_exact_mut(2) {
                    f[0] = self.mic_pitch[0].run(f[0], k);
                    f[1] = self.mic_pitch[1].run(f[1], k);
                }
            }
            let g = fader_gain(self.mic_vol);
            voice.iter_mut().for_each(|v| *v *= g);
            self.mic_vu = vu(&voice, self.mic_vu);
        } else {
            self.mic_vu = [self.mic_vu[0] * 0.9, self.mic_vu[1] * 0.9];
        }
        // Music dips while talking.
        let (ms, lv, cv) = if talking { self.fade_out } else { self.fade_in };
        let step = 10.0 / ms.max(10) as f32;
        let want = if talking && self.auto_fade { 1.0 } else { 0.0 };
        self.duck_t = if want > self.duck_t { (self.duck_t + step).min(1.0) } else { (self.duck_t - step).max(0.0) };
        let old = self.duck;
        self.duck = curve_pct(cv, self.duck_t, false, lv) / 100.0 * fader_gain(self.music_vol);
        for i in 0..self.decks.len() {
            let d = &mut self.decks[i];
            d.render(mic, &mut tmp);
            if d.air {
                for k in 0..BLOCK {
                    let g = old + (self.duck - old) * k as f32 / BLOCK as f32;
                    air[2 * k] += tmp[2 * k] * g;
                    air[2 * k + 1] += tmp[2 * k + 1] * g;
                }
            }
            if d.cue {
                for k in 0..BLOCK * 2 {
                    cu[k] += tmp[k];
                }
            }
        }
        // Sound effects.
        if !self.fx.is_empty() {
            tmp.fill(0.0);
            for v in self.fx.iter_mut() {
                let t = v.t.clone();
                let mut r = t.reader();
                let n = t.len();
                for f in tmp.chunks_exact_mut(2) {
                    if v.pos < n {
                        let s = r.get(v.pos);
                        f[0] += s.0;
                        f[1] += s.1;
                        v.pos += 1;
                    }
                }
            }
            self.fx.retain(|v| !(v.t.is_done() && v.pos >= v.t.len()));
            self.fx_eqr.set(&self.fx_eq);
            self.fx_eqr.run(&mut tmp);
            let g = fader_gain(self.fx_vol);
            for k in 0..BLOCK * 2 {
                if self.fx_air {
                    air[k] += tmp[k] * g;
                }
                if self.fx_cue {
                    cu[k] += tmp[k] * g;
                }
            }
        }
        // voice_mode: 0 none, 1 mixer, 2 sound card only, 3 encoders only
        let mut skip = vec![0f32; BLOCK * 2];
        if self.mic_on {
            for k in 0..BLOCK * 2 {
                if talking && self.mic_air {
                    match self.voice_mode {
                        1 => air[k] += voice[k],
                        2 | 3 => skip[k] = voice[k],
                        _ => {}
                    }
                }
                if self.mic_cue {
                    cu[k] += voice[k];
                }
            }
        }
        if let Some((t, p)) = &mut self.rec_play {
            let mut r = t.reader();
            let n = t.len();
            for f in cu.chunks_exact_mut(2) {
                if *p < n {
                    let s = r.get(*p);
                    f[0] += s.0;
                    f[1] += s.1;
                    self.rec_vu = [self.rec_vu[0].max(s.0.abs()), self.rec_vu[1].max(s.1.abs())];
                    *p += 1;
                }
            }
            if *p >= n {
                self.rec_play = None;
            }
        }
        self.out_eqr.set(&self.out_eq);
        self.out_eqr.run(&mut air);
        self.out_agcr.set(&self.out_agc);
        self.out_agcr.run(&mut air);
        self.agc_reduce = self.out_agcr.reduce;
        self.vu = vu(&air, self.vu);
        for f in air.chunks_exact(2) {
            self.viz.push_back((f[0] + f[1]) * 0.5);
        }
        while self.viz.len() > 2048 {
            self.viz.pop_front();
        }
        if !self.taps.is_empty() {
            let b = Arc::new(
                (0..BLOCK * 2)
                    .map(|k| {
                        let v = air[k] + if self.voice_mode == 3 { skip[k] } else { 0.0 };
                        (v.clamp(-1.0, 1.0) * 32767.0) as i16
                    })
                    .collect::<Vec<_>>(),
            );
            self.taps.retain(|t| !matches!(t.1.try_send(b.clone()), Err(std::sync::mpsc::TrySendError::Disconnected(_))));
        }
        let mg = if self.main_on && !self.mute { self.main_vol / 255.0 } else { 0.0 };
        let cg = if self.cue_on && !self.mute { self.cue_vol / 255.0 } else { 0.0 };
        for k in 0..BLOCK * 2 {
            let v = air[k] + if self.voice_mode == 2 { skip[k] } else { 0.0 };
            main[k] = v * mg + if separate { 0.0 } else { cu[k] * cg };
            main[k] = main[k].clamp(-1.0, 1.0);
            cue[k] = (cu[k] * cg).clamp(-1.0, 1.0);
        }
    }
}

fn open_out(name: &str, err: Arc<AtomicBool>) -> Result<(cpal::Stream, Ring, String), String> {
    let host = cpal::default_host();
    let dev = if name.is_empty() {
        host.default_output_device()
    } else {
        host.output_devices().ok().and_then(|mut d| d.find(|d| d.name().map(|n| n == name).unwrap_or(false))).or(host.default_output_device())
    }
    .ok_or("none found")?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let (rate, ch) = (cfg.sample_rate().0, cfg.channels() as usize);
    let ring: Ring = Arc::new(Mutex::new(VecDeque::new()));
    let r2 = ring.clone();
    let ratio = SR as f64 / rate as f64;
    let mut pos = 1.0f64;
    let mut h = [[0f32; 2]; 4];
    let mut fill = move |out: &mut dyn FnMut(f32, f32), frames: usize| {
        let mut r = r2.lock();
        for _ in 0..frames {
            while pos >= 1.0 {
                h = [h[1], h[2], h[3], [0.0; 2]];
                if r.len() >= 2 {
                    h[3] = [r.pop_front().unwrap_or(0.0), r.pop_front().unwrap_or(0.0)];
                }
                pos -= 1.0;
            }
            let t = pos as f32;
            let c = |k: usize| {
                let (a, b, c, d) = (h[0][k], h[1][k], h[2][k], h[3][k]);
                let k1 = 0.5 * (c - a);
                let k2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
                let k3 = 0.5 * (d - a) + 1.5 * (b - c);
                ((k3 * t + k2) * t + k1) * t + b
            };
            out(c(0), c(1));
            pos += ratio;
        }
    };
    let e2 = err.clone();
    let on_err = move |_| e2.store(true, Release);
    let sc: cpal::StreamConfig = cfg.config();
    macro_rules! build {
        ($t:ty, $f:expr) => {
            dev.build_output_stream(
                &sc,
                move |d: &mut [$t], _: &_| {
                    let n = d.len() / ch;
                    let mut i = 0;
                    let conv: fn(f32) -> $t = $f;
                    fill(
                        &mut |l, r| {
                            for k in 0..ch {
                                d[i + k] = conv(match k {
                                    0 if ch == 1 => (l + r) * 0.5,
                                    0 => l,
                                    1 => r,
                                    _ => 0.0,
                                });
                            }
                            i += ch;
                        },
                        n,
                    );
                },
                on_err,
                None,
            )
        };
    }
    let s = match cfg.sample_format() {
        cpal::SampleFormat::F32 => build!(f32, |v| v),
        cpal::SampleFormat::I16 => build!(i16, |v| (v.clamp(-1.0, 1.0) * 32767.0) as i16),
        cpal::SampleFormat::I32 => build!(i32, |v| (v.clamp(-1.0, 1.0) as f64 * 2147483647.0) as i32),
        cpal::SampleFormat::U16 => build!(u16, |v| ((v.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16),
        f => return Err(format!("format {f}")),
    }
    .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    let i = format!("{} ({:.1} kHz)", dev.name().unwrap_or_default(), rate as f32 / 1000.0);
    Ok((s, ring, i))
}

fn open_in(name: &str, err: Arc<AtomicBool>) -> Result<(cpal::Stream, Ring, String), String> {
    let host = cpal::default_host();
    let dev = if name.is_empty() {
        host.default_input_device()
    } else {
        host.input_devices().ok().and_then(|mut d| d.find(|d| d.name().map(|n| n == name).unwrap_or(false))).or(host.default_input_device())
    }
    .ok_or("none found")?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let (rate, ch) = (cfg.sample_rate().0, cfg.channels() as usize);
    let ring: Ring = Arc::new(Mutex::new(VecDeque::new()));
    let r2 = ring.clone();
    let mut rs = Resampler::new(rate, SR);
    let on_err = move |_| err.store(true, Release);
    let sc: cpal::StreamConfig = cfg.config();
    let mut push = move |d: &mut dyn Iterator<Item = (f32, f32)>| {
        let mut r = r2.lock();
        for (l, rr) in d {
            rs.push(l, rr, |a, b| {
                r.push_back(a);
                r.push_back(b);
            });
        }
        while r.len() > BLOCK * 2 * 60 {
            r.pop_front();
            r.pop_front();
        }
    };
    macro_rules! build {
        ($t:ty, $f:expr) => {
            dev.build_input_stream(
                &sc,
                move |d: &[$t], _: &_| {
                    let conv: fn($t) -> f32 = $f;
                    push(&mut d.chunks_exact(ch).map(|f| {
                        let l = conv(f[0]);
                        (l, if ch > 1 { conv(f[1]) } else { l })
                    }));
                },
                on_err,
                None,
            )
        };
    }
    let s = match cfg.sample_format() {
        cpal::SampleFormat::F32 => build!(f32, |v| v),
        cpal::SampleFormat::I16 => build!(i16, |v| v as f32 / 32768.0),
        cpal::SampleFormat::I32 => build!(i32, |v| v as f32 / 2147483648.0),
        f => return Err(format!("format {f}")),
    }
    .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    let i = dev.name().unwrap_or_default();
    Ok((s, ring, i))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::XFadeCfg;
    use crate::track::Track;

    /// Plays a steady tone through a deck with and without a fade and measures the gain the
    /// fade applied at each moment, against mechanics.json (default fade out 5000 ms at 90 %,
    /// fade in 500 ms at 80 %, S-Curve).
    #[test]
    fn measured_fades_match_sheet() {
        let tone: Vec<i16> = (0..SR as usize * 8).flat_map(|i| { let v = ((i as f32 * 0.05).sin() * 12000.0) as i16; [v, v] }).collect();
        let t = Track::from_samples(&tone);
        let x = XFadeCfg::default();
        for (cfg, inn) in [(&x.fade_out, false), (&x.fade_in, true)] {
            let mk = || { let mut d = Deck::new(); d.load(Source::Track(t.clone()), "t", "a"); d.play(); d };
            let (mut plain, mut faded) = (mk(), mk());
            faded.fade_to(inn, cfg.ms, cfg.level, cfg.curve, After::Stop);
            let blocks = cfg.ms as usize * SR as usize / 1000 / BLOCK + 2;
            let (mut a, mut b) = (vec![0f32; BLOCK * 2], vec![0f32; BLOCK * 2]);
            let mut stopped_at = None;
            for k in 0..blocks {
                plain.render(&[], &mut a);
                let was = faded.state;
                faded.render(&[], &mut b);
                if was == St::Playing {
                    // Gain measured on the loudest sample of the block's middle frame region.
                    let i = (0..BLOCK).max_by(|&p, &q| a[p * 2].abs().total_cmp(&a[q * 2].abs())).unwrap();
                    if a[i * 2].abs() > 1000.0 / 32768.0 {
                        let got = b[i * 2] / a[i * 2] * 100.0;
                        let tt = ((k * BLOCK + i) as f32 / (cfg.ms as f32 * SR as f32 / 1000.0)).min(1.0);
                        let want = curve_pct(cfg.curve, tt, inn, cfg.level);
                        assert!((got - want).abs() < 0.6, "fade {} at {:.2}: measured {got:.2}% want {want:.2}%", if inn { "in" } else { "out" }, tt);
                    }
                }
                if stopped_at.is_none() && faded.state == St::Stopped {
                    stopped_at = Some((k + 1) * BLOCK);
                }
            }
            let ms = stopped_at.expect("fade ended the deck") as f32 * 1000.0 / SR as f32;
            assert!((ms - cfg.ms as f32).abs() <= 10.0, "fade took {ms} ms, sheet says {}", cfg.ms);
            // Where the curve lands: fade out ends at 100 - level, fade in ends at full volume.
            let end = curve_pct(cfg.curve, 1.0, inn, cfg.level);
            assert!((end - if inn { 100.0 } else { 100.0 - cfg.level }).abs() < 0.01);
        }
    }
}

#[cfg(test)]
mod device_check {
    use super::*;
    /// Real sound card: run with `cargo test real_output -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_output() {
        let e = Engine::start(false);
        let file = std::env::var("APPDATA").unwrap() + "/Open Broadcast Pro/music/Aster Lane - Golden Hour.mp3";
        let t = crate::track::Track::open(&file);
        std::thread::sleep(Duration::from_millis(1500));
        {
            let mut s = e.st.lock();
            s.decks[0].load(Source::Track(t.clone()), "t", "a");
            s.decks[0].play();
        }
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(500));
            let s = e.st.lock();
            println!("out={} blocks={} pos={:.0} len={} done={} failed={} vu={:?} state={:?}", e.out_info.lock(), s.blocks, s.decks[0].pos, t.len(), t.is_done(), t.failed(), s.vu, s.decks[0].state);
        }
    }
}
