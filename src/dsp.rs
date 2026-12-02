//! Sound shaping: fade curves, equaliser, broadcast processor, time stretch, voice pitch.
use crate::track::{Reader, SR};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Curve {
    Default,
    Linear,
    SCurve,
    Exponential,
}
pub const CURVES: [(Curve, &str); 4] = [
    (Curve::Default, "Default"),
    (Curve::Linear, "Linear"),
    (Curve::SCurve, "S-Curve"),
    (Curve::Exponential, "Exponential"),
];

/// Percent (0..100) of full volume at `t` (0..1). See MECHANICS.md, fading.
pub fn curve_pct(c: Curve, t: f32, fade_in: bool, level: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let v = match c {
        Curve::Linear => {
            let v = 100.0 * t;
            if fade_in { v } else { 100.0 - v }
        }
        Curve::Exponential => {
            let v = 100.0 * t.powi(4);
            if fade_in { v } else { 100.0 - v }
        }
        _ => {
            let deg = 180.0 * t - if fade_in { 180.0 } else { 0.0 };
            (deg.to_radians().cos() + 1.0) * 50.0
        }
    };
    level / 100.0 * v + (100.0 - level)
}

/// The volume faders: 255 steps is 0 dB, 350 is the top.
pub fn fader_gain(v: f32) -> f32 {
    v / 255.0
}
pub fn fader_db(v: f32) -> String {
    if v <= 0.5 {
        return "-inf dB".into();
    }
    let d = 20.0 * (v / 255.0).log10();
    if d.abs() < 0.05 { "0.0 dB".into() } else { format!("{d:+.1} dB") }
}

#[derive(Clone, Copy, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z: [[f32; 2]; 2],
}
impl Biquad {
    pub fn peak(f: f32, q: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * std::f32::consts::PI * f / SR as f32;
        let al = w.sin() / (2.0 * q);
        let a0 = 1.0 + al / a;
        Biquad {
            b0: (1.0 + al * a) / a0,
            b1: -2.0 * w.cos() / a0,
            b2: (1.0 - al * a) / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - al / a) / a0,
            z: Default::default(),
        }
    }
    pub fn lowpass(f: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * f / SR as f32;
        let al = w.sin() / (2.0 * 0.7071);
        let a0 = 1.0 + al;
        let c = w.cos();
        Biquad {
            b0: (1.0 - c) / 2.0 / a0,
            b1: (1.0 - c) / a0,
            b2: (1.0 - c) / 2.0 / a0,
            a1: -2.0 * c / a0,
            a2: (1.0 - al) / a0,
            z: Default::default(),
        }
    }
    #[inline]
    pub fn run(&mut self, ch: usize, x: f32) -> f32 {
        let z = &mut self.z[ch];
        let y = self.b0 * x + z[0];
        z[0] = self.b1 * x - self.a1 * y + z[1];
        z[1] = self.b2 * x - self.a2 * y;
        if z[0].abs() < 1e-20 {
            z[0] = 0.0;
        }
        y
    }
}

pub const EQ_FREQS: [f32; 10] = [60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0];
pub const EQ_NAMES: [&str; 10] = ["60", "170", "310", "600", "1k", "3k", "6k", "12k", "14k", "16k"];

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EqSet {
    pub on: bool,
    pub db: [f32; 10],
}
impl Default for EqSet {
    fn default() -> Self {
        EqSet { on: false, db: [0.0; 10] }
    }
}
pub const EQ_PRESETS: [(&str, [f32; 10]); 8] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [7.0, 6.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bright", [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 5.0, 5.0]),
    ("Voice", [-6.0, -3.0, 0.0, 2.0, 3.0, 3.0, 1.0, 0.0, -2.0, -3.0]),
    ("Dance", [6.0, 5.0, 2.0, 0.0, -1.0, -2.0, 1.0, 3.0, 4.0, 4.0]),
    ("Rock", [5.0, 3.0, -2.0, -3.0, -1.0, 2.0, 4.0, 5.0, 5.0, 5.0]),
    ("Warm", [3.0, 3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -2.0, -3.0, -3.0]),
    ("Telephone", [-12.0, -12.0, -4.0, 3.0, 5.0, 4.0, -6.0, -12.0, -12.0, -12.0]),
];

#[derive(Default)]
pub struct Eq {
    set: EqSet,
    f: Vec<Biquad>,
}
impl Eq {
    pub fn set(&mut self, s: &EqSet) {
        if *s == self.set {
            return;
        }
        self.set = s.clone();
        self.f = if s.on {
            EQ_FREQS.iter().zip(s.db).filter(|(_, d)| d.abs() > 0.05).map(|(f, d)| Biquad::peak(*f, 1.1, d)).collect()
        } else {
            vec![]
        };
    }
    #[inline]
    pub fn run(&mut self, b: &mut [f32]) {
        for q in self.f.iter_mut() {
            for s in b.chunks_exact_mut(2) {
                s[0] = q.run(0, s[0]);
                s[1] = q.run(1, s[1]);
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AgcSet {
    pub on: bool,
    pub agc_on: bool,
    pub gate: f32,
    pub max_gain: f32,
    pub bass_on: bool,
    pub bass_freq: f32,
    pub bass_gain: f32,
    pub wide_on: bool,
    pub wide: f32,
    pub wide_thr: f32,
    pub db_on: bool,
    pub drive: f32,
    pub thr: f32,
    pub ratio: f32,
    pub lim_lo: f32,
    pub lim_hi: f32,
    pub clip_on: bool,
    pub clip: f32,
    pub out: f32,
}
impl Default for AgcSet {
    fn default() -> Self {
        AgcSet {
            on: true,
            agc_on: true,
            gate: -40.0,
            max_gain: 20.0,
            bass_on: true,
            bass_freq: 65.0,
            bass_gain: 6.0,
            wide_on: true,
            wide: 30.0,
            wide_thr: -20.0,
            db_on: true,
            drive: 3.0,
            thr: -8.0,
            ratio: 4.0,
            lim_lo: -9.2,
            lim_hi: -3.0,
            clip_on: true,
            clip: -0.2,
            out: 100.0,
        }
    }
}
pub fn agc_presets() -> Vec<(&'static str, AgcSet)> {
    let d = AgcSet::default();
    vec![
        ("Default", d.clone()),
        ("Gentle", AgcSet { max_gain: 8.0, bass_gain: 2.0, drive: 0.0, ratio: 2.0, wide: 10.0, lim_lo: -4.0, lim_hi: -2.0, ..d.clone() }),
        ("Loud", AgcSet { drive: 8.0, ratio: 6.0, thr: -14.0, lim_lo: -8.0, ..d.clone() }),
        ("Talk", AgcSet { max_gain: 14.0, bass_gain: 1.0, wide_on: false, drive: 4.0, ..d.clone() }),
    ]
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}
fn lin(d: f32) -> f32 {
    10f32.powf(d / 20.0)
}

/// Slow levelling, bass lift, stereo widening, two-band compression and limiting, clipping.
pub struct Agc {
    set: AgcSet,
    gain: f32,
    env: f32,
    bass: Biquad,
    lp: Biquad,
    comp: [f32; 2],
    lim: [f32; 2],
    pub reduce: f32,
}
impl Default for Agc {
    fn default() -> Self {
        Agc {
            set: AgcSet { on: false, ..Default::default() },
            gain: 1.0,
            env: 0.0,
            bass: Biquad::peak(65.0, 0.8, 6.0),
            lp: Biquad::lowpass(200.0),
            comp: [1.0; 2],
            lim: [1.0; 2],
            reduce: 0.0,
        }
    }
}
impl Agc {
    pub fn set(&mut self, s: &AgcSet) {
        if *s != self.set {
            self.set = s.clone();
            self.bass = Biquad::peak(s.bass_freq, 0.8, s.bass_gain);
        }
    }
    pub fn run(&mut self, b: &mut [f32]) {
        let s = &self.set;
        if !s.on {
            return;
        }
        let n = b.len() / 2;
        if s.agc_on {
            let rms = (b.iter().map(|v| v * v).sum::<f32>() / b.len().max(1) as f32).sqrt();
            self.env += (rms - self.env) * 0.05;
            if db(self.env) > s.gate {
                let target = (lin(-16.0) / self.env.max(1e-5)).clamp(0.25, lin(s.max_gain));
                let step = if target < self.gain { 0.02 } else { 0.004 };
                self.gain += (target - self.gain) * step;
            }
        } else {
            self.gain += (1.0 - self.gain) * 0.1;
        }
        let drive = self.gain * if s.db_on { lin(s.drive) } else { 1.0 };
        let wide = if s.wide_on && db(self.env) > s.wide_thr - 20.0 { s.wide / 100.0 * 0.5 } else { 0.0 };
        let (thr, rat) = (lin(s.thr), 1.0 - 1.0 / s.ratio.max(1.0));
        let lim = [lin(s.lim_lo), lin(s.lim_hi)];
        let cl = lin(s.clip);
        let out = s.out / 100.0;
        let mut red = 1.0f32;
        for i in 0..n {
            let (mut l, mut r) = (b[2 * i] * drive, b[2 * i + 1] * drive);
            if s.bass_on {
                l = self.bass.run(0, l);
                r = self.bass.run(1, r);
            }
            if wide > 0.0 {
                let m = (l + r) * 0.5;
                let d = (l - r) * 0.5 * (1.0 + wide);
                l = m + d;
                r = m - d;
            }
            if s.db_on {
                let lo = [self.lp.run(0, l), self.lp.run(1, r)];
                let bands = [[lo[0], lo[1]], [l - lo[0], r - lo[1]]];
                let mut o = [0.0; 2];
                for k in 0..2 {
                    let p = bands[k][0].abs().max(bands[k][1].abs());
                    let want = if p > thr { (thr / p).powf(rat) } else { 1.0 };
                    self.comp[k] += (want - self.comp[k]) * if want < self.comp[k] { 0.004 } else { 0.00008 };
                    let p2 = p * self.comp[k];
                    let w2 = if p2 > lim[k] { lim[k] / p2 } else { 1.0 };
                    self.lim[k] += (w2 - self.lim[k]) * if w2 < self.lim[k] { 0.02 } else { 0.0003 };
                    let g = self.comp[k] * self.lim[k];
                    red = red.min(g);
                    o[0] += bands[k][0] * g;
                    o[1] += bands[k][1] * g;
                }
                l = o[0];
                r = o[1];
            }
            if s.clip_on {
                l = soft(l, cl);
                r = soft(r, cl);
            }
            b[2 * i] = l * out;
            b[2 * i + 1] = r * out;
        }
        self.reduce = -db(red);
    }
}
#[inline]
fn soft(x: f32, c: f32) -> f32 {
    let k = 0.85 * c;
    let a = x.abs();
    if a <= k {
        x
    } else {
        (k + (c - k) * ((a - k) / (c - k)).tanh()).copysign(x)
    }
}

/// Changes tempo without changing pitch (overlapping windows matched by similarity).
pub struct Stretch {
    out: Vec<(f32, f32)>,
    tail: Vec<(f32, f32)>,
    i: usize,
}
const SW: usize = 2048;
const SH: usize = 1024;
const SS: usize = 420;
impl Default for Stretch {
    fn default() -> Self {
        Stretch { out: vec![], tail: vec![], i: 0 }
    }
}
impl Stretch {
    pub fn reset(&mut self) {
        self.out.clear();
        self.tail.clear();
        self.i = 0;
    }
    /// Next output frame. `pos` advances by `tempo * pitch` frames per output frame on average.
    pub fn next(&mut self, r: &mut Reader, pos: &mut f64, tempo: f64, pitch: f64) -> (f32, f32) {
        if self.i >= self.out.len() {
            let mut off = 0i32;
            if !self.tail.is_empty() {
                let mut best = f32::MIN;
                let mut o = -(SS as i32);
                while o <= SS as i32 {
                    let mut c = 0.0;
                    let mut k = 0;
                    while k < SH {
                        let a = r.at(*pos + (o as f64 + k as f64) * pitch);
                        c += (a.0 + a.1) * (self.tail[k].0 + self.tail[k].1);
                        k += 8;
                    }
                    if c > best {
                        best = c;
                        off = o;
                    }
                    o += 6;
                }
            }
            let base = *pos + off as f64 * pitch;
            self.out.clear();
            for k in 0..SH {
                let a = r.at(base + k as f64 * pitch);
                let w = 0.5 - 0.5 * (std::f32::consts::PI * k as f32 / SH as f32).cos();
                let t = self.tail.get(k).copied().unwrap_or(a);
                self.out.push((a.0 * w + t.0 * (1.0 - w), a.1 * w + t.1 * (1.0 - w)));
            }
            self.tail = (SH..SW).map(|k| r.at(base + k as f64 * pitch)).collect();
            self.i = 0;
        }
        let v = self.out[self.i];
        self.i += 1;
        *pos += tempo * pitch;
        v
    }
}

/// Small live pitch changer for the microphone (two crossfading taps on a delay line).
pub struct VoicePitch {
    buf: Vec<f32>,
    w: usize,
    ph: f32,
}
impl Default for VoicePitch {
    fn default() -> Self {
        VoicePitch { buf: vec![0.0; 4096], w: 0, ph: 0.0 }
    }
}
impl VoicePitch {
    pub fn run(&mut self, x: f32, ratio: f32) -> f32 {
        let n = self.buf.len();
        self.buf[self.w] = x;
        let win = 1600.0;
        self.ph += 1.0 - ratio;
        self.ph = self.ph.rem_euclid(win);
        let tap = |d: f32| {
            let p = (self.w as f32 - d - 2.0).rem_euclid(n as f32);
            let i = p as usize % n;
            let f = p.fract();
            self.buf[i] * (1.0 - f) + self.buf[(i + 1) % n] * f
        };
        let p2 = (self.ph + win / 2.0) % win;
        let g1 = (std::f32::consts::PI * self.ph / win).sin().powi(2);
        let y = tap(self.ph) * g1 + tap(p2) * (1.0 - g1);
        self.w = (self.w + 1) % n;
        y
    }
}

/// Magnitudes of a 1024-point window, for the spectrum display.
pub fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = 1024;
    if x.len() < n {
        return vec![0.0; n / 2];
    }
    let x = &x[x.len() - n..];
    let mut re: Vec<f32> = (0..n)
        .map(|i| x[i] * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0f32; n];
    let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1;
        while j & b != 0 {
            j ^= b;
            b >>= 1;
        }
        j |= b;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let a = -2.0 * std::f32::consts::PI / len as f32;
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, d) = ((a * k as f32).cos(), (a * k as f32).sin());
                let (p, q) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[q] * c - im[q] * d, re[q] * d + im[q] * c);
                re[q] = re[p] - tr;
                im[q] = im[p] - ti;
                re[p] += tr;
                im[p] += ti;
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() / (n as f32 / 4.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves_match_sheet() {
        assert!((curve_pct(Curve::SCurve, 0.0, true, 100.0) - 0.0).abs() < 0.01);
        assert!((curve_pct(Curve::SCurve, 1.0, true, 100.0) - 100.0).abs() < 0.01);
        assert!((curve_pct(Curve::SCurve, 1.0, false, 90.0) - 10.0).abs() < 0.01);
        assert!((curve_pct(Curve::SCurve, 0.0, true, 80.0) - 20.0).abs() < 0.01);
        assert!((curve_pct(Curve::Exponential, 0.5, true, 100.0) - 6.25).abs() < 0.01);
        assert!((curve_pct(Curve::Linear, 0.25, false, 100.0) - 75.0).abs() < 0.01);
    }
    #[test]
    fn unity_is_255() {
        assert_eq!(fader_db(255.0), "0.0 dB");
        assert_eq!(fader_db(350.0), "+2.8 dB");
    }
}
