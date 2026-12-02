//! The media library: songs, categories, queue, history, requests and song selection.
use crate::config::{ReqRules, Rules};
use chrono::{Duration, Local, NaiveDateTime};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type Id = u64;
pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

pub const TYPES: [(char, &str); 10] = [
    ('S', "Normal song"),
    ('I', "Station ID"),
    ('P', "Promo"),
    ('J', "Jingle"),
    ('A', "Advertisement"),
    ('N', "Syndicated news"),
    ('V', "Interviews"),
    ('X', "Sound FX"),
    ('C', "Unknown content"),
    ('?', "Unknown"),
];
pub const LIMIT_ACTIONS: [&str; 3] = ["none", "remove", "erase"];
pub const BANDS: [(&str, f32, f32); 6] = [
    ("Power hit", 80.0, 101.0),
    ("Heavy rotation", 60.0, 80.0),
    ("Medium rotation", 40.0, 60.0),
    ("Light rotation", 20.0, 40.0),
    ("Rare rotation", 10.0, 20.0),
    ("No rotation", 0.0, 10.0),
];
pub fn band(w: f32) -> &'static str {
    BANDS.iter().find(|b| w >= b.1 && w < b.2).map(|b| b.0).unwrap_or(if w < 0.0 { "No rotation" } else { "Power hit" })
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Song {
    pub id: Id,
    pub file: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub year: String,
    pub genre: String,
    pub label: String,
    pub pline: String,
    pub composer: String,
    pub isrc: String,
    pub catalog: String,
    pub upc: String,
    pub trackno: u32,
    pub website: String,
    pub buycd: String,
    pub picture: String,
    pub lyrics: String,
    pub info: String,
    pub mood: String,
    pub rating: u32,
    pub kind: char,
    pub weight: f32,
    pub balance: f32,
    pub dur: u32, // ms
    pub bpm: u32,
    pub added: NaiveDateTime,
    pub played: Option<NaiveDateTime>,
    pub artist_played: Option<NaiveDateTime>,
    pub album_played: Option<NaiveDateTime>,
    pub title_played: Option<NaiveDateTime>,
    pub count: u32,
    pub requested: u32,
    pub last_req: Option<NaiveDateTime>,
    pub overlay: bool,
    pub rights: String,
    pub limit: u32,
    pub limit_action: String,
    pub cue_start: Option<u32>,
    pub cue_intro: Option<u32>,
    pub cue_outro: Option<u32>,
    pub cue_end: Option<u32>,
    pub cue_xfade: Option<u32>,
    pub cue_extra: Vec<(String, u32)>,
    pub gain: f32,
    pub gap: bool,
    pub fade: Option<crate::config::XFadeCfg>,
    pub gone: bool,
}
impl Default for Song {
    fn default() -> Self {
        Song {
            id: 0,
            file: String::new(),
            artist: String::new(),
            title: String::new(),
            album: String::new(),
            year: String::new(),
            genre: String::new(),
            label: String::new(),
            pline: String::new(),
            composer: String::new(),
            isrc: String::new(),
            catalog: String::new(),
            upc: String::new(),
            trackno: 0,
            website: String::new(),
            buycd: String::new(),
            picture: String::new(),
            lyrics: String::new(),
            info: String::new(),
            mood: String::new(),
            rating: 0,
            kind: 'S',
            weight: 50.0,
            balance: 0.0,
            dur: 0,
            bpm: 0,
            added: now(),
            played: None,
            artist_played: None,
            album_played: None,
            title_played: None,
            count: 0,
            requested: 0,
            last_req: None,
            overlay: false,
            rights: "broadcast".into(),
            limit: 0,
            limit_action: "none".into(),
            cue_start: None,
            cue_intro: None,
            cue_outro: None,
            cue_end: None,
            cue_xfade: None,
            cue_extra: vec![],
            gain: 0.0,
            gap: true,
            fade: None,
            gone: false,
        }
    }
}
impl Song {
    pub fn combine(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} - {}", self.artist, self.title) }
    }
}
pub fn mmss(ms: u32) -> String {
    let s = (ms + 500) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: Id,
    pub name: String,
    pub parent: Id, // 0 = top of "Playlist"
    pub songs: Vec<Id>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct QItem {
    pub qid: Id,
    pub song: Id,
    pub req: Option<Id>,
    /// Filled for "Mic / Linein" entries instead of a song.
    pub mic: Option<u32>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Hist {
    pub song: Id,
    pub file: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub dur: u32,
    pub at: NaiveDateTime,
    pub listeners: u32,
    pub kind: char,
    pub label: String,
    pub isrc: String,
    pub composer: String,
    pub request: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: Id,
    pub song: Id,
    pub at: NaiveDateTime,
    pub host: String,
    pub name: String,
    pub msg: String,
    pub code: u32,
    pub eta: NaiveDateTime,
    pub status: String, // new, pending, played, ignored
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sel {
    Weighted,
    Priority,
    Random,
    Mrp,
    Lrp,
    Mrpa,
    Lrpa,
    Lemming,
}
pub const SELS: [(Sel, &str, &str); 8] = [
    (Sel::Weighted, "smWeighted", "Lowest balance first"),
    (Sel::Priority, "smPriority", "Highest weight first"),
    (Sel::Random, "smRandom", "Random"),
    (Sel::Mrp, "smMRP", "Most recently played"),
    (Sel::Lrp, "smLRP", "Least recently played"),
    (Sel::Mrpa, "smMRPA", "Most recently played artist"),
    (Sel::Lrpa, "smLRPA", "Least recently played artist"),
    (Sel::Lemming, "smLemmingLogic", "Random choice of logic"),
];

/// What a playlist view shows.
#[derive(Clone, PartialEq, Debug)]
pub enum View {
    Cat(Id),
    Type(char),
    AllType(char),
    Band(usize),
    Overlay(bool),
    Rights(&'static str, bool),
    Limit(u8),
    Group(&'static str, bool),
    GroupItem(&'static str, bool, String),
    Bin,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Library {
    pub next: Id,
    pub songs: Vec<Song>,
    pub cats: Vec<Category>,
    pub queue: Vec<QItem>,
    pub history: Vec<Hist>,
    pub requests: Vec<Request>,
    #[serde(skip)]
    pub idx: HashMap<Id, usize>,
    #[serde(skip)]
    pub files: HashMap<String, Id>,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    pub rev: u64,
    #[serde(skip)]
    pub onair: Option<Id>,
}

pub fn field(s: &Song, f: &str) -> String {
    match f {
        "artist" => s.artist.clone(),
        "title" => s.title.clone(),
        "album" => s.album.clone(),
        "year" => s.year.clone(),
        "genre" => s.genre.clone(),
        _ => String::new(),
    }
}
fn letter(s: &str) -> String {
    match s.trim().chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().to_string(),
        Some(_) => "0..9".into(),
        None => "<none>".into(),
    }
}

impl Library {
    pub fn reindex(&mut self) {
        self.idx = self.songs.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        self.files = self.songs.iter().map(|s| (s.file.to_lowercase(), s.id)).collect();
    }
    pub fn touch(&mut self) {
        self.dirty = true;
        self.rev += 1;
    }
    pub fn new_id(&mut self) -> Id {
        self.next += 1;
        self.next
    }
    pub fn song(&self, id: Id) -> Option<&Song> {
        self.idx.get(&id).and_then(|i| self.songs.get(*i))
    }
    pub fn song_mut(&mut self, id: Id) -> Option<&mut Song> {
        self.dirty = true;
        self.rev += 1;
        let i = *self.idx.get(&id)?;
        self.songs.get_mut(i)
    }
    pub fn add(&mut self, mut s: Song) -> Id {
        if let Some(id) = self.files.get(&s.file.to_lowercase()) {
            let id = *id;
            if let Some(o) = self.song_mut(id) {
                o.gone = false;
            }
            return id;
        }
        s.id = self.new_id();
        let id = s.id;
        self.files.insert(s.file.to_lowercase(), id);
        self.idx.insert(id, self.songs.len());
        self.songs.push(s);
        self.touch();
        id
    }
    pub fn cat(&self, id: Id) -> Option<&Category> {
        self.cats.iter().find(|c| c.id == id)
    }
    pub fn cat_mut(&mut self, id: Id) -> Option<&mut Category> {
        self.touch();
        self.cats.iter_mut().find(|c| c.id == id)
    }
    pub fn add_cat(&mut self, name: &str, parent: Id) -> Id {
        let mut n = name.trim().to_string();
        if n.is_empty() {
            n = "New category".into();
        }
        let base = n.clone();
        let mut k = 2;
        while self.cats.iter().any(|c| c.name.eq_ignore_ascii_case(&n)) {
            n = format!("{base} {k}");
            k += 1;
        }
        let id = self.new_id();
        self.cats.push(Category { id, name: n, parent, songs: vec![] });
        self.touch();
        id
    }
    pub fn delete_cat(&mut self, id: Id) {
        let kids: Vec<Id> = self.cats.iter().filter(|c| c.parent == id).map(|c| c.id).collect();
        for k in kids {
            self.delete_cat(k);
        }
        self.cats.retain(|c| c.id != id);
        self.touch();
    }
    pub fn put(&mut self, cat: Id, ids: &[Id]) {
        if let Some(c) = self.cat_mut(cat) {
            for i in ids {
                if !c.songs.contains(i) {
                    c.songs.push(*i);
                }
            }
        }
    }
    /// Songs of a view, in order.
    pub fn view(&self, v: &View) -> Vec<Id> {
        let by = |s: &&Song| !s.gone;
        let mut l: Vec<&Song> = match v {
            View::Cat(c) => {
                return self.cat(*c).map(|c| c.songs.iter().filter(|i| self.song(**i).map(|s| !s.gone).unwrap_or(false)).cloned().collect()).unwrap_or_default()
            }
            View::Type(t) | View::AllType(t) => {
                let placed: HashSet<Id> = if matches!(v, View::Type(_)) { HashSet::new() } else { HashSet::new() };
                self.songs.iter().filter(by).filter(|s| (s.kind == *t || (*t == 'C' && !"SXIJPANV".contains(s.kind))) && !placed.contains(&s.id)).collect()
            }
            View::Band(b) => self.songs.iter().filter(by).filter(|s| s.kind == 'S' && s.weight >= BANDS[*b].1 && s.weight < BANDS[*b].2).collect(),
            View::Overlay(o) => self.songs.iter().filter(by).filter(|s| s.overlay == *o).collect(),
            View::Rights(r, y) => self.songs.iter().filter(by).filter(|s| s.rights.contains(r) == *y).collect(),
            View::Limit(k) => self
                .songs
                .iter()
                .filter(by)
                .filter(|s| match k {
                    0 => s.limit == 0,
                    1 => s.limit == 1 && s.limit_action == "none",
                    2 => s.limit == 1 && s.limit_action == "remove",
                    3 => s.limit == 1 && s.limit_action == "erase",
                    _ => s.limit > 1,
                })
                .collect(),
            View::Group(..) => vec![],
            View::GroupItem(f, az, g) => self
                .songs
                .iter()
                .filter(by)
                .filter(|s| {
                    let x = field(s, f);
                    if *az { letter(&x) == *g } else if g == "<none>" { x.is_empty() } else { x == *g }
                })
                .collect(),
            View::Bin => self.songs.iter().filter(|s| s.gone).collect(),
        };
        l.sort_by(|a, b| (a.artist.to_lowercase(), a.title.to_lowercase()).cmp(&(b.artist.to_lowercase(), b.title.to_lowercase())));
        l.iter().map(|s| s.id).collect()
    }
    pub fn groups(&self, f: &str, az: bool) -> Vec<String> {
        let mut v: Vec<String> = self
            .songs
            .iter()
            .filter(|s| !s.gone)
            .map(|s| {
                let x = field(s, f);
                if az { letter(&x) } else if x.is_empty() { "<none>".into() } else { x }
            })
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }
    /// Finds a category by the name scripts use, such as 'Tracks' or 'Music (All)'.
    pub fn find_view(&self, name: &str) -> Option<View> {
        if let Some(c) = self.cats.iter().find(|c| c.name.eq_ignore_ascii_case(name)) {
            return Some(View::Cat(c.id));
        }
        for (t, n) in CONTENT {
            if n.eq_ignore_ascii_case(name) {
                return Some(View::Type(t));
            }
            if format!("{n} (All)").eq_ignore_ascii_case(name) {
                return Some(View::AllType(t));
            }
        }
        BANDS.iter().position(|b| b.0.eq_ignore_ascii_case(name)).map(View::Band)
    }

    pub fn choose(&self, pool: &[Id], mode: Sel, enforce: bool, r: &Rules) -> Option<Id> {
        let mut rng = rand::thread_rng();
        let mode = if mode == Sel::Lemming {
            [Sel::Weighted, Sel::Priority, Sel::Random, Sel::Lrp, Sel::Lrpa][rng.gen_range(0..5)]
        } else {
            mode
        };
        let mut l: Vec<&Song> = pool
            .iter()
            .filter_map(|i| self.song(*i))
            .filter(|s| !s.gone && (s.limit == 0 || s.count < s.limit))
            .collect();
        if enforce {
            l = self.allowed(l, r);
        }
        if l.is_empty() {
            return None;
        }
        let old = NaiveDateTime::MIN;
        match mode {
            Sel::Weighted => l.sort_by(|a, b| a.balance.total_cmp(&b.balance).then(b.weight.total_cmp(&a.weight))),
            Sel::Priority => l.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.balance.total_cmp(&b.balance))),
            Sel::Random => return Some(l[rng.gen_range(0..l.len())].id),
            Sel::Mrp => l.sort_by_key(|s| std::cmp::Reverse(s.played.unwrap_or(old))),
            Sel::Lrp => l.sort_by_key(|s| s.played.unwrap_or(old)),
            Sel::Mrpa => l.sort_by_key(|s| (std::cmp::Reverse(s.artist_played.unwrap_or(old)), s.played.unwrap_or(old))),
            Sel::Lrpa | Sel::Lemming => l.sort_by_key(|s| (s.artist_played.unwrap_or(old), s.played.unwrap_or(old))),
        }
        Some(l[0].id)
    }
    fn allowed<'a>(&self, l: Vec<&'a Song>, r: &Rules) -> Vec<&'a Song> {
        let n = now();
        let ok = |t: Option<NaiveDateTime>, m: u32| t.map(|t| t < n - Duration::minutes(m as i64)).unwrap_or(true);
        let mut q: Vec<&Song> = self.queue.iter().filter_map(|q| self.song(q.song)).collect();
        if let Some(s) = self.onair.and_then(|i| self.song(i)) {
            q.push(s);
        }
        let (mut qa, mut qt, mut ql, mut qi) = (HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
        for s in &q {
            qi.insert(s.id);
            qa.insert(s.artist.to_lowercase());
            qt.insert(s.title.to_lowercase());
            ql.insert(s.album.to_lowercase());
        }
        l.into_iter()
            .filter(|s| {
                ok(s.album_played.filter(|_| !s.album.is_empty()), r.album)
                    && ok(s.artist_played.filter(|_| !s.artist.is_empty()), r.artist)
                    && ok(s.title_played, r.title)
                    && ok(s.played, r.track)
                    && !qi.contains(&s.id)
                    && (s.artist.is_empty() || !qa.contains(&s.artist.to_lowercase()))
                    && !qt.contains(&s.title.to_lowercase())
                    && (s.album.is_empty() || !ql.contains(&s.album.to_lowercase()))
            })
            .collect()
    }
    /// Simple weighted rotation: one of the ten lowest-balance songs over the minimum weight.
    pub fn choose_weighted(&self, min: f32, enforce: bool, r: &Rules) -> Option<Id> {
        let mut l: Vec<&Song> = self.songs.iter().filter(|s| !s.gone && s.kind == 'S' && s.weight > min && (s.limit == 0 || s.count < s.limit)).collect();
        if enforce {
            l = self.allowed(l, r);
        }
        l.sort_by(|a, b| a.balance.total_cmp(&b.balance).then(b.weight.total_cmp(&a.weight)));
        l.truncate(10);
        if l.is_empty() {
            None
        } else {
            Some(l[rand::thread_rng().gen_range(0..l.len())].id)
        }
    }

    pub fn enqueue(&mut self, song: Id, top: bool, req: Option<Id>) {
        let qid = self.new_id();
        let it = QItem { qid, song, req, mic: None };
        if top { self.queue.insert(0, it) } else { self.queue.push(it) }
        self.touch();
    }
    pub fn enqueue_mic(&mut self, secs: u32) {
        let qid = self.new_id();
        self.queue.push(QItem { qid, song: 0, req: None, mic: Some(secs) });
        self.touch();
    }
    /// Bookkeeping when a song goes on air.
    pub fn on_play(&mut self, id: Id, listeners: u32, req: Option<Id>, dec: f32) {
        let n = now();
        let (artist, title, album) = match self.song(id) {
            Some(s) => (s.artist.clone(), s.title.clone(), s.album.clone()),
            None => return,
        };
        self.onair = Some(id);
        let h = {
            let s = self.song_mut(id).unwrap();
            s.balance += 1.0 / s.weight.max(0.01);
            s.played = Some(n);
            s.count += 1;
            if s.kind == 'S' {
                s.weight = (s.weight - dec).max(1.0);
            }
            Hist {
                song: id,
                file: s.file.clone(),
                artist: s.artist.clone(),
                title: s.title.clone(),
                album: s.album.clone(),
                dur: s.dur,
                at: n,
                listeners,
                kind: s.kind,
                label: s.label.clone(),
                isrc: s.isrc.clone(),
                composer: s.composer.clone(),
                request: req.is_some(),
            }
        };
        for s in self.songs.iter_mut() {
            if !artist.is_empty() && s.artist == artist {
                s.artist_played = Some(n);
            }
            if s.title == title {
                s.title_played = Some(n);
            }
            if !album.is_empty() && s.album == album {
                s.album_played = Some(n);
            }
        }
        for r in self.requests.iter_mut() {
            if r.song == id && r.code == 200 && (r.status == "new" || r.status == "pending") {
                r.status = "played".into();
            }
        }
        self.history.push(h);
        if self.history.len() > 20000 {
            self.history.drain(..1000);
        }
        self.touch();
    }
    /// Play limits: what to do with a song once it has been played often enough.
    pub fn after_play(&mut self, id: Id) -> Option<String> {
        let s = self.song(id)?;
        if s.limit == 0 || s.count < s.limit {
            return None;
        }
        match s.limit_action.as_str() {
            "remove" => {
                self.remove_everywhere(&[id]);
                None
            }
            "erase" => {
                let f = s.file.clone();
                self.remove_everywhere(&[id]);
                Some(f)
            }
            _ => None,
        }
    }
    pub fn remove_everywhere(&mut self, ids: &[Id]) {
        let k: HashSet<Id> = ids.iter().cloned().collect();
        self.songs.retain(|s| !k.contains(&s.id));
        for c in self.cats.iter_mut() {
            c.songs.retain(|s| !k.contains(s));
        }
        self.queue.retain(|q| q.mic.is_some() || !k.contains(&q.song));
        self.requests.retain(|r| !k.contains(&r.song));
        self.reindex();
        self.touch();
    }
    pub fn reset_balance(&mut self) {
        for s in self.songs.iter_mut() {
            s.weight = s.weight.clamp(1.0, 99.0);
            s.balance = 1.0 / s.weight;
        }
        self.touch();
    }
    pub fn search(&self, q: &str, f: &str) -> Vec<Id> {
        let q = q.to_lowercase();
        let hit = |s: &Song| match f {
            "Artist" => s.artist.to_lowercase().contains(&q),
            "Title" => s.title.to_lowercase().contains(&q),
            "Album" => s.album.to_lowercase().contains(&q),
            "Filename" => s.file.to_lowercase().contains(&q),
            _ => [&s.artist, &s.title, &s.album, &s.file].iter().any(|x| x.to_lowercase().contains(&q)),
        };
        let mut v: Vec<&Song> = self.songs.iter().filter(|s| !s.gone && hit(s)).collect();
        v.sort_by_key(|s| (s.artist.to_lowercase(), s.title.to_lowercase()));
        v.iter().map(|s| s.id).collect()
    }

    /// Checks a listener's request and records it. Codes are in MECHANICS.md.
    pub fn request(&mut self, song: Id, host: &str, name: &str, msg: &str, rr: &ReqRules, r: &Rules) -> u32 {
        let code = self.check_request(song, host, rr, r);
        let n = now();
        let id = self.new_id();
        self.requests.push(Request {
            id,
            song,
            at: n,
            host: host.into(),
            name: name.into(),
            msg: msg.into(),
            code,
            eta: n + Duration::minutes(rr.delay as i64),
            status: if code == 200 { "new".into() } else { "rejected".into() },
        });
        if self.requests.len() > 5000 {
            self.requests.drain(..1000);
        }
        self.touch();
        code
    }
    fn check_request(&self, song: Id, host: &str, rr: &ReqRules, r: &Rules) -> u32 {
        if !rr.on {
            return 706;
        }
        if !rr.allow.is_empty() && !rr.allow.iter().any(|a| a.trim() == host) {
            return 707;
        }
        let s = match self.song(song) {
            Some(s) => s,
            None => return 703,
        };
        if s.gone || !(s.file.contains("://") || std::path::Path::new(&s.file).exists()) {
            return 600;
        }
        let n = now();
        let mine = |since: NaiveDateTime| self.requests.iter().filter(|q| q.code == 200 && q.host == host && q.at >= since).count() as u32;
        if mine(n - Duration::minutes(rr.interval as i64)) >= rr.limit {
            return 704;
        }
        if mine(n - Duration::days(1)) >= rr.daily {
            return 705;
        }
        let waiting: Vec<&Song> = self.requests.iter().filter(|q| q.code == 200 && q.status == "new").filter_map(|q| self.song(q.song)).collect();
        if self.requests.iter().any(|q| q.code == 200 && q.status == "new" && q.host == host && q.song == song) {
            return 708;
        }
        let late = |t: Option<NaiveDateTime>, m: u32| t.map(|t| t >= n - Duration::minutes(m as i64)).unwrap_or(false);
        let queued: Vec<&Song> = self.queue.iter().filter_map(|q| self.song(q.song)).collect();
        if rr.track {
            if late(s.played, r.track) {
                return 609;
            }
            if queued.iter().any(|q| q.id == s.id) {
                return 610;
            }
            if waiting.iter().any(|q| q.id == s.id) {
                return 611;
            }
        }
        if rr.title {
            if late(s.title_played, r.title) {
                return 601;
            }
            if queued.iter().any(|q| q.title == s.title) {
                return 603;
            }
            if waiting.iter().any(|q| q.title == s.title) {
                return 605;
            }
        }
        if rr.artist && !s.artist.is_empty() {
            if late(s.artist_played, r.artist) {
                return 602;
            }
            if queued.iter().any(|q| q.artist == s.artist) {
                return 604;
            }
            if waiting.iter().any(|q| q.artist == s.artist) {
                return 606;
            }
        }
        if rr.album && !s.album.is_empty() {
            if late(s.album_played, r.album) {
                return 607;
            }
            if queued.iter().any(|q| q.album == s.album) {
                return 612;
            }
            if waiting.iter().any(|q| q.album == s.album) {
                return 608;
            }
        }
        200
    }
    /// Moves requests whose waiting time is over into the queue.
    pub fn release_requests(&mut self, rr: &ReqRules, inc: f32) -> Vec<Id> {
        if rr.insert == 0 {
            return vec![];
        }
        let n = now();
        let due: Vec<(Id, Id)> = self.requests.iter().filter(|q| q.code == 200 && q.status == "new" && q.eta <= n).map(|q| (q.id, q.song)).collect();
        for (rid, song) in &due {
            self.take_request(*rid, *song, rr.insert == 2, inc);
        }
        due.into_iter().map(|d| d.1).collect()
    }
    pub fn take_request(&mut self, rid: Id, song: Id, top: bool, inc: f32) {
        if let Some(q) = self.requests.iter_mut().find(|q| q.id == rid) {
            q.status = "pending".into();
        }
        if let Some(s) = self.song_mut(song) {
            s.requested += 1;
            s.last_req = Some(now());
            if s.kind == 'S' {
                s.weight = (s.weight + inc).min(100.0);
            }
        }
        self.enqueue(song, top, Some(rid));
    }
}
pub const CONTENT: [(char, &str); 9] = [
    ('S', "Music"),
    ('X', "Sound FX"),
    ('I', "Station IDs"),
    ('J', "Jingles"),
    ('P', "Promos"),
    ('A', "Advertisements"),
    ('N', "News"),
    ('V', "Interviews"),
    ('C', "Other"),
];
pub fn request_text(code: u32, rr: &ReqRules) -> String {
    match code {
        200 => "Request OK".into(),
        600 => "That song is offline and can't be played.".into(),
        601 => "Title recently played.".into(),
        602 => "Artist recently played.".into(),
        603 => "Title already in queue.".into(),
        604 => "Artist already in queue.".into(),
        605 => "Title already in request list.".into(),
        606 => "Artist already in request list.".into(),
        607 => "Album recently played.".into(),
        608 => "Album already in request list.".into(),
        609 => "Track recently played.".into(),
        610 => "Track already in queue.".into(),
        611 => "Track already in request list.".into(),
        612 => "Album already in queue.".into(),
        700 => "Invalid request.".into(),
        703 => "Song ID not found.".into(),
        704 => format!("Request limit reached: {} songs every {} minutes.", rr.limit, rr.interval),
        705 => format!("Request limit reached: {} songs a day.", rr.daily),
        706 => "Requests are disabled.".into(),
        707 => "This address is not on the allowed list.".into(),
        708 => "You already requested this song and it's waiting to be played.".into(),
        _ => "Unknown request result.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lib(n: usize) -> Library {
        let mut l = Library::default();
        for i in 0..n {
            l.add(Song { file: format!("f{i}"), artist: format!("a{i}"), title: format!("t{i}"), ..Default::default() });
        }
        l
    }
    #[test]
    fn rules_block_recent_and_queued() {
        let mut l = lib(3);
        let r = Rules::default();
        let all: Vec<Id> = l.songs.iter().map(|s| s.id).collect();
        l.on_play(all[0], 0, None, 0.5);
        l.enqueue(all[1], false, None);
        assert_eq!(l.choose(&all, Sel::Weighted, true, &r), Some(all[2]));
        l.enqueue(all[2], false, None);
        assert_eq!(l.choose(&all, Sel::Lemming, true, &r), None);
        assert!(l.choose(&all, Sel::Lemming, false, &r).is_some());
        assert_eq!(l.song(all[0]).unwrap().weight, 49.5);
        assert!((l.song(all[0]).unwrap().balance - 0.02).abs() < 1e-6);
    }
    #[test]
    fn request_limits() {
        let mut l = lib(6);
        let ids: Vec<Id> = l.songs.iter().map(|s| s.id).collect();
        for s in l.songs.iter_mut() {
            s.file = "http://x/y".into();
        }
        let (rr, r) = (ReqRules::default(), Rules::default());
        assert_eq!(l.request(ids[0], "1.1.1.1", "", "", &rr, &r), 200);
        assert_eq!(l.request(ids[0], "1.1.1.1", "", "", &rr, &r), 708);
        assert_eq!(l.request(ids[0], "2.2.2.2", "", "", &rr, &r), 611);
        assert_eq!(l.request(ids[1], "1.1.1.1", "", "", &rr, &r), 200);
        assert_eq!(l.request(ids[2], "1.1.1.1", "", "", &rr, &r), 704);
        assert_eq!(l.request(999, "3.3.3.3", "", "", &rr, &r), 703);
        assert_eq!(l.release_requests(&rr, 5.0).len(), 2);
        assert_eq!(l.song(ids[0]).unwrap().weight, 55.0);
    }
    /// Measures where each repeat rule stops blocking a song, in minutes since it last played,
    /// against mechanics.json (artist 120, title 240, track 240, album 60).
    #[test]
    fn measured_repeat_windows_match_sheet() {
        let sheet: serde_json::Value = serde_json::from_str(include_str!("../mechanics.json")).unwrap();
        let want = |n: &str| sheet["values"].as_array().unwrap().iter().find(|v| v["name"] == format!("same {n} not within")).unwrap()["value"].as_i64().unwrap();
        let r = Rules::default();
        for rule in ["artist", "title", "track", "album"] {
            // Find the shortest time ago (in whole minutes) at which the song is allowed again.
            let mut first_ok = None;
            for ago in 0..=300i64 {
                let mut l = Library::default();
                let id = l.add(Song { file: "f".into(), artist: "A".into(), title: "T".into(), album: "L".into(), ..Default::default() });
                let at = Some(now() - Duration::minutes(ago) - Duration::seconds(1));
                let s = l.song_mut(id).unwrap();
                match rule {
                    "artist" => s.artist_played = at,
                    "title" => s.title_played = at,
                    "track" => s.played = at,
                    _ => s.album_played = at,
                }
                if l.choose(&[id], Sel::Weighted, true, &r).is_some() {
                    first_ok = Some(ago);
                    break;
                }
            }
            assert_eq!(first_ok, Some(want(rule)), "{rule}: allowed again after this many minutes");
        }
        // Weight bookkeeping: -0.5 when played, +5 when requested (see the other tests).
        let w = |n: &str| sheet["values"].as_array().unwrap().iter().find(|v| v["name"] == n).unwrap()["value"].as_f64().unwrap();
        let mut l = lib(1);
        let id = l.songs[0].id;
        let before = l.song(id).unwrap().weight;
        assert_eq!(before as f64, w("default song weight"));
        l.on_play(id, 0, None, w("weight reduction on play") as f32);
        assert_eq!((before - l.song(id).unwrap().weight) as f64, w("weight reduction on play"));
    }
    /// Measures which song each rotation mode picks, against the orders in mechanics.json.
    #[test]
    fn measured_rotation_modes_match_sheet() {
        let sheet: serde_json::Value = serde_json::from_str(include_str!("../mechanics.json")).unwrap();
        let vals = sheet["values"].as_array().unwrap();
        for (i, (_, name, _)) in SELS.iter().enumerate() {
            assert!(vals.iter().any(|v| v["name"] == format!("select mode {i} {name}")), "mode {i} {name} not in sheet order");
        }
        let h = |x: i64| Some(now() - Duration::hours(x));
        let mut l = Library::default();
        // (artist, weight, balance, played hours ago, artist played hours ago)
        let rows = [("A", 90.0, 0.5, 10, 10), ("B", 50.0, 0.01, 3, 3), ("C", 50.0, 0.3, 20, 2), ("D", 50.0, 0.3, 5, 30), ("E", 50.0, 0.4, 1, 1)];
        for (a, w, b, p, ap) in rows {
            l.add(Song { file: a.into(), artist: a.into(), title: a.into(), weight: w, balance: b, played: h(p), artist_played: h(ap), ..Default::default() });
        }
        let ids: Vec<Id> = l.songs.iter().map(|s| s.id).collect();
        let pick = |m: Sel| l.song(l.choose(&ids, m, false, &Rules::default()).unwrap()).unwrap().artist.clone();
        assert_eq!(pick(Sel::Weighted), "B", "lowest balance");
        assert_eq!(pick(Sel::Priority), "A", "highest weight");
        assert_eq!(pick(Sel::Mrp), "E", "newest played");
        assert_eq!(pick(Sel::Lrp), "C", "oldest played");
        assert_eq!(pick(Sel::Mrpa), "E", "newest artist played");
        assert_eq!(pick(Sel::Lrpa), "D", "oldest artist played");
        let seen: HashSet<String> = (0..400).map(|_| pick(Sel::Random)).collect();
        assert_eq!(seen.len(), 5, "random reaches every song");
    }
    /// Sets up each reason a request can be refused and checks the answer code against the
    /// code list in mechanics.json.
    #[test]
    fn measured_request_codes_match_sheet() {
        let sheet: serde_json::Value = serde_json::from_str(include_str!("../mechanics.json")).unwrap();
        let text = |c: u32| sheet["values"].as_array().unwrap().iter().find(|v| v["name"] == format!("code {c}")).unwrap_or_else(|| panic!("code {c} not in sheet"))["value"].as_str().unwrap().to_string();
        let r = Rules::default();
        let recent = Some(now() - Duration::minutes(5));
        // (what the sheet calls it, how to set it up)
        type Setup = fn(&mut Library, Id, Id, &mut ReqRules, Option<NaiveDateTime>);
        let cases: [(&str, Setup); 18] = [
            ("request OK", |_, _, _, _, _| {}),
            ("track recently played", |l, t, _, _, p| l.song_mut(t).unwrap().played = p),
            ("track in queue", |l, t, _, _, _| l.enqueue(t, false, None)),
            ("track in request list", |l, t, _, rr, _| { l.request(t, "9.9.9.9", "", "", rr, &Rules::default()); }),
            ("title recently played", |l, t, _, _, p| l.song_mut(t).unwrap().title_played = p),
            ("title in queue", |l, _, o, _, _| { l.song_mut(o).unwrap().title = "Ttl".into(); l.enqueue(o, false, None) }),
            ("title in request list", |l, _, o, rr, _| { l.song_mut(o).unwrap().title = "Ttl".into(); l.request(o, "9.9.9.9", "", "", rr, &Rules::default()); }),
            ("artist recently played", |l, t, _, _, p| l.song_mut(t).unwrap().artist_played = p),
            ("artist in queue", |l, _, o, _, _| { l.song_mut(o).unwrap().artist = "Art".into(); l.enqueue(o, false, None) }),
            ("artist in request list", |l, _, o, rr, _| { l.song_mut(o).unwrap().artist = "Art".into(); l.request(o, "9.9.9.9", "", "", rr, &Rules::default()); }),
            ("album recently played", |l, t, _, _, p| l.song_mut(t).unwrap().album_played = p),
            ("album in queue", |l, _, o, _, _| { l.song_mut(o).unwrap().album = "Alb".into(); l.enqueue(o, false, None) }),
            ("album in request list", |l, _, o, rr, _| { l.song_mut(o).unwrap().album = "Alb".into(); l.request(o, "9.9.9.9", "", "", rr, &Rules::default()); }),
            ("song offline", |l, t, _, _, _| l.song_mut(t).unwrap().file = "Z:\\no\\such\\file.mp3".into()),
            ("requests disabled", |_, _, _, rr, _| rr.on = false),
            ("address not allowed", |_, _, _, rr, _| rr.allow = vec!["8.8.8.8".into()]),
            ("already requested", |l, t, _, rr, _| { l.request(t, "1.1.1.1", "", "", rr, &Rules::default()); }),
            ("interval limit reached", |l, _, o, rr, _| { rr.limit = 1; l.request(o, "1.1.1.1", "", "", rr, &Rules::default()); }),
        ];
        for (want, setup) in cases {
            let mut l = Library::default();
            let t = l.add(Song { file: "http://x/1".into(), artist: "Art".into(), title: "Ttl".into(), album: "Alb".into(), ..Default::default() });
            let o = l.add(Song { file: "http://x/2".into(), artist: "Other".into(), title: "Else".into(), album: "Elsewhere".into(), ..Default::default() });
            let mut rr = ReqRules::default();
            setup(&mut l, t, o, &mut rr, recent);
            let code = l.request(t, "1.1.1.1", "", "", &rr, &r);
            assert_eq!(text(code), want, "answer code {code}");
        }
        assert_eq!(text(Library::default().request(42, "1.1.1.1", "", "", &ReqRules::default(), &r)), "song ID invalid");
    }
    #[test]
    fn bands() {
        assert_eq!(band(50.0), "Medium rotation");
        assert_eq!(band(80.0), "Power hit");
        assert_eq!(band(9.9), "No rotation");
    }
}
