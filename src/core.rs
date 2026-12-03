//! The studio's brain: loads decks, crossfades, keeps the queue filled, runs the schedule.
use crate::config::*;
use crate::dsp::Curve;
use crate::engine::*;
use crate::library::*;
use crate::track::{Track, SR};
use chrono::{Datelike, Duration as CDur, NaiveDate, NaiveTime, Timelike};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct LogLine {
    pub at: chrono::NaiveDateTime,
    pub cat: String,
    pub kind: &'static str,
    pub msg: String,
}
#[derive(Default)]
pub struct Auto {
    /// Deck that currently leads the programme.
    pub lead: usize,
    pub idle_since: Option<Instant>,
    pub recover_at: Option<Instant>,
    pub wheel_line: usize,
    pub fail_said: Option<Instant>,
    pub warn: Option<String>,
    pub plays: u64,
    pub fx_cache: Vec<(u64, Arc<Track>)>,
}
pub struct Progress {
    pub title: String,
    pub file: String,
    pub found: usize,
    pub added: usize,
    pub total: usize,
    pub done: bool,
}
pub struct Core {
    pub dir: PathBuf,
    pub cfg: Mutex<Config>,
    pub lib: Mutex<Library>,
    pub eng: Arc<Engine>,
    pub log: Mutex<Vec<LogLine>>,
    pub auto: Mutex<Auto>,
    pub enc: Mutex<Vec<Arc<crate::encoder::Enc>>>,
    pub scripts: Mutex<Vec<Arc<crate::pal::Script>>>,
    pub relays: Mutex<Vec<crate::net::RelayStat>>,
    pub listeners: Mutex<Vec<(i64, u32)>>,
    pub ftp_log: Mutex<Vec<String>>,
    pub ftp_queue: Mutex<Vec<(PathBuf, String)>>,
    pub http: Mutex<String>,
    pub progress: Mutex<Option<Progress>>,
    pub quit: AtomicBool,
    pub plays: AtomicU64,
    pub cfg_dirty: AtomicBool,
}
pub type C = Arc<Core>;

/// Where the next song comes in on a decoded track (frames). Auto mode: the end of the last
/// 10 ms window louder than the trigger level, kept between the shortest and longest overlap.
pub fn xfade_point(t: &Track, start: usize, end: usize, x: &XFadeCfg) -> usize {
    let len_s = end.saturating_sub(start) / SR as usize;
    let short = x.skip_short && len_s <= x.short_secs as usize;
    let ms = |m: u32| m as usize * SR as usize / 1000;
    let p = match x.mode {
        _ if short => end,
        XMode::Disabled => end,
        XMode::Fixed => end.saturating_sub(ms(x.fixed_ms)),
        XMode::Auto => {
            let b = t.back(x.trigger_db, 0).min(end);
            let over = (end - b).clamp(ms(x.min_ms), ms(x.max_ms).max(ms(x.min_ms)));
            end.saturating_sub(over)
        }
    };
    p.max(start)
}

pub const AUDIO_EXT: [&str; 10] = ["mp3", "wav", "ogg", "flac", "m4a", "aac", "mp4", "aif", "aiff", "oga"];
pub fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| AUDIO_EXT.contains(&e.to_lowercase().as_str())).unwrap_or(false)
}
fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Option<T> {
    for f in [p.to_path_buf(), p.with_extension("bak")] {
        if let Ok(s) = std::fs::read_to_string(&f) {
            if let Ok(v) = serde_json::from_str(&s) {
                return Some(v);
            }
        }
    }
    None
}
fn write_json<T: serde::Serialize>(p: &Path, v: &T) {
    if let Ok(s) = serde_json::to_string(v) {
        let t = p.with_extension("tmp");
        if std::fs::write(&t, s).is_ok() {
            if p.exists() {
                let _ = std::fs::copy(p, p.with_extension("bak"));
            }
            let _ = std::fs::rename(&t, p);
        }
    }
}

impl Core {
    pub fn start(dir: PathBuf, silent: bool) -> C {
        for d in ["music", "sound", "voice", "pictures", "scripts", "output", "archive"] {
            let _ = std::fs::create_dir_all(dir.join(d));
        }
        let cfg: Config = read_json(&dir.join("studio.json")).unwrap_or_default();
        let mut lib: Library = read_json(&dir.join("library.json")).unwrap_or_default();
        lib.reindex();
        let eng = Engine::start(silent);
        {
            let mut d = eng.dev.lock();
            d.main = cfg.out_dev.clone();
            d.cue = cfg.cue_dev.clone();
            d.mic = cfg.mic_dev.clone();
        }
        let c = Arc::new(Core {
            dir,
            cfg: Mutex::new(cfg),
            lib: Mutex::new(lib),
            eng,
            log: Mutex::new(vec![]),
            auto: Mutex::new(Auto::default()),
            enc: Mutex::new(vec![]),
            scripts: Mutex::new(vec![]),
            relays: Mutex::new(vec![]),
            listeners: Mutex::new(vec![]),
            ftp_log: Mutex::new(vec![]),
            ftp_queue: Mutex::new(vec![]),
            http: Mutex::new(String::new()),
            progress: Mutex::new(None),
            quit: AtomicBool::new(false),
            plays: AtomicU64::new(0),
            cfg_dirty: AtomicBool::new(false),
        });
        c.apply_sound();
        c.say("Studio", "info", "Open Broadcast Pro started");
        c.relink_old_folder();
        {
            // Earlier versions switched to "Play only Queue" by themselves when the rules left
            // no song; put the Virtual DJ back on once.
            let mut g = c.cfg.lock();
            if !g.dj_checked {
                g.dj_checked = true;
                if g.dj == DjMode::Queue {
                    g.dj = DjMode::Auto;
                }
                drop(g);
                c.mark();
            }
        }
        c.first_run();
        for e in c.cfg.lock().encoders.clone() {
            c.enc.lock().push(crate::encoder::Enc::new(e));
        }
        for s in c.cfg.lock().scripts.clone() {
            c.scripts.lock().push(crate::pal::Script::new(&s.file, s.auto));
        }
        let c2 = c.clone();
        std::thread::Builder::new().name("studio".into()).spawn(move || c2.run()).expect("studio thread");
        if !silent {
            for e in c.enc.lock().iter() {
                if e.cfg.lock().auto_start {
                    e.start(&c);
                }
            }
            crate::net::start(&c);
        }
        for s in c.scripts.lock().iter() {
            if s.auto.load(Relaxed) {
                s.start(&c);
            }
        }
        c
    }

    pub fn say(&self, cat: &str, kind: &'static str, msg: &str) {
        let mut l = self.log.lock();
        l.push(LogLine { at: now(), cat: cat.into(), kind, msg: msg.into() });
        let n = l.len();
        if n > 2000 {
            l.drain(..500);
        }
    }
    pub fn mark(&self) {
        self.cfg_dirty.store(true, Relaxed);
    }
    /// Pushes the saved sound settings to the engine.
    pub fn apply_sound(&self) {
        let c = self.cfg.lock();
        let mut s = self.eng.st.lock();
        for (d, k) in s.decks.iter_mut().zip(&c.decks) {
            d.vol = k.vol;
            d.air = k.air;
            d.cue = k.cue;
            d.eq_set = k.eq.clone();
            d.agc_set = k.agc.clone();
        }
        s.out_eq = c.out_eq.clone();
        s.out_agc = c.out_agc.clone();
        s.main_vol = c.main_vol;
        s.cue_vol = c.cue_vol;
        s.fx_vol = c.fx_vol;
        s.fx_eq = c.fx_eq.clone();
        s.mic_vol = c.mic_vol;
        s.music_vol = c.music_vol;
        s.mic_eq = c.mic_eq.clone();
        s.auto_fade = c.auto_fade;
        s.voice_mode = c.voice_mode;
        s.fade_out = (c.talk_out.ms, if c.talk_out.on { c.talk_out.level } else { 0.0 }, c.talk_out.curve);
        s.fade_in = (c.talk_in.ms, if c.talk_in.on { c.talk_in.level } else { 0.0 }, c.talk_in.curve);
    }
    /// Reads the live sound settings back so they are remembered.
    pub fn keep_sound(&self) {
        let mut c = self.cfg.lock();
        let s = self.eng.st.lock();
        for (d, k) in s.decks.iter().zip(c.decks.iter_mut()) {
            k.vol = d.vol;
            k.air = d.air;
            k.cue = d.cue;
            k.eq = d.eq_set.clone();
            k.agc = d.agc_set.clone();
        }
        c.out_eq = s.out_eq.clone();
        c.out_agc = s.out_agc.clone();
        c.main_vol = s.main_vol;
        c.cue_vol = s.cue_vol;
        c.fx_vol = s.fx_vol;
        c.fx_eq = s.fx_eq.clone();
        c.mic_vol = s.mic_vol;
        c.music_vol = s.music_vol;
        c.mic_eq = s.mic_eq.clone();
        c.auto_fade = s.auto_fade;
    }
    pub fn save(&self) {
        self.keep_sound();
        {
            let l: Vec<EncCfg> = self.enc.lock().iter().map(|e| e.cfg.lock().clone()).collect();
            let s: Vec<ScriptCfg> = self.scripts.lock().iter().map(|s| ScriptCfg { file: s.file.lock().clone(), auto: s.auto.load(Relaxed) }).collect();
            let mut c = self.cfg.lock();
            c.encoders = l;
            c.scripts = s;
            write_json(&self.dir.join("studio.json"), &*c);
        }
        let mut l = self.lib.lock();
        if l.dirty {
            l.dirty = false;
            write_json(&self.dir.join("library.json"), &*l);
        }
    }
    pub fn backup(&self, to: &Path) -> Result<(), String> {
        self.keep_sound();
        let v = serde_json::json!({"studio": *self.cfg.lock(), "library": *self.lib.lock()});
        std::fs::write(to, serde_json::to_string(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
    pub fn restore(&self, from: &Path) -> Result<(), String> {
        let s = std::fs::read_to_string(from).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&s).map_err(|e| e.to_string())?;
        let cfg: Config = serde_json::from_value(v["studio"].clone()).map_err(|e| e.to_string())?;
        let mut lib: Library = serde_json::from_value(v["library"].clone()).map_err(|e| e.to_string())?;
        lib.reindex();
        lib.touch();
        *self.lib.lock() = lib;
        *self.cfg.lock() = cfg;
        self.apply_sound();
        self.mark();
        Ok(())
    }

    fn first_run(self: &C) {
        let fresh = {
            let mut c = self.cfg.lock();
            std::mem::replace(&mut c.first_run, false)
        };
        {
            let mut l = self.lib.lock();
            if !l.cats.iter().any(|c| c.name == "Tracks") {
                l.add_cat("Tracks", 0);
            }
        }
        if !fresh {
            return;
        }
        for (n, t) in crate::pal::SAMPLES {
            let p = self.dir.join("scripts").join(n);
            if !p.exists() {
                let _ = std::fs::write(&p, t);
            }
        }
        {
            let mut c = self.cfg.lock();
            c.scripts = ["SimpleClockWheel.pal", "LoopSongs.pal"]
                .iter()
                .map(|n| ScriptCfg { file: self.dir.join("scripts").join(n).to_string_lossy().into(), auto: false })
                .collect();
            let p = self.dir.join("output");
            let _ = std::fs::write(p.join("playing.template.html"), crate::net::TEMPLATE);
            c.web.files = vec![HtmlFile {
                input: p.join("playing.template.html").to_string_lossy().into(),
                output: p.join("playing.html").to_string_lossy().into(),
                ftp: false,
            }];
        }
        crate::demo::make(self);
        self.mark();
    }

    // ---- Adding music ----------------------------------------------------------------
    pub fn import(&self, p: &Path, kind: char) -> Option<Id> {
        let s = read_tags(p, kind, self.cfg.lock().def_weight)?;
        Some(self.lib.lock().add(s))
    }
    pub fn add_url(&self, url: &str) -> Id {
        let w = self.cfg.lock().def_weight;
        let s = Song { file: url.into(), title: url.into(), artist: String::new(), weight: w, ..Default::default() };
        self.lib.lock().add(s)
    }
    /// Adds files and folders in the background; `to` says where they go.
    pub fn add_paths(self: &C, paths: Vec<PathBuf>, sub: bool, to: Dest) {
        let c = self.clone();
        *c.progress.lock() = Some(Progress { title: "Adding songs".into(), file: String::new(), found: 0, added: 0, total: 0, done: false });
        std::thread::spawn(move || {
            let mut files = vec![];
            for p in paths {
                if p.is_dir() {
                    walk(&p, sub, &mut files);
                } else if is_audio(&p) {
                    files.push(p);
                } else {
                    let (f, urls) = read_playlist(&p);
                    files.extend(f);
                    for u in urls {
                        let id = c.add_url(&u);
                        c.deliver(&[id], &to);
                    }
                }
            }
            let total = files.len();
            let mut batch = vec![];
            for (i, f) in files.iter().enumerate() {
                if let Some(p) = c.progress.lock().as_mut() {
                    p.file = f.to_string_lossy().into();
                    p.total = total;
                    p.found = i + 1;
                    if p.done {
                        break;
                    }
                }
                if let Some(id) = c.import(f, to.kind()) {
                    batch.push(id);
                    if let Some(p) = c.progress.lock().as_mut() {
                        p.added += 1;
                    }
                }
                if batch.len() >= 25 {
                    c.deliver(&batch, &to);
                    batch.clear();
                }
            }
            c.deliver(&batch, &to);
            c.say("Library", "info", &format!("{total} file(s) checked"));
            *c.progress.lock() = None;
        });
    }
    pub fn deliver(&self, ids: &[Id], to: &Dest) {
        let mut l = self.lib.lock();
        match to {
            Dest::Cat(c) => l.put(*c, ids),
            Dest::Type(k) => {
                for i in ids {
                    if let Some(s) = l.song_mut(*i) {
                        s.kind = *k;
                    }
                }
            }
            Dest::QueueTop => {
                for i in ids.iter().rev() {
                    l.enqueue(*i, true, None)
                }
            }
            Dest::QueueBottom => {
                for i in ids {
                    l.enqueue(*i, false, None)
                }
            }
            Dest::Library => {}
        }
    }

    // ---- Choosing songs --------------------------------------------------------------
    /// Runs one selection line; returns the song it picked.
    pub fn pick_line(&self, line: &str) -> Option<Id> {
        let call = crate::pal::parse_pick(line)?;
        match call.kind.as_str() {
            "cat" => {
                let cfg = self.cfg.lock();
                let (rules, enf) = (cfg.rules.clone(), call.enforce);
                drop(cfg);
                let l = self.lib.lock();
                let v = l.find_view(&call.arg)?;
                l.choose(&l.view(&v), call.mode, enf, &rules)
            }
            "dir" | "subdir" => {
                let mut f = vec![];
                walk(Path::new(&call.arg), call.kind == "subdir", &mut f);
                let ids: Vec<Id> = f.iter().take(3000).filter_map(|p| self.import(p, 'S')).collect();
                let rules = self.cfg.lock().rules.clone();
                self.lib.lock().choose(&ids, call.mode, call.enforce, &rules)
            }
            "file" => self.import(Path::new(&call.arg), 'S'),
            "req" | "request" => {
                let mut l = self.lib.lock();
                let r = l.requests.iter_mut().find(|r| r.code == 200 && r.status == "new")?;
                r.status = "pending".into();
                Some(r.song)
            }
            _ => None,
        }
    }
    /// Next song by the station's rotation; None when nothing fits the rules.
    pub fn choose_next(&self) -> Option<Id> {
        let (logic, wheel, minw, enf, rules) = {
            let c = self.cfg.lock();
            (c.logic, c.clockwheel.clone(), c.min_weight, c.enforce, c.rules.clone())
        };
        match logic {
            Logic::QueueOnly => None,
            Logic::Weighted => self.lib.lock().choose_weighted(minw, enf, &rules),
            Logic::Clockwheel => {
                let lines: Vec<&str> = wheel.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
                if lines.is_empty() {
                    return None;
                }
                for _ in 0..20 {
                    let k = {
                        let mut a = self.auto.lock();
                        let k = a.wheel_line % lines.len();
                        a.wheel_line = k + 1;
                        k
                    };
                    if let Some(id) = self.pick_line(lines[k]) {
                        return Some(id);
                    }
                }
                None
            }
        }
    }
    /// Puts songs in the queue from selection lines (schedule action).
    pub fn queue_lines(&self, text: &str) -> usize {
        let mut n = 0;
        for l in text.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with("//") {
                continue;
            }
            if let Some(call) = crate::pal::parse_pick(l) {
                if call.kind == "list" {
                    let (f, _) = read_playlist(Path::new(&call.arg));
                    for p in f {
                        if let Some(id) = self.import(&p, 'S') {
                            self.lib.lock().enqueue(id, call.top, None);
                            n += 1;
                        }
                    }
                } else if call.kind == "url" {
                    let id = self.add_url(&call.arg);
                    self.lib.lock().enqueue(id, call.top, None);
                    n += 1;
                } else if let Some(id) = self.pick_line(l) {
                    self.lib.lock().enqueue(id, call.top, None);
                    n += 1;
                }
            }
        }
        n
    }
    fn take_next(&self) -> Option<(Id, Option<Id>, Option<u32>)> {
        loop {
            let it = {
                let mut l = self.lib.lock();
                if l.queue.is_empty() {
                    break;
                }
                l.touch();
                l.queue.remove(0)
            };
            if it.mic.is_some() {
                return Some((0, None, it.mic));
            }
            let ok = {
                let l = self.lib.lock();
                l.song(it.song).map(|s| s.file.contains("://") || Path::new(&s.file).exists()).unwrap_or(false)
            };
            if ok {
                return Some((it.song, it.req, None));
            }
            self.say("Queue", "warning", "Skipped a song whose file is missing");
        }
        if self.cfg.lock().dj == DjMode::Auto {
            for _ in 0..20 {
                match self.choose_next() {
                    Some(id) => {
                        let ok = self.lib.lock().song(id).map(|s| s.file.contains("://") || Path::new(&s.file).exists()).unwrap_or(false);
                        if ok {
                            return Some((id, None, None));
                        }
                        if let Some(s) = self.lib.lock().song_mut(id) {
                            s.gone = true;
                        }
                    }
                    None => break,
                }
            }
            // The rules leave nothing (a small library): keep the music going with the song
            // that has waited longest, instead of stopping.
            if let Some(id) = self.any_song() {
                let mut a = self.auto.lock();
                if a.fail_said.map(|t| t.elapsed() > Duration::from_secs(600)).unwrap_or(true) {
                    a.fail_said = Some(Instant::now());
                    drop(a);
                    self.say("Virtual DJ", "warning", "Every song is held back by the repeat rules; playing the one heard longest ago. Add more music or shorten the rules in Config > Playlist Rules.");
                }
                return Some((id, None, None));
            }
            let mut a = self.auto.lock();
            if a.fail_said.map(|t| t.elapsed() > Duration::from_secs(60)).unwrap_or(true) {
                a.fail_said = Some(Instant::now());
                a.warn = Some("There is no music in the library yet. Add some songs to get started.".into());
                drop(a);
                self.say("Virtual DJ", "error", "No music to play");
            }
        }
        None
    }
    /// The playable music song heard longest ago, ignoring the repeat rules.
    fn any_song(&self) -> Option<Id> {
        let l = self.lib.lock();
        let on: Vec<Id> = {
            let st = self.eng.st.lock();
            st.decks.iter().filter(|d| d.loaded()).filter_map(|d| d.song).collect()
        };
        l.songs
            .iter()
            .filter(|s| s.kind == 'S' && !s.gone && !on.contains(&s.id) && (s.limit == 0 || s.count < s.limit))
            .filter(|s| s.file.contains("://") || Path::new(&s.file).exists())
            .min_by_key(|s| s.played.unwrap_or(chrono::NaiveDateTime::MIN))
            .map(|s| s.id)
    }

    // ---- Decks -----------------------------------------------------------------------
    pub fn load_song(&self, deck: usize, id: Id, req: Option<Id>) -> bool {
        let s = match self.lib.lock().song(id).cloned() {
            Some(s) => s,
            None => return false,
        };
        let t = Track::open(&s.file);
        let mut st = self.eng.st.lock();
        let d = &mut st.decks[deck];
        if let Source::Track(o) = &d.src {
            o.abandon.store(true, Relaxed);
        }
        let (title, artist) = if s.title.is_empty() { (s.file.clone(), s.artist.clone()) } else { (s.title.clone(), s.artist.clone()) };
        d.load(Source::Track(t), &title, &artist);
        d.song = Some(id);
        d.request = req;
        d.picture = s.picture.clone();
        d.kind = s.kind;
        d.gain = s.gain;
        let f = |ms: u32| ms as usize * SR as usize / 1000;
        d.start = s.cue_start.map(f);
        d.intro = s.cue_intro.map(f).unwrap_or(0);
        d.outro = s.cue_outro.map(f);
        d.end = s.cue_end.map(f);
        d.xfade = s.cue_xfade.map(f);
        d.bpm = s.bpm as f32;
        if let Some(a) = d.start {
            d.pos = a as f64;
        }
        true
    }
    pub fn load_file(&self, deck: usize, p: &Path) {
        if let Some(id) = self.import(p, 'S') {
            self.load_song(deck, id, None);
        }
    }
    /// Loads a spare main deck with the next song. True when one is ready.
    fn cue_up(&self, deck: usize) -> bool {
        match self.take_next() {
            Some((_, _, Some(secs))) => {
                let mut st = self.eng.st.lock();
                let d = &mut st.decks[deck];
                d.load(Source::Mic, "Live recording", "Mic / Linein");
                d.mic_left = Some(secs as usize * SR as usize);
                true
            }
            Some((id, req, _)) => self.load_song(deck, id, req),
            None => false,
        }
    }
    /// A deck has started playing a song: history, rotation, titles.
    fn announce(self: &C, deck: usize) {
        let (id, req) = {
            let st = self.eng.st.lock();
            (st.decks[deck].song, st.decks[deck].request)
        };
        self.auto.lock().lead = deck;
        self.plays.fetch_add(1, Relaxed);
        if let Some(id) = id {
            let dec = self.cfg.lock().play_dec;
            let n = self.viewers().0;
            let name = {
                let mut l = self.lib.lock();
                l.on_play(id, n, req, dec);
                l.song(id).map(|s| s.combine()).unwrap_or_default()
            };
            self.say(DECK_NAMES[deck], "info", &format!("Now playing: {name}"));
            let c = self.clone();
            std::thread::spawn(move || crate::net::song_change(&c, id));
        }
    }
    pub fn viewers(&self) -> (u32, u32) {
        let r = self.relays.lock();
        (r.iter().map(|r| r.listeners).sum(), r.iter().map(|r| r.peak).sum())
    }
    pub fn on_air(&self) -> Option<Song> {
        let l = self.lib.lock();
        l.onair.and_then(|i| l.song(i).cloned())
    }

    pub fn play(self: &C, deck: usize, fade: bool) {
        let empty = !self.eng.st.lock().decks[deck].loaded();
        if empty && deck < 2 && !self.cue_up(deck) {
            // Nothing queued (or DJ mode plays only the queue): Play still plays something.
            match self.any_song() {
                Some(id) if self.load_song(deck, id, None) => {}
                _ => {
                    self.say(DECK_NAMES[deck], "warning", "Nothing to play: add music to the library or the queue");
                    return;
                }
            }
        }
        let x = self.xcfg(deck);
        let mut st = self.eng.st.lock();
        let d = &mut st.decks[deck];
        let fresh = d.state == St::Stopped;
        d.play();
        if fade {
            d.fade_to(true, x.fade_in.ms.max(1000), 100.0, x.fade_in.curve, After::Nothing);
        }
        drop(st);
        if fresh && deck < 2 {
            self.announce(deck);
        }
    }
    pub fn lead(&self) -> usize {
        let a = self.auto.lock().lead;
        let st = self.eng.st.lock();
        if st.decks[a].active() {
            return a;
        }
        (0..2).find(|i| st.decks[*i].active()).unwrap_or(a.min(1))
    }
    pub fn fade_out(&self, deck: usize, after: After) {
        let mut st = self.eng.st.lock();
        let d = &mut st.decks[deck];
        if d.state == St::Playing {
            d.fade_to(false, 3000, 100.0, Curve::SCurve, after);
        }
    }
    /// Next song on the other main deck. With `fade`, the two overlap.
    pub fn next(self: &C, from: usize, fade: bool) {
        let from = if from > 1 { self.lead() } else { from };
        let to = 1 - from;
        let ready = {
            let st = self.eng.st.lock();
            st.decks[to].loaded() && !st.decks[to].active() && !st.decks[to].ended
        };
        if !ready {
            let busy = self.eng.st.lock().decks[to].active();
            if busy {
                // The other deck is already on air: just let go of this one.
                let mut st = self.eng.st.lock();
                if fade {
                    let d = &mut st.decks[from];
                    d.next_started = true;
                    d.fade_to(false, 3000, 100.0, Curve::SCurve, After::Eject);
                } else {
                    st.decks[from].eject();
                }
                return;
            }
            if !self.cue_up(to) {
                return;
            }
        }
        let x = self.xcfg(from);
        let xi = self.xcfg(to);
        {
            let mut st = self.eng.st.lock();
            let d = &mut st.decks[from];
            if d.state == St::Playing && fade {
                d.next_started = true;
                let left = (d.rem_s() * 1000.0) as u32;
                d.fade_to(false, x.fade_out.ms.min(left.max(50)), x.fade_out.level, x.fade_out.curve, After::Eject);
            } else {
                d.eject();
            }
            let n = &mut st.decks[to];
            n.play();
            if fade && xi.fade_in.on {
                n.fade_to(true, xi.fade_in.ms, xi.fade_in.level, xi.fade_in.curve, After::Nothing);
            }
        }
        self.announce(to);
    }
    pub fn xcfg(&self, deck: usize) -> XFadeCfg {
        let id = self.eng.st.lock().decks[deck].song;
        let own = id.and_then(|i| self.lib.lock().song(i).and_then(|s| s.fade.clone()));
        own.unwrap_or_else(|| self.cfg.lock().x.clone())
    }
    /// Songs kept in the data folder of the program's earlier name point to this folder again,
    /// and come back if they were set aside as missing while the folder was being moved.
    pub fn relink_old_folder(&self) {
        let old = match self.dir.parent() {
            Some(p) => p.join("Jorge Studio Broadcaster"),
            None => return,
        };
        let old_s = old.to_string_lossy().to_lowercase();
        let mut l = self.lib.lock();
        let mut n = 0;
        for s in l.songs.iter_mut() {
            let low = s.file.to_lowercase();
            if !low.starts_with(&old_s) {
                continue;
            }
            let rest = match s.file.get(old_s.len()..) {
                Some(r) => r.trim_start_matches(['\\', '/']).to_string(),
                None => continue,
            };
            let new = self.dir.join(&rest);
            if new.exists() {
                s.file = new.to_string_lossy().into_owned();
                s.gone = false;
                n += 1;
            }
        }
        if n > 0 {
            l.reindex();
            l.touch();
            drop(l);
            self.say("Library", "info", &format!("{n} songs moved to the new data folder"));
        }
    }
    /// Sends the studio's sound to another output (empty: the Windows default).
    pub fn set_output(&self, name: &str) {
        self.cfg.lock().out_dev = name.to_string();
        self.eng.dev.lock().main = name.to_string();
        self.eng.reopen.store(true, Relaxed);
        self.mark();
        self.say("Studio", "info", &format!("Sound output: {}", if name.is_empty() { "Windows default" } else { name }));
    }
    pub fn fx_play(&self, id: Id) {
        let file = match self.lib.lock().song(id) {
            Some(s) => s.file.clone(),
            None => return,
        };
        if !file.contains("://") && !Path::new(&file).exists() {
            self.say("Sound FX", "warning", &format!("Can't play a sound effect: its file is missing ({file})"));
            return;
        }
        let cached = self.auto.lock().fx_cache.iter().find(|f| f.0 == id).map(|f| f.1.clone());
        let t = cached.unwrap_or_else(|| {
            let t = Track::open(&file);
            let mut a = self.auto.lock();
            if a.fx_cache.len() > 48 {
                a.fx_cache.remove(0);
            }
            a.fx_cache.push((id, t.clone()));
            t
        });
        let mut st = self.eng.st.lock();
        if st.fx.len() < 24 {
            st.fx.push(FxVoice { t, pos: 0, slot: id });
        }
    }

    // ---- Main loop -------------------------------------------------------------------
    fn run(self: C) {
        let mut last_save = Instant::now();
        let mut slow = Instant::now() - Duration::from_secs(5);
        while !self.quit.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            self.tick();
            if slow.elapsed() > Duration::from_millis(500) {
                slow = Instant::now();
                self.tick_slow();
            }
            if last_save.elapsed() > Duration::from_secs(15) {
                last_save = Instant::now();
                if self.lib.lock().dirty || self.cfg_dirty.swap(false, Relaxed) {
                    self.save();
                }
            }
        }
    }
    /// Crossfades and deck endings, 50 times a second.
    fn tick(self: &C) {
        let dj = self.cfg.lock().dj;
        let gap = self.cfg.lock().gap.clone();
        let blip = if gap.blips { gap.blip_ms } else { 0 };
        for i in 0..DECKS {
            enum Do {
                No,
                Start,
                End,
            }
            let x = {
                let st = self.eng.st.lock();
                let d = &st.decks[i];
                if d.state == St::Empty {
                    continue;
                }
                drop(st);
                self.xcfg(i)
            };
            let song_gap = {
                let id = self.eng.st.lock().decks[i].song;
                id.and_then(|i| self.lib.lock().song(i).map(|s| (s.gap, s.kind))).unwrap_or((true, 'S'))
            };
            let mut failed = None;
            let act = {
                let mut st = self.eng.st.lock();
                let lead_ok = i < 2;
                let d = &mut st.decks[i];
                if let Source::Track(t) = d.src.clone() {
                    if t.failed() {
                        failed = Some(format!("{}: {}", d.title, t.error.lock().clone().unwrap_or_default()));
                    } else {
                        d.kbps = t.kbps.load(Relaxed);
                        // Gap killer: trims as soon as the levels are known.
                        if gap.on && song_gap.0 && !t.live {
                            if gap.front && d.start.is_none() && d.pos == 0.0 && t.len() > SR as usize {
                                let f = t.front(gap.front_db, blip);
                                if f > 0 && f < t.len() / 2 {
                                    d.start = Some(f);
                                    d.pos = f as f64;
                                } else {
                                    d.start = Some(0);
                                }
                            }
                            if gap.back && d.end.is_none() && t.is_done() {
                                let mut e = t.back(gap.back_db, blip);
                                if gap.max_gap_on {
                                    if let Some(g) = t.long_gap(gap.back_db, gap.max_gap) {
                                        e = e.min(g);
                                    }
                                }
                                d.end = Some(e.max(SR as usize / 10).min(t.len()));
                            }
                        }
                        if t.is_done() && d.bpm <= 0.0 && !t.live && song_gap.1 == 'S' && d.state != St::Empty {
                            // filled in by the slow tick
                        }
                        // Where the next song comes in.
                        if d.xfade.is_none() && t.is_done() && !t.live {
                            d.xfade = Some(xfade_point(&t, d.start_frame(), d.end_frame(), &x));
                        }
                    }
                }
                if d.state != St::Playing {
                    if d.ended && d.state == St::Stopped {
                        Do::End
                    } else {
                        Do::No
                    }
                } else if d.ended {
                    Do::End
                } else if lead_ok && dj != DjMode::Manual && !d.next_started && !d.looped && d.fade.as_ref().map(|f| f.inn).unwrap_or(true) && d.xfade.map(|x| d.pos >= x as f64).unwrap_or(false) && d.end.is_some() {
                    Do::Start
                } else {
                    Do::No
                }
            };
            if let Some(m) = failed {
                self.say(DECK_NAMES[i], "error", &format!("Could not play {m}"));
                let was = {
                    let mut st = self.eng.st.lock();
                    let w = st.decks[i].active();
                    if let Some(id) = st.decks[i].song {
                        drop(st);
                        if let Some(s) = self.lib.lock().song_mut(id) {
                            s.gone = true;
                        }
                        st = self.eng.st.lock();
                    }
                    st.decks[i].eject();
                    w
                };
                if was && i < 2 && dj != DjMode::Manual && !self.eng.st.lock().decks[1 - i].active() {
                    self.next(i, false);
                }
                continue;
            }
            match act {
                Do::No => {}
                Do::Start => {
                    let other_busy = self.eng.st.lock().decks[1 - i].active();
                    if other_busy {
                        self.eng.st.lock().decks[i].next_started = true;
                    } else {
                        let short = {
                            let st = self.eng.st.lock();
                            let d = &st.decks[i];
                            x.skip_short && d.dur_s() <= x.short_secs as f64
                        };
                        self.auto_next(i, !short && x.mode != XMode::Disabled, &x);
                    }
                }
                Do::End => self.deck_ended(i, dj),
            }
        }
    }
    /// The automatic crossfade into the next song.
    fn auto_next(self: &C, from: usize, fade: bool, x: &XFadeCfg) {
        let to = 1 - from;
        let ready = {
            let st = self.eng.st.lock();
            st.decks[to].loaded() && !st.decks[to].active()
        };
        if !ready && !self.cue_up(to) {
            self.eng.st.lock().decks[from].next_started = true;
            return;
        }
        let xi = self.xcfg(to);
        {
            let mut st = self.eng.st.lock();
            let d = &mut st.decks[from];
            d.next_started = true;
            if fade && x.fade_out.on {
                let left = (d.rem_s() * 1000.0) as u32;
                d.fade_to(false, x.fade_out.ms.min(left.max(50)), x.fade_out.level, x.fade_out.curve, After::Nothing);
            }
            let n = &mut st.decks[to];
            n.play();
            let short = xi.skip_short && n.track().map(|t| t.total() / SR as usize <= xi.short_secs as usize && t.total() > 0).unwrap_or(false);
            if fade && xi.fade_in.on && !short {
                n.fade_to(true, xi.fade_in.ms, xi.fade_in.level, xi.fade_in.curve, After::Nothing);
            }
        }
        self.announce(to);
    }
    fn deck_ended(self: &C, i: usize, dj: DjMode) {
        let (id, began) = {
            let mut st = self.eng.st.lock();
            let d = &mut st.decks[i];
            let r = (d.song, d.next_started);
            d.ended = false;
            if i < 2 && dj != DjMode::Manual {
                d.eject();
            } else {
                d.stop();
            }
            r
        };
        if let Some(id) = id {
            let erase = self.lib.lock().after_play(id);
            if let Some(f) = erase {
                if std::fs::remove_file(&f).is_ok() {
                    self.say("Library", "info", &format!("Erased after playing: {f}"));
                }
            }
        }
        if i < 2 && dj != DjMode::Manual && !began && !self.eng.st.lock().decks[1 - i].active() {
            self.next(i, false);
        }
    }
    /// Everything that can wait half a second.
    fn tick_slow(self: &C) {
        let (dj, rec, idle, wait, rules, req, inc) = {
            let c = self.cfg.lock();
            (c.dj, c.recovery, c.max_idle, c.max_wait, c.rules.clone(), c.req.clone(), c.req_inc)
        };
        // Requests become queue entries once their delay is over.
        let n = self.lib.lock().release_requests(&req, inc).len();
        if n > 0 {
            self.say("Requests", "info", &format!("{n} request(s) moved to the queue"));
        }
        // Keep the queue filled.
        if dj == DjMode::Auto {
            for _ in 0..rules.min_queue {
                if self.lib.lock().queue.len() >= rules.min_queue as usize {
                    break;
                }
                match self.choose_next() {
                    Some(id) => self.lib.lock().enqueue(id, false, None),
                    None => break,
                }
            }
        }
        // Have the spare deck loaded ahead of time.
        let (a, b) = {
            let st = self.eng.st.lock();
            (st.decks[0].active(), st.decks[1].active())
        };
        if dj != DjMode::Manual && (a ^ b) {
            let spare = if a { 1 } else { 0 };
            let (empty, rem) = {
                let st = self.eng.st.lock();
                (!st.decks[spare].loaded(), st.decks[1 - spare].rem_s())
            };
            let long = self.eng.st.lock().decks[1 - spare].live();
            if empty && rem < 20.0 && !long {
                self.cue_up(spare);
            }
        }
        // Beats per minute for loaded songs.
        for i in 0..DECKS {
            let t = {
                let st = self.eng.st.lock();
                let d = &st.decks[i];
                if d.bpm == 0.0 && d.kind == 'S' { d.track().cloned().map(|t| (t, d.song)) } else { None }
            };
            if let Some((t, id)) = t {
                if t.is_done() && !t.live {
                    let b = t.bpm().unwrap_or(0.0);
                    let mut st = self.eng.st.lock();
                    if st.decks[i].song == id {
                        st.decks[i].bpm = if b > 0.0 { b } else { -1.0 };
                    }
                    drop(st);
                    if let Some(id) = id {
                        let ms = (t.len() as u64 * 1000 / SR as u64) as u32;
                        let mut l = self.lib.lock();
                        if let Some(s) = l.song_mut(id) {
                            if b > 0.0 {
                                s.bpm = b.round() as u32;
                            }
                            if s.dur == 0 {
                                s.dur = ms;
                            }
                        }
                    }
                }
            }
        }
        // Auto recovery when nothing has been on air for too long.
        if rec && dj == DjMode::Auto {
            let quiet = {
                let st = self.eng.st.lock();
                !st.decks.iter().any(|d| d.active()) && !st.mic_on
            };
            let any = { let l = self.lib.lock(); !l.queue.is_empty() || l.songs.iter().any(|s| !s.gone && s.kind == 'S') };
            let mut au = self.auto.lock();
            let was_running = au.plays > 0 || self.plays.load(Relaxed) > 0;
            if quiet && any && was_running {
                let since = *au.idle_since.get_or_insert_with(Instant::now);
                if au.recover_at.is_none() && since.elapsed() > Duration::from_secs(idle as u64) {
                    au.recover_at = Some(Instant::now() + Duration::from_secs(wait as u64));
                    drop(au);
                    self.say("Virtual DJ", "warning", "Players idle too long; auto recovery started");
                } else if au.recover_at.map(|t| Instant::now() >= t).unwrap_or(false) {
                    au.recover_at = None;
                    au.idle_since = None;
                    drop(au);
                    self.say("Virtual DJ", "info", "Starting auto recovery");
                    self.play(0, false);
                }
            } else {
                au.idle_since = None;
                au.recover_at = None;
            }
        } else {
            let mut au = self.auto.lock();
            au.idle_since = None;
            au.recover_at = None;
        }
        self.schedule();
        // Listener history for the graph.
        let v = self.viewers().0;
        let t = chrono::Local::now().timestamp();
        let mut l = self.listeners.lock();
        if l.last().map(|x| t - x.0 >= 10).unwrap_or(true) {
            l.push((t, v));
            let n = l.len();
            if n > 8640 {
                l.drain(..n - 8640);
            }
        }
    }
    fn schedule(self: &C) {
        let n = now();
        let due: Vec<Event> = {
            let mut c = self.cfg.lock();
            let mut out = vec![];
            for e in c.events.iter_mut() {
                let mut spent = vec![];
                for (k, t) in e.times.iter().enumerate() {
                    if let Some(at) = due_time(t, n) {
                        let key = format!("{}", at.format("%Y-%m-%d %H:%M:%S"));
                        if n >= at && n - at < CDur::seconds(30) && e.last != key {
                            e.last = key;
                            out.push(e.clone());
                            if !t.recurring {
                                spent.push(k);
                            }
                        }
                    }
                }
                for k in spent.into_iter().rev() {
                    e.times.remove(k);
                }
            }
            out
        };
        for e in due {
            self.run_event(&e);
        }
    }
    pub fn run_event(self: &C, e: &Event) {
        self.say("Scheduler", "info", &format!("Executing event: {}", e.name));
        self.mark();
        match &e.action {
            Action::Clockwheel(f) => {
                let text = if Path::new(f).exists() { std::fs::read_to_string(f).unwrap_or_default() } else { String::new() };
                if text.trim().is_empty() {
                    self.say("Scheduler", "error", "Clockwheel file is missing or empty");
                } else {
                    self.cfg.lock().clockwheel = text;
                    self.cfg.lock().logic = Logic::Clockwheel;
                    self.auto.lock().wheel_line = 0;
                    self.say("Scheduler", "info", "New clockwheel loaded");
                }
            }
            Action::Queue(t) => {
                let n = self.queue_lines(t);
                self.say("Scheduler", "info", &format!("{n} song(s) queued"));
            }
            Action::Script(f) => {
                let s = crate::pal::Script::new(f, false);
                s.start(self);
                self.scripts.lock().push(s);
                self.say("Scheduler", "info", "PAL script started");
            }
            Action::Encoders(on) => {
                for e in self.enc.lock().iter() {
                    if *on { e.start(self) } else { e.stop() }
                }
                self.say("Scheduler", "info", if *on { "Encoders started" } else { "Encoders stopped" });
            }
        }
    }
    pub fn csv(&self, ids: &[Id]) -> String {
        let l = self.lib.lock();
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut o = String::from("Artist,Title,Album,Year,Genre,Duration,Type,Weight,Plays,Filename\r\n");
        for s in ids.iter().filter_map(|i| l.song(*i)) {
            o += &format!("{},{},{},{},{},{},{},{},{},{}\r\n", q(&s.artist), q(&s.title), q(&s.album), q(&s.year), q(&s.genre), mmss(s.dur), s.kind, s.weight, s.count, q(&s.file));
        }
        o
    }
    pub fn m3u(&self, ids: &[Id]) -> String {
        let l = self.lib.lock();
        let mut o = String::from("#EXTM3U\r\n");
        for s in ids.iter().filter_map(|i| l.song(*i)) {
            o += &format!("#EXTINF:{},{}\r\n{}\r\n", s.dur / 1000, s.combine(), s.file);
        }
        o
    }
}

/// When a schedule entry last came due (today or just before midnight).
pub fn due_time(t: &EvTime, n: chrono::NaiveDateTime) -> Option<chrono::NaiveDateTime> {
    let tm = NaiveTime::parse_from_str(&t.time, "%H:%M:%S").or(NaiveTime::parse_from_str(&t.time, "%H:%M")).ok()?;
    if !t.recurring {
        let d = NaiveDate::parse_from_str(&t.date, "%Y-%m-%d").ok()?;
        return Some(d.and_time(tm));
    }
    for back in 0..2 {
        let d = n.date() - CDur::days(back);
        let at = d.and_time(tm);
        if at <= n && day_ok(t.day, d.weekday().number_from_monday() as usize) {
            return Some(at);
        }
    }
    None
}
/// `day` indexes DAYS; `wd` is 1 (Monday) to 7 (Sunday).
pub fn day_ok(day: usize, wd: usize) -> bool {
    match day {
        0 => true,
        1..=7 => day == wd,
        8 => wd <= 5,
        9 => wd >= 6,
        _ => wd >= 5,
    }
}

#[derive(Clone, PartialEq)]
pub enum Dest {
    Cat(Id),
    Type(char),
    QueueTop,
    QueueBottom,
    Library,
}
impl Dest {
    fn kind(&self) -> char {
        match self {
            Dest::Type(k) => *k,
            _ => 'S',
        }
    }
}

pub fn walk(p: &Path, sub: bool, out: &mut Vec<PathBuf>) {
    let mut l: Vec<PathBuf> = std::fs::read_dir(p).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
    l.sort();
    for f in l {
        if f.is_dir() {
            if sub {
                walk(&f, true, out);
            }
        } else if is_audio(&f) {
            out.push(f);
        }
        if out.len() > 200_000 {
            return;
        }
    }
}
/// Reads M3U, PLS and ASX/WPL playlists: files and web addresses.
pub fn read_playlist(p: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let (mut f, mut u) = (vec![], vec![]);
    let b = std::fs::read(p).unwrap_or_default();
    let s = String::from_utf8(b.clone()).unwrap_or_else(|_| b.iter().map(|c| *c as char).collect());
    let base = p.parent().unwrap_or(Path::new(""));
    let mut put = |x: &str| {
        let x = x.trim().trim_matches('"');
        if x.is_empty() {
            return;
        }
        if x.contains("://") {
            u.push(x.to_string());
            return;
        }
        let q = PathBuf::from(x);
        f.push(if q.is_absolute() { q } else { base.join(q) });
    };
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "pls" => s.lines().filter(|l| l.to_lowercase().starts_with("file")).for_each(|l| put(l.split_once('=').map(|x| x.1).unwrap_or(""))),
        "asx" | "wpl" => {
            for k in ["href=\"", "src=\"", "HREF=\"", "Src=\""] {
                for part in s.split(k).skip(1) {
                    put(part.split('"').next().unwrap_or(""));
                }
            }
        }
        "m3u" | "m3u8" => s.lines().filter(|l| !l.trim_start().starts_with('#')).for_each(&mut put),
        _ => {}
    }
    (f, u)
}

pub fn read_tags(p: &Path, kind: char, weight: f32) -> Option<Song> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{Accessor, ItemKey};
    if !p.is_file() {
        return None;
    }
    let mut s = Song { file: p.to_string_lossy().into(), kind, weight, ..Default::default() };
    let t = lofty::probe::Probe::open(p).ok().and_then(|x| x.guess_file_type().ok()).and_then(|x| x.read().ok());
    if let Some(t) = t {
        s.dur = t.properties().duration().as_millis() as u32;
        if let Some(g) = t.primary_tag().or(t.first_tag()) {
            s.artist = g.artist().map(|x| x.to_string()).unwrap_or_default();
            s.title = g.title().map(|x| x.to_string()).unwrap_or_default();
            s.album = g.album().map(|x| x.to_string()).unwrap_or_default();
            s.genre = g.genre().map(|x| x.to_string()).unwrap_or_default();
            s.year = g.year().map(|x| x.to_string()).unwrap_or_default();
            s.trackno = g.track().unwrap_or(0);
            let k = |k: ItemKey| g.get_string(&k).unwrap_or("").to_string();
            s.composer = k(ItemKey::Composer);
            s.isrc = k(ItemKey::Isrc);
            s.label = k(ItemKey::Label);
            s.lyrics = k(ItemKey::Lyrics);
            s.bpm = k(ItemKey::IntegerBpm).parse().or_else(|_| k(ItemKey::Bpm).parse()).unwrap_or(0);
        }
    }
    if s.title.trim().is_empty() {
        let n = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        match n.split_once(" - ") {
            Some((a, b)) if s.artist.is_empty() => {
                s.artist = a.trim().into();
                s.title = b.trim().into();
            }
            _ => s.title = n,
        }
    }
    Some(s)
}
pub fn write_tags(s: &Song) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::tag::{Accessor, ItemKey, Tag, TagExt};
    if s.file.contains("://") {
        return Ok(());
    }
    let mut t = lofty::read_from_path(&s.file).map_err(|e| e.to_string())?;
    if t.primary_tag().is_none() {
        let k = t.primary_tag_type();
        t.insert_tag(Tag::new(k));
    }
    let g = t.primary_tag_mut().ok_or("this file type has no tags")?;
    g.set_artist(s.artist.clone());
    g.set_title(s.title.clone());
    g.set_album(s.album.clone());
    g.set_genre(s.genre.clone());
    if let Ok(y) = s.year.parse() {
        g.set_year(y);
    }
    if s.trackno > 0 {
        g.set_track(s.trackno);
    }
    for (k, v) in [(ItemKey::Composer, &s.composer), (ItemKey::Isrc, &s.isrc), (ItemKey::Label, &s.label), (ItemKey::Lyrics, &s.lyrics)] {
        if !v.is_empty() {
            g.insert_text(k, v.clone());
        }
    }
    g.save_to_path(&s.file, WriteOptions::default()).map_err(|e| e.to_string())
}
pub fn clock() -> String {
    let n = chrono::Local::now();
    format!("{:02}:{:02}:{:02}", n.hour(), n.minute(), n.second())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A tone whose level (dB) follows `db(t)` for `secs` seconds.
    fn tone(secs: f64, db: impl Fn(f64) -> f64) -> Arc<Track> {
        let n = (secs * SR as f64) as usize;
        let v: Vec<i16> = (0..n)
            .flat_map(|i| {
                let t = i as f64 / SR as f64;
                let s = ((t * 441.0 * std::f64::consts::TAU).sin() * 10f64.powf(db(t) / 20.0) * 32767.0) as i16;
                [s, s]
            })
            .collect();
        Track::from_samples(&v)
    }
    /// Measures where the automatic crossfade starts on fading tracks, against mechanics.json
    /// (trigger -7 dB, overlap 100..6000 ms, no crossfade for tracks of 65 s or less).
    /// Songs from the old data folder are found again in the new one (the rename bug).
    #[test]
    fn songs_follow_renamed_data_folder() {
        let root = std::env::temp_dir().join("obp-relink-test");
        let (old, new) = (root.join("Jorge Studio Broadcaster"), root.join("Open Broadcast Pro"));
        std::fs::create_dir_all(new.join("music")).unwrap();
        std::fs::write(new.join("music").join("a.mp3"), b"x").unwrap();
        let c = Core::start(new.clone(), true);
        let id = {
            let mut l = c.lib.lock();
            let id = l.add(Song { file: old.join("music").join("a.mp3").to_string_lossy().into_owned(), kind: 'S', ..Default::default() });
            l.song_mut(id).unwrap().gone = true;
            id
        };
        c.relink_old_folder();
        let l = c.lib.lock();
        let s = l.song(id).unwrap();
        assert!(!s.gone && Path::new(&s.file).exists() && s.file.contains("Open Broadcast Pro"), "{}", s.file);
    }
    #[test]
    fn measured_crossfade_point_matches_sheet() {
        let x = XFadeCfg::default();
        let secs = |f: usize| f as f64 / SR as f64;
        // 80 s at -1 dB, then a fade to -40 dB over 5 s; the track ends there.
        let fade = |t: f64| if t < 80.0 { -1.0 } else { -1.0 - 39.0 * (t - 80.0) / 5.0 };
        let t = tone(85.0, fade);
        let p = secs(xfade_point(&t, 0, t.len(), &x));
        let want = 80.0 + 5.0 * (x.trigger_db as f64 + 1.0).abs() / 39.0; // where it drops below -7 dB
        assert!((p - want).abs() < 0.03, "crossfade at {p:.3} s, expected {want:.3} s");
        // A long quiet tail: the overlap stops at the longest (6 s).
        let t = tone(95.0, |t| if t < 80.0 { -1.0 } else { -30.0 });
        let p = secs(xfade_point(&t, 0, t.len(), &x));
        assert!((95.0 - p - x.max_ms as f64 / 1000.0).abs() < 0.01, "overlap {:.3} s", 95.0 - p);
        // Loud to the very end: the overlap is the shortest (100 ms).
        let t = tone(70.0, |_| -1.0);
        let p = secs(xfade_point(&t, 0, t.len(), &x));
        assert!((70.0 - p - x.min_ms as f64 / 1000.0).abs() < 0.01, "overlap {:.3} s", 70.0 - p);
        // 65 s or shorter: no crossfade, the next song starts at the end.
        let t = tone(65.0, fade);
        assert_eq!(xfade_point(&t, 0, t.len(), &x), t.len());
    }
    /// Measures where the gap killer trims a song, against mechanics.json (front -20 dB,
    /// back -24 dB, clicks of 10 ms ignored, end after 15 s of silence).
    #[test]
    fn measured_gap_killer_matches_sheet() {
        let g = GapCfg::default();
        let secs = |f: usize| f as f64 / SR as f64;
        // Fade in -40 → -1 dB over 4 s, steady to 10 s, fade out -1 → -40 dB over 4 s,
        // then quiet with a 5 ms click at 14.5 s; 16 s in all.
        let lvl = |t: f64| {
            if (14.5..14.505).contains(&t) {
                -1.0
            } else if t < 4.0 {
                -40.0 + 39.0 * t / 4.0
            } else if t < 10.0 {
                -1.0
            } else if t < 14.0 {
                -1.0 - 39.0 * (t - 10.0) / 4.0
            } else {
                -90.0
            }
        };
        let t = tone(16.0, lvl);
        let blip = if g.blips { g.blip_ms } else { 0 };
        let front = secs(t.front(g.front_db, blip));
        let back = secs(t.back(g.back_db, blip));
        let want_front = 4.0 * (40.0 + g.front_db as f64) / 39.0; // where it gets louder than -20 dB
        let want_back = 10.0 + 4.0 * (-1.0 - g.back_db as f64) / 39.0; // last moment louder than -24 dB
        assert!((front - want_front).abs() < 0.03, "front trim {front:.3} s, expected {want_front:.3} s");
        assert!((back - want_back).abs() < 0.03, "back trim {back:.3} s, expected {want_back:.3} s (the click must be ignored)");
        // Silence in the middle longer than the limit ends the song there.
        let t = tone(40.0, |t| if (5.0..25.0).contains(&t) { -90.0 } else { -1.0 });
        let gap = t.long_gap(g.back_db, g.max_gap).map(secs).unwrap();
        assert!((gap - 5.0).abs() < 0.03, "song ends at {gap:.3} s");
        let t = tone(40.0, |t| if (5.0..(5.0 + g.max_gap as f64 - 1.0)).contains(&t) { -90.0 } else { -1.0 });
        assert!(t.long_gap(g.back_db, g.max_gap).is_none(), "a shorter silence is kept");
    }
    #[test]
    fn days() {
        assert!(day_ok(0, 3) && day_ok(8, 5) && !day_ok(8, 6) && day_ok(9, 7) && day_ok(10, 5) && !day_ok(10, 4));
    }
    #[test]
    fn due() {
        let n = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(10, 0, 5).unwrap();
        let t = EvTime { time: "10:00:00".into(), recurring: true, day: 2, date: String::new() };
        assert_eq!(due_time(&t, n).unwrap().hour(), 10); // 1 Dec 2026 is a Tuesday
        let t = EvTime { day: 3, ..t };
        assert!(due_time(&t, n).is_none());
    }
    fn until(secs: u64, what: &str, mut f: impl FnMut() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(secs), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    /// The whole studio without a sound card: crossfade, queue, encoders, requests, scripts.
    #[test]
    fn studio_end_to_end() {
        let dir = std::env::temp_dir().join("open-broadcast-pro-test");
        let _ = std::fs::remove_dir_all(&dir);
        let c = Core::start(dir.clone(), true);
        assert_eq!(c.lib.lock().songs.iter().filter(|s| s.kind == 'S').count(), 8);
        // A stand-in for a streaming server: checks the login and counts the audio bytes.
        let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = srv.local_addr().unwrap().port();
        let got = Arc::new(Mutex::new(Vec::<u8>::new()));
        let g2 = got.clone();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut s, _) = srv.accept().unwrap();
            let mut b = [0u8; 4096];
            let n = s.read(&mut b).unwrap();
            g2.lock().extend(&b[..n]);
            s.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
            while let Ok(n) = s.read(&mut b) {
                if n == 0 {
                    break;
                }
                g2.lock().extend(&b[..n]);
            }
        });
        let ice = crate::encoder::Enc::new(EncCfg { id: 1, server: Server::Icecast, host: "127.0.0.1".into(), port, titles: false, ..Default::default() });
        let file = crate::encoder::Enc::new(EncCfg { id: 2, server: Server::File, ..Default::default() });
        let wav = crate::encoder::Enc::new(EncCfg { id: 3, server: Server::File, kind: EncKind::Wav, ..Default::default() });
        let ogg = crate::encoder::Enc::new(EncCfg { id: 4, server: Server::File, kind: EncKind::Ogg, ..Default::default() });
        let aac = crate::encoder::Enc::new(EncCfg { id: 5, server: Server::File, kind: EncKind::Aac, ..Default::default() });
        for e in [&ice, &file, &wav, &ogg, &aac] {
            e.start(&c);
        }
        c.play(0, false);
        until(10, "deck A plays", || c.eng.st.lock().decks[0].state == St::Playing);
        until(20, "deck A analysed", || { let s = c.eng.st.lock(); s.decks[0].xfade.is_some() && s.decks[0].end.is_some() });
        until(10, "sound is heard", || c.eng.st.lock().vu[0] > 0.01);
        let first = c.lib.lock().onair;
        // Jump to just before the crossfade point: deck B must come in by itself.
        {
            let mut st = c.eng.st.lock();
            let x = st.decks[0].xfade.unwrap();
            let e = st.decks[0].end.unwrap();
            assert!(x < e && e - x <= SR as usize * 6, "crossfade overlap");
            st.decks[0].seek(x as f64 - SR as f64 * 0.5);
        }
        until(10, "deck B comes in", || c.eng.st.lock().decks[1].state == St::Playing);
        assert!(c.eng.st.lock().decks[0].state == St::Playing, "both decks overlap");
        until(15, "deck A lets go", || c.eng.st.lock().decks[0].song != first);
        assert_ne!(c.lib.lock().onair, first);
        assert_eq!(c.lib.lock().history.len(), 2);
        // Skip on until the queue is used up.
        for _ in 0..3 {
            let l = c.lead();
            c.next(l, false);
            std::thread::sleep(Duration::from_millis(400));
        }
        let n = c.lib.lock().history.len();
        assert!(n >= 5, "keeps playing: {n}");
        // Time stretch keeps time.
        let l = c.lead();
        until(20, "lead decoded", || c.eng.st.lock().decks[l].track().map(|t| t.is_done()).unwrap_or(false));
        {
            let mut st = c.eng.st.lock();
            st.decks[l].seek(SR as f64 * 20.0);
            st.decks[l].tempo = 20.0;
        }
        std::thread::sleep(Duration::from_millis(2000));
        {
            let p = c.eng.st.lock().decks[l].pos / SR as f64 - 20.0;
            assert!((2.1..2.9).contains(&p), "tempo +20% moved {p:.2}s in 2s");
        }
        // Scripts
        let f = dir.join("scripts").join("t.pal");
        std::fs::write(&f, "procedure Say(t : String);\nbegin\n  WriteLn(t);\nend;\nfunction Fact(n : Integer) : Integer;\nbegin\n  if n <= 1 then begin Result := 1; Exit; end;\n  Fact := n * Fact(n - 1);\nend;\nvar Q : TDataSet;\nvar i : Integer;\nSay('fact ' + IntToStr(Fact(5)));\nQ := Query('SELECT title FROM songlist WHERE artist = :a ORDER BY title', ['Neon Harbor'], True);\nwhile not Q.EOF do begin Say(Q['title']); Q.Next; end;\nfor i := 1 to 3 do WriteLn('n' + IntToStr(i));\nQueue.Clear;\nCat['Tracks'].QueueBottom(smRandom, NoRules);\nif Queue.Count = 1 then WriteLn('one') else WriteLn('bad');\nPAL.WaitForTime(T['+00:00:01']);\nWriteLn('done');").unwrap();
        let s = crate::pal::Script::new(&f.to_string_lossy(), false);
        s.start(&c);
        until(10, "script ends", || !s.running.load(Relaxed));
        assert_eq!(*s.out.lock(), vec!["fact 120", "Night Signal", "Slow Tide", "n1", "n2", "n3", "one", "done"]);
        // Web requests
        c.cfg.lock().req.port = 12871;
        crate::net::start(&c);
        until(5, "request port", || c.http.lock().contains("12871"));
        let free = c.lib.lock().songs.iter().find(|s| s.kind == 'S' && s.played.is_none()).map(|s| s.id);
        if let Some(id) = free {
            let a = crate::net::get(&format!("http://127.0.0.1:12871/req/?songID={id}&host=9.9.9.9")).unwrap();
            assert!(a.contains("<code>"), "{a}");
        }
        assert!(crate::net::get("http://127.0.0.1:12871/?q=neon").unwrap().contains("Neon Harbor"));
        let a = crate::net::get("http://127.0.0.1:12871/req/?songID=99999&host=9.9.9.8").unwrap();
        assert!(a.contains("703"), "{a}");
        // Schedule and web pages
        c.run_event(&Event { id: 1, name: "t".into(), times: vec![], action: Action::Queue("Cat['Music (All)'].QueueTop(smLRP, NoRules);".into()), last: String::new() });
        assert!(!c.lib.lock().queue.is_empty());
        crate::net::generate(&c);
        assert!(std::fs::read_to_string(dir.join("output").join("playing.html")).unwrap().contains("My Station"));
        // Encoders
        for e in [&ice, &file, &wav, &ogg, &aac] {
            e.stop();
        }
        until(5, "encoders stop", || ![&ice, &file, &wav, &ogg, &aac].iter().any(|e| e.running.load(Relaxed)));
        let b = got.lock().clone();
        assert!(b.starts_with(b"SOURCE /live HTTP/1.0"), "login");
        assert!(b.len() > 80_000, "{} bytes streamed", b.len());
        let n = std::fs::read_dir(dir.join("archive")).unwrap().count();
        assert_eq!(n, 4, "mp3, wav, ogg and aac archives: {:?}", aac.detail.lock());
        for p in std::fs::read_dir(dir.join("archive")).unwrap() {
            let p = p.unwrap().path();
            let t = Track::open(&p.to_string_lossy());
            until(20, "archive decodes", || t.is_done());
            let secs = t.len() as f64 / SR as f64;
            assert!(secs > 5.0, "{p:?} holds {secs:.1}s {:?}", t.error.lock());
            assert!(t.levels.read().iter().cloned().fold(0.0, f32::max) > 0.05, "{p:?} is silent");
        }
        // Everything survives a restart.
        c.save();
        let l: Library = read_json(&dir.join("library.json")).unwrap();
        assert_eq!(l.songs.len(), c.lib.lock().songs.len());
        c.quit.store(true, Relaxed);
        c.eng.quit.store(true, Relaxed);
    }
}

#[cfg(test)]
mod device_check {
    use super::*;
    /// The whole studio on the real sound card with a copy of the user's data:
    /// `cargo test real_studio -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_studio() {
        let app = PathBuf::from(std::env::var("APPDATA").unwrap());
        let src = app.join("Open Broadcast Pro");
        let root = std::env::temp_dir().join("obp-real-studio");
        let dir = root.join("Open Broadcast Pro");
        for sub in ["music", "sound"] {
            let _ = std::fs::create_dir_all(dir.join(sub));
            for e in std::fs::read_dir(src.join(sub)).unwrap().flatten() {
                let _ = std::fs::copy(e.path(), dir.join(sub).join(e.file_name()));
            }
        }
        std::fs::copy(src.join("studio.json"), dir.join("studio.json")).unwrap();
        // The library as the user has it, with its old-folder paths moved under the test root.
        let esc = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        let lib = std::fs::read_to_string(src.join("library.json")).unwrap().replace(&esc(&app), &esc(&root));
        std::fs::write(dir.join("library.json"), lib).unwrap();
        let c = Core::start(dir, false);
        std::thread::sleep(Duration::from_secs(3));
        let fx = c.lib.lock().songs.iter().find(|s| s.kind == 'X').map(|s| (s.id, s.file.clone()));
        println!("fx = {fx:?}");
        if let Some((id, _)) = fx {
            c.fx_play(id);
        }
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(400));
            let s = c.eng.st.lock();
            println!("FX out={} fx_voices={} vu={:?} fx_vol={} fx_air={} main_on={} mute={} main_vol={}", c.eng.out_info.lock(), s.fx.len(), s.vu, s.fx_vol, s.fx_air, s.main_on, s.mute, s.main_vol);
        }
        c.play(0, false);
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(500));
            let s = c.eng.st.lock();
            let d = &s.decks[0];
            println!("DECK title={} state={:?} pos={:.0} vol={} air={} vu={:?} out_vu={:?} log={:?}", d.title, d.state, d.pos, d.vol, d.air, d.vu, s.vu, c.log.lock().last().map(|l| l.msg.clone()));
        }
    }
}
