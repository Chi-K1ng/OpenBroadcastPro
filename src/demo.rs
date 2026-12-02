//! Starter content: short original tunes, station chimes and sound effects, made on first run.
use crate::core::{read_tags, C};
use crate::library::Song;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

const SR: f32 = 44100.0;
struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
    fn n(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
}
fn hz(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}
fn saw(p: f32) -> f32 {
    2.0 * (p - p.floor()) - 1.0
}
fn tune(seed: u32, bpm: f32, root: f32, minor: bool, bars: usize) -> Vec<i16> {
    let mut r = Rng(seed * 7919 + 13);
    let beat = 60.0 / bpm * SR;
    let total = (bars as f32 * 4.0 * beat) as usize;
    let mut l = vec![0f32; total + SR as usize * 2];
    let mut rr = l.clone();
    let progs: [[i32; 4]; 4] = [[0, 8, 3, 10], [0, 5, 8, 7], [0, 3, 5, 7], [0, 10, 8, 5]];
    let majp: [[i32; 4]; 4] = [[0, 7, 9, 5], [0, 5, 9, 7], [0, 9, 5, 7], [0, 4, 5, 7]];
    let prog = if minor { progs[seed as usize % 4] } else { majp[seed as usize % 4] };
    let third = |d: i32| -> i32 {
        if minor {
            if [3, 8, 10].contains(&d) { 4 } else { 3 }
        } else if [9, 4, 2].contains(&d) {
            3
        } else {
            4
        }
    };
    let pat: Vec<usize> = (0..16).map(|_| (r.f() * 4.0) as usize).collect();
    let lead: Vec<bool> = (0..16).map(|i| i % 4 == 0 || r.f() > 0.5).collect();
    for bar in 0..bars {
        let d = prog[bar / 2 % 4];
        let ch = [d, d + third(d), d + 7, d + 12];
        let t0 = (bar as f32 * 4.0 * beat) as usize;
        let sect = bar * 8 / bars.max(1);
        // Pad
        for (k, n) in ch.iter().take(3).enumerate() {
            let f = hz(root + 12.0 + *n as f32);
            let len = (4.0 * beat) as usize;
            for i in 0..len {
                let t = i as f32 / SR;
                let env = (t * 4.0).min(1.0) * ((len - i) as f32 / SR * 4.0).min(1.0);
                let v = ((TAU * f * t).sin() + 0.4 * (TAU * f * 2.005 * t).sin() + 0.2 * saw(f * 1.003 * t)) * 0.045 * env;
                let pan = 0.3 + 0.2 * k as f32;
                l[t0 + i] += v * (1.0 - pan) * 2.0;
                rr[t0 + i] += v * pan * 2.0;
            }
        }
        for s in 0..16 {
            let at = t0 + (s as f32 * beat / 4.0) as usize;
            // Arpeggio
            if (1..8).contains(&sect) && lead[(s + bar) % 16] {
                let n = ch[pat[s] % 4] as f32;
                let f = hz(root + 24.0 + n);
                let len = (beat * 0.6) as usize;
                for i in 0..len {
                    let t = i as f32 / SR;
                    let v = (saw(f * t) * 0.5 + (TAU * f * t).sin()) * (-t * 9.0).exp() * 0.10;
                    let pan = if s % 2 == 0 { 0.3 } else { 0.7 };
                    if at + i < l.len() {
                        l[at + i] += v * (1.0 - pan) * 1.6;
                        rr[at + i] += v * pan * 1.6;
                    }
                }
            }
            // Bass
            if sect > 0 && (s % 4 == 2 || s % 8 == 0) {
                let f = hz(root - 12.0 + d as f32);
                let len = (beat * 0.45) as usize;
                let mut lp = 0.0;
                for i in 0..len {
                    let t = i as f32 / SR;
                    let x = saw(f * t) + (TAU * f * t).sin();
                    lp += (x - lp) * (0.04 + 0.2 * (-t * 10.0).exp());
                    let v = lp * 0.22 * (1.0 - i as f32 / len as f32);
                    if at + i < l.len() {
                        l[at + i] += v;
                        rr[at + i] += v;
                    }
                }
            }
            // Drums
            if sect > 0 && sect != 4 {
                if s % 4 == 0 {
                    for i in 0..(SR * 0.22) as usize {
                        let t = i as f32 / SR;
                        let v = (TAU * (48.0 * t + 14.0 * (1.0 - (-t * 30.0).exp()))).sin() * (-t * 14.0).exp() * 0.62;
                        if at + i < l.len() {
                            l[at + i] += v;
                            rr[at + i] += v;
                        }
                    }
                }
                if s % 8 == 4 {
                    for i in 0..(SR * 0.16) as usize {
                        let t = i as f32 / SR;
                        let v = (r.n() * 0.7 + (TAU * 190.0 * t).sin() * 0.4) * (-t * 22.0).exp() * 0.32;
                        if at + i < l.len() {
                            l[at + i] += v;
                            rr[at + i] += v * 0.9;
                        }
                    }
                }
                if s % 2 == 0 {
                    let mut hp = 0.0;
                    for i in 0..(SR * 0.05) as usize {
                        let x = r.n();
                        let v = (x - hp) * (-(i as f32) / SR * 80.0).exp() * if s % 4 == 2 { 0.16 } else { 0.08 };
                        hp = x;
                        if at + i < l.len() {
                            l[at + i] += v * 0.8;
                            rr[at + i] += v;
                        }
                    }
                }
            }
        }
    }
    // Echo and a soft ending.
    let dl = (beat * 0.75) as usize;
    for i in dl..l.len() {
        let (a, b) = (l[i - dl], rr[i - dl]);
        l[i] += b * 0.18;
        rr[i] += a * 0.18;
    }
    let n = l.len();
    let fade = (SR * 5.0) as usize;
    (0..n)
        .flat_map(|i| {
            let g = ((n - i) as f32 / fade as f32).min(1.0) * 0.95;
            [((l[i] * g).tanh() * 32000.0) as i16, ((rr[i] * g).tanh() * 32000.0) as i16]
        })
        .collect()
}
fn gen(secs: f32, mut f: impl FnMut(f32, &mut Rng) -> f32) -> Vec<i16> {
    let mut r = Rng(77);
    let n = (secs * SR) as usize;
    (0..n)
        .flat_map(|i| {
            let t = i as f32 / SR;
            let end = ((n - i) as f32 / 400.0).min(1.0);
            let v = (f(t, &mut r).clamp(-1.0, 1.0) * end * 26000.0) as i16;
            [v, v]
        })
        .collect()
}
fn sweep(t: f32, a: f32, b: f32, d: f32) -> f32 {
    // phase of an exponential sweep from a to b over d seconds
    let k = (b / a).ln() / d;
    a * ((k * t).exp() - 1.0) / k
}
fn chime(notes: &[f32]) -> Vec<i16> {
    let n = notes.to_vec();
    let d = n.len() as f32 * 0.22 + 1.2;
    gen(d, move |t, _| {
        n.iter()
            .enumerate()
            .map(|(i, m)| {
                let u = t - i as f32 * 0.22;
                if u < 0.0 { 0.0 } else { ((TAU * hz(*m) * u).sin() + 0.35 * (TAU * hz(*m) * 2.01 * u).sin()) * (-u * 3.0).exp() * 0.3 }
            })
            .sum()
    })
}
fn fx() -> Vec<(&'static str, Vec<i16>)> {
    let mut lp = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut lp3 = 0.0f32;
    let mut lp4 = 0.0f32;
    vec![
        ("Air Horn", gen(1.3, |t, _| [311.0, 392.0, 466.0].iter().map(|f| saw(f * t) * 0.28).sum::<f32>() * (t * 30.0).min(1.0))),
        ("Laser", gen(0.5, |t, _| saw(sweep(t, 2400.0, 120.0, 0.5)) * 0.6 * (-t * 4.0).exp())),
        ("Riser", gen(2.2, move |t, r| {
            lp += (r.n() - lp) * (0.01 + t * 0.25).min(0.9);
            lp * (t / 2.2) + (TAU * sweep(t, 90.0, 1200.0, 2.2)).sin() * 0.25 * (t / 2.2)
        })),
        ("Impact", gen(1.6, move |t, r| {
            lp2 += (r.n() - lp2) * (0.4 * (-t * 5.0).exp() + 0.01);
            (TAU * sweep(t, 110.0, 30.0, 1.0).min(60.0 + 35.0 * t)).sin() * (-t * 3.0).exp() * 0.8 + lp2 * (-t * 5.0).exp()
        })),
        ("Phone Ring", gen(1.6, |t, _| {
            let g = if (t * 20.0) as i32 % 2 == 0 { 1.0 } else { 0.3 };
            ((TAU * 1320.0 * t).sin() + (TAU * 1056.0 * t).sin()) * 0.3 * g * if t % 0.8 < 0.5 { 1.0 } else { 0.0 }
        })),
        ("Applause", gen(3.0, move |t, r| {
            let x = if r.f() > 0.985 { r.n() } else { r.n() * 0.12 };
            lp3 += (x - lp3) * 0.6;
            lp3 * (t * 3.0).min(1.0) * ((3.0 - t) * 1.2).min(1.0) * 1.2
        })),
        ("Boing", gen(0.9, |t, _| (TAU * (180.0 * t + 12.0 * (TAU * 9.0 * t).sin() * (-t * 3.0).exp())).sin() * (-t * 4.0).exp() * 0.8)),
        ("School Bell", gen(1.8, |t, _| [1.0, 2.76, 5.4].iter().map(|k| (TAU * 820.0 * k * t).sin() / k).sum::<f32>() * 0.4 * (-(t % 0.14) * 9.0).exp())),
        ("Cash Register", gen(0.9, |t, _| {
            let u = if t > 0.18 { t - 0.18 } else { t };
            ((TAU * 2200.0 * u).sin() + (TAU * 3300.0 * u).sin()) * (-u * 7.0).exp() * 0.35
        })),
        ("Glitch", gen(0.8, |t, r| {
            let k = (t * 28.0) as u32;
            let f = 120.0 + (k.wrapping_mul(2654435761) >> 22) as f32 * 2.0;
            if k % 5 == 0 { r.n() * 0.4 } else { (TAU * f * t).sin().signum() * 0.3 }
        })),
        ("Power Up", gen(1.0, |t, _| {
            let s = (t * 12.0).floor();
            (TAU * hz(60.0 + s * 2.0) * t).sin().signum() * 0.25
        })),
        ("Power Down", gen(1.2, |t, _| saw(sweep(t, 900.0, 60.0, 1.2)) * 0.4 * (1.0 - t / 1.2))),
        ("Radio Static", gen(1.5, move |t, r| {
            lp4 += (r.n() - lp4) * 0.5;
            lp4 * (0.4 + 0.3 * (TAU * 3.0 * t).sin())
        })),
        ("Countdown Beep", gen(3.4, |t, _| {
            let f = if t > 3.0 { 1400.0 } else { 880.0 };
            if t % 1.0 < 0.14 || t > 3.0 { (TAU * f * t).sin() * 0.5 } else { 0.0 }
        })),
        ("Scratch", gen(0.6, |t, r| saw(300.0 * t + 40.0 * (TAU * 6.0 * t).sin()) * 0.3 + r.n() * 0.15)),
        ("Hyper Zap", gen(0.4, |t, _| (TAU * (sweep(t, 4000.0, 300.0, 0.4) + 3.0 * (TAU * 90.0 * t).sin())).sin() * 0.6 * (-t * 5.0).exp())),
        ("Deep Gong", gen(3.0, |t, _| [1.0, 1.51, 2.13, 2.9].iter().map(|k| (TAU * 92.0 * k * t).sin() / k).sum::<f32>() * 0.35 * (-t * 1.3).exp())),
        ("Sonar", gen(1.8, |t, _| (TAU * 1180.0 * t).sin() * (-t * 2.6).exp() * 0.6)),
    ]
}
fn save_mp3(p: &Path, s: &[i16]) -> bool {
    use mp3lame_encoder as l;
    let f = || -> Option<Vec<u8>> {
        let mut b = l::Builder::new()?;
        b.set_num_channels(2).ok()?;
        b.set_sample_rate(44100).ok()?;
        b.set_brate(l::Bitrate::Kbps192).ok()?;
        b.set_quality(l::Quality::Ok).ok()?;
        let mut e = b.build().ok()?;
        let mut o = Vec::with_capacity(l::max_required_buffer_size(s.len() / 2) + 8000);
        e.encode_to_vec(l::InterleavedPcm(s), &mut o).ok()?;
        e.flush_to_vec::<l::FlushNoGap>(&mut o).ok()?;
        Some(o)
    };
    f().map(|o| std::fs::write(p, o).is_ok()).unwrap_or(false)
}

pub fn make(c: &C) {
    // artist, title, album, genre, seed, bpm, root, minor, bars
    let songs: [(&str, &str, &str, &str, u32, f32, f32, bool, usize); 8] = [
        ("Neon Harbor", "Night Signal", "First Light", "Dance", 3, 124.0, 45.0, true, 44),
        ("Vela Drift", "Glass Orbit", "Far Side", "Ambient", 8, 98.0, 48.0, false, 36),
        ("Kilo Static", "Run the Wire", "Voltage", "Electronic", 14, 132.0, 43.0, true, 48),
        ("Aster Lane", "Golden Hour", "Postcards", "Pop", 21, 110.0, 50.0, false, 40),
        ("Neon Harbor", "Slow Tide", "First Light", "Ambient", 30, 88.0, 47.0, true, 32),
        ("Paper Comets", "Satellite Summer", "Skywriting", "Pop", 37, 118.0, 46.0, false, 42),
        ("Kilo Static", "Afterimage", "Voltage", "Electronic", 44, 128.0, 41.0, true, 46),
        ("Mira Sol", "Chrome Garden", "Bloom", "Dance", 52, 122.0, 44.0, true, 44),
    ];
    let dir = c.dir.join("music");
    let sdir = c.dir.join("sound");
    let mut jobs = vec![];
    for s in songs {
        let p: PathBuf = dir.join(format!("{} - {}.mp3", s.0, s.1));
        jobs.push(std::thread::spawn(move || {
            if !p.exists() && !save_mp3(&p, &tune(s.4, s.5, s.6, s.7, s.8)) {
                return None;
            }
            let mut g = read_tags(&p, 'S', 50.0)?;
            g.artist = s.0.into();
            g.title = s.1.into();
            g.album = s.2.into();
            g.genre = s.3.into();
            g.year = "2026".into();
            g.rights = "royaltyfree,broadcast".into();
            g.weight = 35.0 + (s.4 % 6) as f32 * 10.0;
            let _ = crate::core::write_tags(&g);
            Some(g)
        }));
    }
    let mut made: Vec<Song> = jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect();
    for m in made.iter_mut() {
        m.dur = m.dur.max(1);
    }
    let ids: Vec<_> = {
        let mut l = c.lib.lock();
        let ids = made.into_iter().map(|s| l.add(s)).collect::<Vec<_>>();
        if let Some(t) = l.cats.iter().find(|c| c.name == "Tracks").map(|c| c.id) {
            l.put(t, &ids);
        }
        ids
    };
    for (n, s) in fx() {
        let p = sdir.join(format!("{n}.wav"));
        if p.exists() || crate::encoder::write_wav(&p, &s).is_ok() {
            if let Some(mut g) = read_tags(&p, 'X', 50.0) {
                g.title = n.into();
                c.lib.lock().add(g);
            }
        }
    }
    for (n, k, notes) in [("Station Chime", 'I', vec![72.0, 76.0, 79.0, 84.0]), ("Station Pulse", 'I', vec![67.0, 74.0, 71.0, 79.0]), ("Show Jingle", 'J', vec![60.0, 64.0, 67.0, 72.0, 76.0, 79.0])] {
        let p = sdir.join(format!("{n}.wav"));
        if p.exists() || crate::encoder::write_wav(&p, &chime(&notes)).is_ok() {
            if let Some(mut g) = read_tags(&p, k, 50.0) {
                g.title = n.into();
                g.artist = "Station".into();
                let id = c.lib.lock().add(g);
                if n == "Station Chime" {
                    let mut l = c.lib.lock();
                    l.enqueue(id, false, None);
                }
            }
        }
    }
    let mut l = c.lib.lock();
    l.queue.clear();
    for i in ids.iter().skip(1).take(4) {
        l.enqueue(*i, false, None);
    }
    l.touch();
}
