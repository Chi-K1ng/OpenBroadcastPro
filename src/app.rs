//! The main window: menus, toolbar, the three desktops and their movable windows.
use crate::config::*;
use crate::core::*;
use crate::dialogs::Dialogs;
use crate::engine::*;
use crate::library::Id;
use crate::library::*;
use crate::theme::*;
use crate::track::Track;
use crate::widgets::ListState;
use egui::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering::*;
use std::sync::Arc;

#[derive(Clone)]
pub struct DeckView {
    pub state: St,
    pub loaded: bool,
    pub title: String,
    pub artist: String,
    pub song: Option<Id>,
    pub cur: f64,
    pub dur: f64,
    pub rem: f64,
    pub pos: f64,
    pub vol: f32,
    pub pitch: f32,
    pub tempo: f32,
    pub air: bool,
    pub cue: bool,
    pub looped: bool,
    pub vu: [f32; 2],
    pub kbps: u32,
    pub rate: u32,
    pub ch: u32,
    pub intro: f64,
    pub outro: Option<f64>,
    pub bpm: f32,
    pub eq: bool,
    pub agc: bool,
    pub fade: f32,
    pub track: Option<Arc<Track>>,
    pub live: bool,
    pub picture: String,
    pub rspeed: f64,
}
pub struct Snap {
    pub decks: Vec<DeckView>,
    pub vu: [f32; 2],
    pub main_on: bool,
    pub cue_on: bool,
    pub main_vol: f32,
    pub cue_vol: f32,
    pub mute: bool,
    pub viz: Vec<f32>,
    pub fx_vol: f32,
    pub fx_air: bool,
    pub fx_cue: bool,
    pub fx_eq: bool,
    pub fx_on: Vec<(u64, f32)>,
    pub mic_on: bool,
    pub talk: bool,
    pub lock: bool,
    pub auto_fade: bool,
    pub music_vol: f32,
    pub mic_vol: f32,
    pub mic_speed: f32,
    pub mic_air: bool,
    pub mic_cue: bool,
    pub mic_vu: [f32; 2],
    pub recording: bool,
    pub rec_len: usize,
    pub rec_vu: [f32; 2],
    pub rec_play: Option<usize>,
}
impl Snap {
    fn take(e: &Engine) -> Snap {
        let s = e.st.lock();
        Snap {
            decks: s
                .decks
                .iter()
                .map(|d| {
                    let t = d.track().cloned();
                    DeckView {
                        state: d.state,
                        loaded: d.loaded(),
                        title: d.title.clone(),
                        artist: d.artist.clone(),
                        song: d.song,
                        cur: d.cur_s(),
                        dur: d.dur_s(),
                        rem: d.rem_s(),
                        pos: d.pos,
                        vol: d.vol,
                        pitch: d.pitch,
                        tempo: d.tempo,
                        air: d.air,
                        cue: d.cue,
                        looped: d.looped,
                        vu: d.vu,
                        kbps: d.kbps,
                        rate: t.as_ref().map(|t| t.rate.load(Relaxed)).unwrap_or(0),
                        ch: t.as_ref().map(|t| t.channels.load(Relaxed)).unwrap_or(0),
                        intro: d.intro as f64 / crate::track::SR as f64,
                        outro: d.outro.map(|o| o as f64 / crate::track::SR as f64),
                        bpm: d.bpm,
                        eq: d.eq_set.on,
                        agc: d.agc_set.on,
                        fade: d.fade_gain,
                        live: d.live(),
                        picture: d.picture.clone(),
                        rspeed: d.rate(),
                        track: t,
                    }
                })
                .collect(),
            vu: s.vu,
            main_on: s.main_on,
            cue_on: s.cue_on,
            main_vol: s.main_vol,
            cue_vol: s.cue_vol,
            mute: s.mute,
            viz: s.viz.iter().cloned().collect(),
            fx_vol: s.fx_vol,
            fx_air: s.fx_air,
            fx_cue: s.fx_cue,
            fx_eq: s.fx_eq.on,
            fx_on: s.fx.iter().map(|f| (f.slot, f.pos as f32 / f.t.total().max(1) as f32)).collect(),
            mic_on: s.mic_on,
            talk: s.talk,
            lock: s.lock_talk,
            auto_fade: s.auto_fade,
            music_vol: s.music_vol,
            mic_vol: s.mic_vol,
            mic_speed: s.mic_speed,
            mic_air: s.mic_air,
            mic_cue: s.mic_cue,
            mic_vu: s.mic_vu,
            recording: s.recording,
            rec_len: s.rec.len() / 2,
            rec_vu: s.rec_vu,
            rec_play: s.rec_play.as_ref().map(|r| r.1),
        }
    }
}

pub struct VoiceTrack {
    pub samples: Arc<Vec<i16>>,
    pub file: Option<PathBuf>,
    pub pos: f32,
    pub desc: String,
    pub limit: u32,
    pub action: usize,
    pub kind: usize,
    pub was_rec: bool,
}
pub struct Shot {
    pub file: PathBuf,
    pub frames: u32,
    pub asked: bool,
}
pub struct Studio {
    pub c: C,
    pub s: Snap,
    pub lists: HashMap<&'static str, ListState>,
    pub active: &'static str,
    pub view: View,
    pub view_rev: (u64, Option<View>),
    pub view_ids: Vec<Id>,
    pub shuffled: bool,
    pub open: HashSet<String>,
    pub tree_min: bool,
    pub renaming: Option<(Id, String)>,
    pub dlg: Dialogs,
    pub fx_cat: Dest,
    pub fx_page: usize,
    pub slider_mode: [u8; DECKS],
    pub mic_mode: u8,
    pub xfade: f32,
    pub mfade: f32,
    pub beat_x: f32,
    pub beat_f: f32,
    pub vt: VoiceTrack,
    pub ftp_tab: usize,
    pub spectrum: Vec<f32>,
    pub spin: f32,
    pub toasts: Vec<(String, f64, Color32)>,
    pub shot: Option<Shot>,
    pub tex: HashMap<String, Option<TextureHandle>>,
    pub waves: HashMap<usize, (usize, usize, Arc<Vec<f32>>)>,
    pub drag_win: Option<(P, u8, Vec2)>,
    pub tray: Option<crate::tray::Tray>,
    pub hidden: bool,
    pub last_theme: usize,
    pub out_list: Vec<String>,
    pub time: f64,
}

impl Studio {
    pub fn new(cc: &eframe::CreationContext, c: C, shot: Option<PathBuf>, desktop: Option<usize>, open: Option<String>) -> Self {
        let th = c.cfg.lock().theme;
        set_theme(th);
        install(&cc.egui_ctx);
        crate::tray::dark_frame(cc);
        if let Some(d) = desktop {
            c.cfg.lock().desktop = d.min(2);
        }
        let tray = if shot.is_none() { crate::tray::Tray::new(cc) } else { None };
        let view = {
            let l = c.lib.lock();
            l.cats.iter().find(|c| c.name == "Tracks").map(|c| View::Cat(c.id)).unwrap_or(View::AllType('S'))
        };
        if shot.is_some() {
            c.play(0, false);
        }
        let first_empty = c.lib.lock().songs.is_empty();
        let mut st = Studio {
            s: Snap::take(&c.eng),
            c,
            lists: HashMap::new(),
            active: "",
            view,
            view_rev: (u64::MAX, None),
            view_ids: vec![],
            shuffled: false,
            open: ["Playlist", "Content"].iter().map(|s| s.to_string()).collect(),
            tree_min: false,
            renaming: None,
            dlg: Dialogs::default(),
            fx_cat: Dest::Type('X'),
            fx_page: 0,
            slider_mode: [0; DECKS],
            mic_mode: 0,
            xfade: 0.0,
            mfade: 0.0,
            beat_x: 0.0,
            beat_f: 0.0,
            vt: VoiceTrack { samples: Arc::new(vec![]), file: None, pos: 0.0, desc: String::new(), limit: 0, action: 0, kind: 0, was_rec: false },
            ftp_tab: 0,
            spectrum: vec![0.0; 40],
            spin: 0.0,
            toasts: vec![],
            shot: shot.map(|file| Shot { file, frames: 0, asked: false }),
            tex: HashMap::new(),
            waves: HashMap::new(),
            drag_win: None,
            tray,
            hidden: false,
            last_theme: th,
            out_list: vec![],
            time: 0.0,
        };
        if let Some(o) = open {
            st.open_named(&o);
        }
        if first_empty {
            st.toast("Add some music to get started: use the + button in the Playlist window", acc());
        }
        st
    }
    /// Opens a dialog by name (used to check how each one looks).
    fn open_named(&mut self, n: &str) {
        let (k, v) = n.split_once(':').unwrap_or((n, "0"));
        let v: usize = v.parse().unwrap_or(0);
        let song = self.c.lib.lock().songs.first().map(|s| s.id);
        match k {
            "config" => self.dlg.open_config(&self.c, v),
            "song" => {
                if let Some(id) = song {
                    self.dlg.open_song(&self.c, id);
                    if let Some(s) = &mut self.dlg.song {
                        s.tab = v;
                    }
                }
            }
            "search" => self.dlg.search = Some(crate::dialogs::Search { text: "neon".into(), ..Default::default() }),
            "encoder" => self.dlg.encoder = Some((true, EncCfg::default())),
            "relay" => self.dlg.relay = Some((None, RelayCfg { kind: RelayKind::Icecast, host: "localhost".into(), port: 8000, sid: 1, mount: "/live".into(), alias: String::new(), graph: true })),
            "event" => self.dlg.new_event(),
            "script" => {
                let s = self.c.scripts.lock().first().cloned();
                if let Some(s) = s {
                    self.dlg.open_script(s);
                }
            }
            "eq" => {
                self.dlg.open_eq(0);
                self.dlg.eq_tab = v;
            }
            "reports" => self.dlg.reports = Some((v, 1)),
            "help" => self.dlg.help = Some(v),
            "about" => self.dlg.about = true,
            "url" => self.dlg.url = Some((String::new(), Dest::QueueBottom)),
            "mic" => self.dlg.mic = Some((0, 5, 0)),
            "tree" => self.dlg.float_tree = true,
            "target" => self.dlg.target = true,
            "apply" => self.dlg.apply = Some(crate::dialogs::Apply::new(song.into_iter().collect())),
            "confirm" => self.dlg.confirm("Reset the weight balance of all songs?", crate::dialogs::Do::ResetBalance),
            "layout" => self.load_layout(v),
            _ => {}
        }
    }
    pub fn toast(&mut self, t: &str, c: Color32) {
        self.toasts.push((t.into(), self.time + 5.0, c));
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }
    pub fn list_state(&mut self, k: &'static str) -> ListState {
        self.lists.get(k).cloned().unwrap_or_default()
    }
    pub fn refresh_view(&mut self) {
        let l = self.c.lib.lock();
        if self.view_rev.0 == l.rev && self.view_rev.1.as_ref() == Some(&self.view) {
            return;
        }
        let ids = l.view(&self.view);
        let same_set = self.shuffled && self.view_rev.1.as_ref() == Some(&self.view) && ids.len() == self.view_ids.len();
        if !same_set {
            self.view_ids = ids;
            self.shuffled = false;
        } else {
            // keep the person's own order while counts and dates change
            let k: HashSet<Id> = ids.iter().cloned().collect();
            self.view_ids.retain(|i| k.contains(i));
        }
        self.view_rev = (l.rev, Some(self.view.clone()));
    }
    /// Cover art from a picture file, once.
    pub fn cover(&mut self, ctx: &Context, file: &str) -> Option<TextureHandle> {
        if file.is_empty() {
            return None;
        }
        if let Some(t) = self.tex.get(file) {
            return t.clone();
        }
        let p = PathBuf::from(file);
        let p = if p.is_absolute() { p } else { self.c.dir.join("pictures").join(p) };
        let t = image::open(&p).ok().map(|i| {
            let i = i.thumbnail(256, 256).to_rgba8();
            ctx.load_texture(file, ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), Default::default())
        });
        self.tex.insert(file.into(), t.clone());
        t
    }
    pub fn wave(&mut self, i: usize, n: usize) -> Arc<Vec<f32>> {
        let t = match &self.s.decks[i].track {
            Some(t) => t.clone(),
            None => return Arc::new(vec![]),
        };
        let key = Arc::as_ptr(&t) as usize;
        let len = t.len();
        if let Some((k, l, w)) = self.waves.get(&i) {
            if *k == key && *l == len && w.len() == n {
                return w.clone();
            }
        }
        let w = Arc::new(t.wave(n));
        self.waves.insert(i, (key, len, w.clone()));
        w
    }

    // ---- Menus and toolbar ------------------------------------------------------------
    fn set_dj(&mut self, m: DjMode) {
        self.c.cfg.lock().dj = m;
        self.c.auto.lock().fail_said = None;
        self.c.mark();
        self.c.say("Virtual DJ", "info", m.label());
        self.toast(&format!("DJ mode: {}", m.label()), acc());
    }
    fn menu(&mut self, ui: &mut Ui) {
        let (dj, rec, fit) = {
            let c = self.c.cfg.lock();
            (c.dj, c.recovery, c.fit)
        };
        let item = |ui: &mut Ui, t: &str, k: &str| -> bool {
            let r = ui.add(Button::new(t).shortcut_text(k)).clicked();
            if r {
                ui.close_menu();
            }
            r
        };
        menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if item(ui, "Config", "") {
                    self.dlg.open_config(&self.c, 0);
                }
                if item(ui, "Save Configuration", "") {
                    self.c.save();
                    self.toast("Configuration saved", green());
                }
                ui.separator();
                if item(ui, "Hide/Show", "Ctrl+H") {
                    self.hide(ui.ctx());
                }
                if item(ui, "Exit", "") {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
            ui.menu_button("Player", |ui| {
                let l = self.c.lead();
                if item(ui, "Play", "F1") {
                    self.c.play(l, false);
                }
                if item(ui, "Pause", "F2") {
                    self.c.eng.st.lock().decks[l].pause();
                }
                if item(ui, "Stop", "F3") {
                    self.c.eng.st.lock().decks[l].stop();
                }
                if item(ui, "Next", "F4") {
                    self.c.next(l, false);
                }
                ui.menu_button("Fading", |ui| {
                    if item(ui, "Fade to Play", "Shift+F1") {
                        self.c.play(l, true);
                    }
                    if item(ui, "Fade to Pause", "Shift+F2") {
                        self.c.fade_out(l, After::Pause);
                    }
                    if item(ui, "Fade to Next", "Shift+F4") {
                        self.c.next(l, true);
                    }
                });
                ui.separator();
                ui.menu_button("DJ Mode", |ui| {
                    for (m, k) in [(DjMode::Auto, "Ctrl+1"), (DjMode::Queue, "Ctrl+2"), (DjMode::Manual, "Ctrl+3")] {
                        if ui.add(Button::new(format!("{} {}", if dj == m { "●" } else { "○" }, m.label())).shortcut_text(k)).clicked() {
                            self.set_dj(m);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    let mut r = rec;
                    if ui.checkbox(&mut r, "Auto recovery").changed() {
                        self.c.cfg.lock().recovery = r;
                        self.c.mark();
                    }
                });
                if item(ui, if self.s.mute { "Unmute Studio" } else { "Mute Studio" }, "F12") {
                    self.c.eng.st.lock().mute = !self.s.mute;
                }
            });
            ui.menu_button("Window", |ui| {
                if item(ui, "Close All", "") {
                    let mut c = self.c.cfg.lock();
                    let d = c.desktop;
                    c.desks[d].clear();
                }
                if item(ui, "Restore", "") {
                    let mut c = self.c.cfg.lock();
                    let (d, z) = (c.desktop, c.size);
                    let (bw, bh, l) = layout(z);
                    c.desks[d] = l[d].clone();
                    c.base = (bw, bh);
                }
                ui.menu_button("Desktop", |ui| {
                    for (i, k) in ["F5", "F6", "F7"].iter().enumerate() {
                        if item(ui, &format!("Desktop {}", ["A", "B", "C"][i]), k) {
                            self.c.cfg.lock().desktop = i;
                        }
                    }
                });
                ui.separator();
                let d = self.c.cfg.lock().desktop;
                let on: Vec<P> = self.c.cfg.lock().desks[d].iter().map(|w| w.p).collect();
                for (p, n) in PANELS {
                    let mut v = on.contains(&p);
                    if ui.checkbox(&mut v, n).changed() {
                        self.toggle(p, v);
                    }
                }
            });
            ui.menu_button("Layout", |ui| {
                if item(ui, "New", "") {
                    let mut c = self.c.cfg.lock();
                    c.desks = [vec![], vec![], vec![]];
                }
                let names: Vec<String> = self.c.cfg.lock().saved_layouts.keys().cloned().collect();
                ui.menu_button("Load", |ui| {
                    if item(ui, "Load default", "") {
                        let z = self.c.cfg.lock().size;
                        self.load_layout(z);
                    }
                    for n in &names {
                        if item(ui, n, "") {
                            let mut c = self.c.cfg.lock();
                            if let Some(l) = c.saved_layouts.get(n).cloned() {
                                c.desks = l.0;
                                c.base = l.1;
                            }
                        }
                    }
                });
                ui.menu_button("Save", |ui| {
                    if item(ui, "Save as...", "") {
                        self.dlg.ask("Save layout as", "My layout", crate::dialogs::Ask::SaveLayout);
                    }
                    for n in &names {
                        if item(ui, &format!("Replace \"{n}\""), "") {
                            let mut c = self.c.cfg.lock();
                            let l = (c.desks.clone(), c.base);
                            c.saved_layouts.insert(n.clone(), l);
                        }
                    }
                });
                ui.separator();
                ui.menu_button("Default", |ui| {
                    for (i, n) in SIZES.iter().enumerate() {
                        if item(ui, n, "") {
                            self.load_layout(i);
                        }
                    }
                });
                let mut v = fit;
                if ui.checkbox(&mut v, "Fit to window").changed() {
                    self.c.cfg.lock().fit = v;
                    self.c.mark();
                }
                ui.menu_button("Theme", |ui| {
                    let cur = self.c.cfg.lock().theme;
                    for (i, t) in THEMES.iter().enumerate() {
                        if item(ui, &format!("{} {}", if i == cur { "●" } else { "○" }, t.name), "") {
                            self.c.cfg.lock().theme = i;
                            self.c.mark();
                        }
                    }
                });
            });
            ui.menu_button("Tools", |ui| {
                if item(ui, "Reports", "") {
                    self.dlg.open_reports();
                }
                ui.menu_button("HTML Output", |ui| {
                    if item(ui, "Generate", "") {
                        let c = self.c.clone();
                        std::thread::spawn(move || crate::net::generate(&c));
                        self.toast("Web pages generated", green());
                    }
                    if item(ui, "Upload all pictures", "") {
                        let mut n = 0;
                        for p in std::fs::read_dir(self.c.dir.join("pictures")).map(|d| d.filter_map(|e| e.ok()).collect::<Vec<_>>()).unwrap_or_default() {
                            self.c.ftp_queue.lock().push((p.path(), p.file_name().to_string_lossy().into()));
                            n += 1;
                        }
                        self.toast(&format!("{n} pictures added to the FTP queue"), acc());
                    }
                });
                ui.menu_button("Maintenance", |ui| {
                    if item(ui, "Reset Weight Balance", "") {
                        self.dlg.confirm("Reset the weight balance of all songs?", crate::dialogs::Do::ResetBalance);
                    }
                    if item(ui, "Verify Songs", "") {
                        self.dlg.confirm("Remove every song whose file no longer exists from the library?", crate::dialogs::Do::Verify);
                    }
                    if item(ui, "Clear History", "") {
                        self.dlg.confirm("Clear the list of played songs?", crate::dialogs::Do::ClearHistory);
                    }
                });
                ui.menu_button("Mass Tagger", |ui| {
                    if item(ui, "Load ALL Tags", "") {
                        self.dlg.confirm("Read the tags of every file again? Artist, title and album in the library are replaced.", crate::dialogs::Do::LoadTags);
                    }
                    if item(ui, "Save ALL Tags", "") {
                        self.dlg.confirm("Write artist, title and album into every file?", crate::dialogs::Do::SaveTags);
                    }
                });
                ui.menu_button("Backup", |ui| {
                    if item(ui, "Backup", "Ctrl+B") {
                        self.backup();
                    }
                    if item(ui, "Restore", "") {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Studio backup", &["jsb"]).pick_file() {
                            match self.c.restore(&p) {
                                Ok(()) => self.toast("Backup restored", green()),
                                Err(e) => self.toast(&format!("Could not restore: {e}"), red()),
                            }
                        }
                    }
                });
                ui.menu_button("Jump To", |ui| {
                    if item(ui, "Program Path", "") {
                        if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
                            open_path(&d);
                        }
                    }
                    if item(ui, "Data Path", "") {
                        open_path(&self.c.dir);
                    }
                });
            });
            ui.menu_button("Help", |ui| {
                if item(ui, "Help", "") {
                    self.dlg.help = Some(0);
                }
                if item(ui, "HTML Output Reference", "") {
                    self.dlg.help = Some(1);
                }
                if item(ui, "PAL Quick Start Guide", "") {
                    self.dlg.help = Some(2);
                }
                if item(ui, "Request page", "") {
                    let p = self.c.cfg.lock().req.port;
                    ui.ctx().open_url(OpenUrl::new_tab(format!("http://127.0.0.1:{p}/")));
                }
                ui.separator();
                if item(ui, "About", "") {
                    self.dlg.about = true;
                }
            });
        });
    }
    pub fn toggle(&mut self, p: P, on: bool) {
        let mut c = self.c.cfg.lock();
        let d = c.desktop;
        if !on {
            c.desks[d].retain(|w| w.p != p);
        } else if !c.desks[d].iter().any(|w| w.p == p) {
            let (bw, bh) = c.base;
            let all = layout(2).2;
            let (w, h) = all.iter().flatten().find(|w| w.p == p).map(|w| (w.w, w.h)).unwrap_or((342.0, 211.0));
            let z = c.desks[d].iter().map(|w| w.z).max().unwrap_or(0) + 1;
            c.desks[d].push(Win { p, x: (bw - w) / 2.0, y: 30.0 + (bh - 30.0 - h) / 2.0, w, h, z });
        }
        drop(c);
        self.c.mark();
    }
    fn load_layout(&mut self, i: usize) {
        let mut c = self.c.cfg.lock();
        let (bw, bh, l) = layout(i);
        c.size = i;
        c.desks = l;
        c.base = (bw, bh);
        drop(c);
        self.c.mark();
    }
    fn backup(&mut self) {
        let n = format!("Studio backup {}.jsb", chrono::Local::now().format("%Y-%m-%d"));
        if let Some(p) = rfd::FileDialog::new().set_file_name(n).add_filter("Studio backup", &["jsb"]).save_file() {
            match self.c.backup(&p) {
                Ok(()) => self.toast("Backup saved", green()),
                Err(e) => self.toast(&format!("Could not save: {e}"), red()),
            }
        }
    }
    fn hide(&mut self, ctx: &Context) {
        match &self.tray {
            Some(t) => {
                t.hide();
                self.hidden = true;
            }
            None => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
        }
    }
    fn toolbar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, deep());
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, a(acc(), 0.5)));
        for k in 1..4 {
            p.line_segment([pos2(r.min.x, r.max.y + k as f32), pos2(r.max.x, r.max.y + k as f32)], Stroke::new(1.0_f32, a(acc(), 0.10 / k as f32)));
        }
        let h = r.height() - 8.0;
        let y = r.min.y + 4.0;
        let mut x = r.min.x + 5.0;
        let mut at = |w: f32| {
            let q = Rect::from_min_size(pos2(x, y), vec2(w, h));
            x += w + 3.0;
            q
        };
        let l = self.c.lead();
        let st = self.s.decks[l].state;
        if ibtn(ui, at(26.0), Ic::Play, st == St::Playing, green(), "Start the player").clicked() {
            self.c.play(l, false);
        }
        if ibtn(ui, at(26.0), Ic::Pause, st == St::Paused, amber(), "Pause").clicked() {
            self.c.eng.st.lock().decks[l].pause();
        }
        if ibtn(ui, at(26.0), Ic::Stop, false, red(), "Stop").clicked() {
            self.c.eng.st.lock().decks[l].stop();
        }
        if ibtn(ui, at(26.0), Ic::Next, false, acc(), "Skip to next song").clicked() {
            self.c.next(l, false);
        }
        let sep = at(8.0);
        p.line_segment([sep.center_top(), sep.center_bottom()], Stroke::new(1.0_f32, line_c()));
        let q = at(50.0);
        p.text(q.center(), Align2::CENTER_CENTER, "Volume", f(13.0), dim());
        let q = at(62.0);
        if led_btn(ui, q, "Air", 13.0, self.s.main_on && !self.s.mute, green()).clicked() {
            let mut s = self.c.eng.st.lock();
            if s.mute {
                s.mute = false;
            } else {
                s.main_on = !s.main_on;
            }
        }
        let q = at(84.0);
        let mut v = self.s.main_vol;
        if hslider(ui, q, "tb_air", &mut v, 0.0, 255.0, 200.0, green()).on_hover_text(format!("Air volume {}", crate::dsp::fader_db(v))).changed() || v != self.s.main_vol {
            self.c.eng.st.lock().main_vol = v;
            self.c.mark();
        }
        let q = at(62.0);
        if led_btn(ui, q, "Cue", 13.0, self.s.cue_on, amber()).clicked() {
            self.c.eng.st.lock().cue_on = !self.s.cue_on;
        }
        let q = at(84.0);
        let mut v = self.s.cue_vol;
        hslider(ui, q, "tb_cue", &mut v, 0.0, 255.0, 200.0, amber()).on_hover_text(format!("Cue volume {}", crate::dsp::fader_db(v)));
        if v != self.s.cue_vol {
            self.c.eng.st.lock().cue_vol = v;
            self.c.mark();
        }
        let sep = at(8.0);
        p.line_segment([sep.center_top(), sep.center_bottom()], Stroke::new(1.0_f32, line_c()));
        let dj = self.c.cfg.lock().dj;
        let rs = btn(ui, at(118.0), &format!("{} ▾", dj.label()), 13.0, dj == DjMode::Auto, acc2());
        let pid = ui.id().with("djpop");
        if rs.clicked() {
            ui.memory_mut(|m| m.toggle_popup(pid));
        }
        popup_below_widget(ui, pid, &rs, PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(170.0);
            for m in [DjMode::Auto, DjMode::Queue, DjMode::Manual] {
                if ui.selectable_label(dj == m, m.label()).clicked() {
                    self.set_dj(m);
                    ui.memory_mut(|m| m.close_popup());
                }
            }
            ui.separator();
            let mut rec = self.c.cfg.lock().recovery;
            if ui.checkbox(&mut rec, "Auto recovery").changed() {
                self.c.cfg.lock().recovery = rec;
                self.c.mark();
            }
        });
        let sep = at(8.0);
        p.line_segment([sep.center_top(), sep.center_bottom()], Stroke::new(1.0_f32, line_c()));
        let q = at(56.0);
        p.text(q.center(), Align2::CENTER_CENTER, "Desktop", f(13.0), dim());
        let cur = self.c.cfg.lock().desktop;
        for (i, n) in ["A", "B", "C"].iter().enumerate() {
            if btn(ui, at(34.0), n, 13.5, cur == i, acc()).on_hover_text(format!("Switch to Desktop {n} (F{})", 5 + i)).clicked() {
                self.c.cfg.lock().desktop = i;
                self.c.mark();
            }
        }
        let sep = at(8.0);
        p.line_segment([sep.center_top(), sep.center_bottom()], Stroke::new(1.0_f32, line_c()));
        if btn(ui, at(60.0), "Config", 13.0, self.dlg.config.is_some(), acc()).clicked() {
            self.dlg.open_config(&self.c, 0);
        }
        if btn(ui, at(52.0), "Hide", 13.0, false, acc()).clicked() {
            self.hide(ui.ctx());
        }
        if btn(ui, at(52.0), "Help", 13.0, false, acc()).clicked() {
            self.dlg.help = Some(0);
        }
        // Where the sound goes, switchable in one click.
        let info = self.c.eng.out_info.lock().clone();
        let bad = !self.c.eng.silent && (info.starts_with("no sound") || info == "starting");
        let sr = ibtn(ui, at(34.0), Ic::Vol, bad, if bad { red() } else { acc() }, &format!("Sound output: {info}
Click to choose where the sound plays"));
        let pid = ui.id().with("out-pick");
        if sr.clicked() {
            self.out_list = crate::engine::output_devices();
            ui.memory_mut(|m| m.toggle_popup(pid));
        }
        popup_below_widget(ui, pid, &sr, PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(300.0);
            ui.label(RichText::new("Play the studio through").color(dim()).size(12.0));
            let cur = self.c.cfg.lock().out_dev.clone();
            let mut pick = None;
            if ui.selectable_label(cur.is_empty(), "Windows default").clicked() {
                pick = Some(String::new());
            }
            for n in &self.out_list {
                if ui.selectable_label(&cur == n, n).clicked() {
                    pick = Some(n.clone());
                }
            }
            if let Some(n) = pick {
                self.c.set_output(&n);
            }
        });
        let used = x;
        // Right side: clock, listeners, spectrum.
        let ck = Rect::from_min_max(pos2(r.max.x - 92.0, y), pos2(r.max.x - 6.0, y + h));
        lcd(&p, ck);
        p.text(ck.center(), Align2::CENTER_CENTER, clock(), f(18.0), acc());
        let (v, k) = self.c.viewers();
        let t = format!("Viewers: {v}  Peak: {k}");
        let g = p.text(pos2(ck.min.x - 10.0, ck.center().y), Align2::RIGHT_CENTER, t, f(13.0), dim());
        let sp = Rect::from_min_max(pos2((g.min.x - 190.0).max(used + 10.0), y), pos2(g.min.x - 12.0, y + h));
        if sp.width() > 50.0 {
            well(&p, sp);
            let n = (sp.width() / 5.0) as usize;
            for i in 0..n {
                let k = i as f32 / n as f32 * (self.spectrum.len() - 1) as f32;
                let v = self.spectrum[k as usize];
                let x = sp.min.x + 2.0 + i as f32 * 5.0;
                let hh = (sp.height() - 4.0) * v;
                p.rect_filled(Rect::from_min_max(pos2(x, sp.max.y - 2.0 - hh), pos2(x + 3.5, sp.max.y - 2.0)), 1.0, mix(acc(), acc2(), i as f32 / n as f32));
            }
        }
    }

    // ---- Desktop ----------------------------------------------------------------------
    fn desktop(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, bg());
        let mut gx = r.min.x;
        while gx < r.max.x {
            p.line_segment([pos2(gx, r.min.y), pos2(gx, r.max.y)], Stroke::new(1.0_f32, deep()));
            gx += 32.0;
        }
        let mut gy = r.min.y;
        while gy < r.max.y {
            p.line_segment([pos2(r.min.x, gy), pos2(r.max.x, gy)], Stroke::new(1.0_f32, deep()));
            gy += 32.0;
        }
        let (d, base, fit, mut wins) = {
            let c = self.c.cfg.lock();
            (c.desktop, c.base, c.fit, c.desks[c.desktop].clone())
        };
        let (sx, sy) = if fit { (r.width() / base.0, r.height() / (base.1 - 29.0)) } else { (1.0, 1.0) };
        wins.sort_by_key(|w| w.z);
        let mut close = None;
        let mut front = None;
        let to = |w: &Win| Rect::from_min_size(pos2(r.min.x + w.x * sx, r.min.y + (w.y - 29.0) * sy), vec2(w.w * sx, w.h * sy));
        let mut moved: Option<Win> = None;
        if wins.is_empty() {
            p.text(r.center(), Align2::CENTER_CENTER, "This desktop is empty - open windows from the Window menu", f(16.0), dim());
        }
        for w in &wins {
            let wr = to(w).intersect(Rect::from_min_max(r.min, r.max + vec2(4000.0, 4000.0)));
            let id = ui.id().with(("win", d, w.p as u32));
            let cap_h = 26.0;
            // Swallow clicks so windows underneath stay quiet, and raise on click.
            let bg = ui.interact(wr, id.with("bg"), Sense::click());
            if bg.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
                front = Some(w.p);
            }
            let cap = Rect::from_min_max(wr.min, pos2(wr.max.x, wr.min.y + cap_h));
            let cr = ui.interact(Rect::from_min_max(cap.min, pos2(cap.max.x - 30.0, cap.max.y)), id.with("cap"), Sense::click_and_drag());
            let grip = Rect::from_min_max(wr.max - vec2(12.0, 12.0), wr.max);
            let gr = ui.interact(grip, id.with("grip"), Sense::drag());
            if gr.hovered() || gr.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
            }
            if cr.drag_started() || gr.drag_started() {
                if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
                    let kind = if cr.drag_started() { 0 } else { 1 };
                    self.drag_win = Some((w.p, kind, if kind == 0 { pp - wr.min } else { pp - wr.max }));
                }
            }
            if let Some((dp, kind, off)) = self.drag_win {
                if dp == w.p && (cr.dragged() || gr.dragged()) {
                    if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
                        let mut n = w.clone();
                        let snap = |v: f32, targets: &[f32]| targets.iter().cloned().find(|t| (t - v).abs() < 6.0).unwrap_or(v);
                        let (mut ex, mut ey) = (vec![2.0, base.0 - 1.0], vec![30.0, base.1 - 2.0]);
                        for o in &wins {
                            if o.p != w.p {
                                ex.extend([o.x, o.x + o.w + 1.0]);
                                ey.extend([o.y, o.y + o.h + 1.0]);
                            }
                        }
                        if kind == 0 {
                            let q = pp - off;
                            n.x = (q.x - r.min.x) / sx;
                            n.y = (q.y - r.min.y) / sy + 29.0;
                            let l = snap(n.x, &ex);
                            n.x = if l != n.x { l } else { snap(n.x + n.w + 1.0, &ex) - n.w - 1.0 };
                            let t = snap(n.y, &ey);
                            n.y = if t != n.y { t } else { snap(n.y + n.h + 1.0, &ey) - n.h - 1.0 };
                            n.x = n.x.clamp(-n.w + 60.0, base.0 * 3.0);
                            n.y = n.y.clamp(29.0, base.1 * 3.0);
                        } else {
                            let q = pp - off;
                            n.w = snap((q.x - r.min.x) / sx + 1.0, &ex) - 1.0 - n.x;
                            n.h = snap((q.y - r.min.y) / sy + 30.0, &ey) - 1.0 - n.y;
                            n.w = n.w.max(140.0);
                            n.h = n.h.max(80.0);
                        }
                        moved = Some(n);
                    }
                }
            }
            p.rect_filled(wr, 6.0, panel());
            let hot = cr.hovered() || self.drag_win.map(|x| x.0 == w.p).unwrap_or(false);
            let live = self.panel_live(w.p);
            let edge = if live { acc2() } else { acc() };
            // caption
            p.rect_filled(cap, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, raised());
            let g = Rect::from_min_max(cap.min, pos2(cap.min.x + cap.width() * 0.55, cap.max.y));
            let mut m = Mesh::default();
            let i0 = m.vertices.len() as u32;
            for (q, k) in [(g.left_top() + vec2(5.0, 1.0), 0.20), (g.right_top() + vec2(0.0, 1.0), 0.0), (g.right_bottom(), 0.0), (g.left_bottom(), 0.12)] {
                m.colored_vertex(q, a(edge, k));
            }
            m.add_triangle(i0, i0 + 1, i0 + 2);
            m.add_triangle(i0, i0 + 2, i0 + 3);
            p.add(m);
            p.line_segment([cap.left_bottom(), cap.right_bottom()], Stroke::new(1.0_f32, a(edge, 0.55)));
            p.rect_filled(Rect::from_min_size(cap.min + vec2(8.0, 8.0), vec2(3.0, 10.0)), 1.0, edge);
            let t = self.caption(w.p);
            line(&p, cap.min + vec2(17.0, 4.0), cap.width() - 52.0, &t, f(14.0), text_c());
            if live {
                p.circle_filled(pos2(cap.max.x - 36.0, cap.center().y), 3.5, a(acc2(), 0.6 + 0.4 * (self.time * 4.0).sin() as f32));
            }
            let xb = Rect::from_min_size(pos2(cap.max.x - 26.0, cap.min.y + 4.0), vec2(20.0, 18.0));
            let xr = ui.interact(xb, id.with("x"), Sense::click());
            if xr.hovered() {
                p.rect_filled(xb, 3.0, a(red(), 0.25));
            }
            icon(&p, xb.shrink(3.0), Ic::Close, if xr.hovered() { red() } else { dim() });
            if xr.clicked() {
                close = Some(w.p);
            }
            let body = Rect::from_min_max(pos2(wr.min.x + 2.0, cap.max.y + 1.0), wr.max - vec2(2.0, 2.0));
            let mut cu = ui.new_child(UiBuilder::new().max_rect(body).id_salt(("body", w.p as u32)));
            cu.set_clip_rect(body.intersect(r));
            self.panel(&mut cu, w.p, body);
            p.rect_stroke(wr, 6.0, Stroke::new(1.0_f32, if hot { edge } else { mix(line_c(), edge, 0.28) }), StrokeKind::Inside);
            // corner accents
            let k = 10.0;
            for (c0, dx, dy) in [(wr.left_bottom(), 1.0, -1.0), (wr.right_bottom(), -1.0, -1.0)] {
                p.line_segment([c0 + vec2(dx * 2.0, 0.0), c0 + vec2(dx * k, 0.0)], Stroke::new(1.5_f32, a(edge, 0.8)));
                p.line_segment([c0 + vec2(0.0, dy * 2.0), c0 + vec2(0.0, dy * k)], Stroke::new(1.5_f32, a(edge, 0.8)));
            }
        }
        if ui.input(|i| i.pointer.any_released()) {
            self.drag_win = None;
        }
        let mut c = self.c.cfg.lock();
        if let Some(n) = moved {
            if let Some(w) = c.desks[d].iter_mut().find(|w| w.p == n.p) {
                *w = n;
            }
            self.c.mark();
        }
        if let Some(f) = front {
            let top = c.desks[d].iter().map(|w| w.z).max().unwrap_or(0);
            if let Some(w) = c.desks[d].iter_mut().find(|w| w.p == f) {
                if w.z < top || top == 0 {
                    w.z = top + 1;
                }
            }
        }
        if let Some(x) = close {
            c.desks[d].retain(|w| w.p != x);
            self.c.mark();
        }
    }
    fn panel_live(&self, p: P) -> bool {
        let d = |i: usize| self.s.decks[i].state == St::Playing;
        match p {
            P::DeckA => d(0),
            P::DeckB => d(1),
            P::Aux1 => d(2),
            P::Aux2 => d(3),
            P::Aux3 => d(4),
            P::VoiceFx => self.s.mic_on && (self.s.talk || self.s.lock),
            P::VoiceTrack => self.s.recording,
            P::SoundFx => !self.s.fx_on.is_empty(),
            P::Encoders => self.c.enc.lock().iter().any(|e| e.online.load(Relaxed)),
            _ => false,
        }
    }
    fn caption(&self, p: P) -> String {
        match p {
            P::Playlist => format!("Playlist - {}", self.view_name()),
            P::DeckA | P::DeckB | P::Aux1 | P::Aux2 | P::Aux3 => {
                let i = deck_of(p);
                let st = match self.s.decks[i].state {
                    St::Empty => "",
                    St::Stopped => " - Ready",
                    St::Playing => " - On air",
                    St::Paused => " - Paused",
                };
                let st = if st == " - On air" && !self.s.decks[i].air { " - Playing" } else { st };
                format!("{}{st}", panel_name(p))
            }
            P::Queue => {
                let n = self.c.lib.lock().queue.len();
                format!("Queue ({n})")
            }
            _ => panel_name(p).into(),
        }
    }
    pub fn view_name(&self) -> String {
        match &self.view {
            View::Cat(c) => self.c.lib.lock().cat(*c).map(|c| c.name.clone()).unwrap_or("?".into()),
            View::Type(t) => CONTENT.iter().find(|c| c.0 == *t).map(|c| c.1.to_string()).unwrap_or_default(),
            View::AllType(t) => CONTENT.iter().find(|c| c.0 == *t).map(|c| format!("{} (All)", c.1)).unwrap_or_default(),
            View::Band(b) => BANDS[*b].0.into(),
            View::Overlay(o) => format!("Overlay ({})", if *o { "Yes" } else { "No" }),
            View::Rights(r, y) => format!("{r} ({})", if *y { "Yes" } else { "No" }),
            View::Limit(k) => LIMITS[*k as usize].into(),
            View::Group(f, _) => format!("By {f}"),
            View::GroupItem(_, _, g) => g.clone(),
            View::Bin => "Recycle Bin".into(),
        }
    }

    // ---- Keyboard ---------------------------------------------------------------------
    fn keys(&mut self, ctx: &Context) {
        let typing = ctx.wants_keyboard_input();
        let k = |key: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, key));
        let l = self.c.lead();
        if k(Key::F1, Modifiers::SHIFT) {
            self.c.play(l, true);
        }
        if k(Key::F2, Modifiers::SHIFT) {
            self.c.fade_out(l, After::Pause);
        }
        if k(Key::F4, Modifiers::SHIFT) {
            self.c.next(l, true);
        }
        if k(Key::F1, Modifiers::NONE) {
            self.c.play(l, false);
        }
        if k(Key::F2, Modifiers::NONE) {
            self.c.eng.st.lock().decks[l].pause();
        }
        if k(Key::F3, Modifiers::NONE) {
            self.c.eng.st.lock().decks[l].stop();
        }
        if k(Key::F4, Modifiers::NONE) {
            self.c.next(l, false);
        }
        for (i, key) in [Key::F5, Key::F6, Key::F7].into_iter().enumerate() {
            if k(key, Modifiers::NONE) {
                self.c.cfg.lock().desktop = i;
            }
        }
        if k(Key::F12, Modifiers::NONE) {
            let mut s = self.c.eng.st.lock();
            s.mute = !s.mute;
        }
        for (key, m) in [(Key::Num1, DjMode::Auto), (Key::Num2, DjMode::Queue), (Key::Num3, DjMode::Manual)] {
            if k(key, Modifiers::CTRL) {
                self.set_dj(m);
            }
        }
        if k(Key::H, Modifiers::CTRL) {
            self.hide(ctx);
        }
        if !typing && k(Key::B, Modifiers::CTRL) {
            self.backup();
        }
        if !typing {
            self.list_keys(ctx);
        }
    }
    fn files_dropped(&mut self, ctx: &Context) {
        let files: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if files.is_empty() {
            return;
        }
        let to = match self.active {
            "queue" => Dest::QueueBottom,
            _ => match &self.view {
                View::Cat(c) => Dest::Cat(*c),
                View::Type(t) | View::AllType(t) => Dest::Type(*t),
                _ => Dest::Library,
            },
        };
        let n = files.len();
        self.c.add_paths(files, true, to);
        self.toast(&format!("Adding {n} item(s)"), acc());
    }
}
pub const LIMITS: [&str; 5] = ["Play unlimited", "Play once", "Play once and remove", "Play once and erase", "Play limit (Other)"];
pub fn deck_of(p: P) -> usize {
    match p {
        P::DeckB => 1,
        P::Aux1 => 2,
        P::Aux2 => 3,
        P::Aux3 => 4,
        _ => 0,
    }
}
pub fn open_path(p: &std::path::Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(p).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.time = ctx.input(|i| i.time);
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.s = Snap::take(&self.c.eng);
        if self.shot.is_none() {
            let max = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
            let sz = ctx.screen_rect().size();
            let mut g = self.c.cfg.lock();
            if !max && sz.x > 300.0 && g.win != Some((sz.x, sz.y)) {
                g.win = Some((sz.x, sz.y));
                self.c.mark();
            }
        }
        let th = self.c.cfg.lock().theme;
        if th != self.last_theme {
            self.last_theme = th;
            set_theme(th);
            style(ctx);
        }
        // Spectrum, smoothed.
        let sp = crate::dsp::spectrum(&self.s.viz);
        let n = self.spectrum.len();
        for i in 0..n {
            let lo = (1.5 * (340f32 / 1.5).powf(i as f32 / n as f32)) as usize;
            let hi = ((1.5 * (340f32 / 1.5).powf((i + 1) as f32 / n as f32)) as usize).max(lo + 1);
            let m = sp[lo.min(511)..hi.min(512).max(lo.min(511) + 1)].iter().cloned().fold(0.0, f32::max);
            let v = ((20.0 * m.max(1e-6).log10() + 62.0) / 62.0 + i as f32 * 0.004).clamp(0.02, 1.0);
            self.spectrum[i] = if v > self.spectrum[i] { self.spectrum[i] + (v - self.spectrum[i]) * 0.6 } else { (self.spectrum[i] - dt * 1.2).max(v) };
        }
        self.spin += dt * 1.8;
        if let Some(w) = self.c.auto.lock().warn.take() {
            self.dlg.message = Some(w);
        }
        if let Some(m) = crate::tray::poll() {
            match m {
                crate::tray::Cmd::Show => self.hidden = false,
                crate::tray::Cmd::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
        self.keys(ctx);
        self.files_dropped(ctx);
        TopBottomPanel::top("menu").frame(Frame::new().fill(deep()).inner_margin(Margin::symmetric(6, 2))).show(ctx, |ui| self.menu(ui));
        TopBottomPanel::top("toolbar").exact_height(34.0).frame(Frame::NONE).show_separator_line(false).show(ctx, |ui| {
            let r = ui.max_rect();
            self.toolbar(ui, r);
        });
        CentralPanel::default().frame(Frame::NONE.fill(bg())).show(ctx, |ui| {
            let r = ui.max_rect();
            self.desktop(ui, Rect::from_min_max(r.min + vec2(0.0, 4.0), r.max));
        });
        self.show_dialogs(ctx);
        // What is being dragged follows the pointer.
        if let Some(d) = DragAndDrop::payload::<crate::widgets::Drag>(ctx) {
            if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                let pt = ctx.layer_painter(LayerId::new(Order::Tooltip, Id_::new("drag")));
                let g = pt.layout_no_wrap(d.label.clone(), f(13.0), text_c());
                let r = Rect::from_min_size(p + vec2(14.0, 10.0), g.size() + vec2(16.0, 8.0));
                pt.rect_filled(r, 4.0, mix(panel(), acc2(), 0.3));
                pt.rect_stroke(r, 4.0, Stroke::new(1.0_f32, acc2()), StrokeKind::Inside);
                pt.galley(r.min + vec2(8.0, 4.0), g, text_c());
            }
            if ctx.input(|i| i.pointer.any_released()) {
                DragAndDrop::clear_payload(ctx);
            }
        }
        let now = self.time;
        self.toasts.retain(|t| t.1 > now);
        if !self.toasts.is_empty() {
            let sc = ctx.screen_rect();
            let pt = ctx.layer_painter(LayerId::new(Order::Foreground, Id_::new("toast")));
            let mut y = sc.max.y - 18.0;
            for (t, until, c) in self.toasts.iter().rev() {
                let k = ((until - now) as f32 * 2.0).min(1.0);
                let g = pt.layout(t.clone(), f(14.0), a(text_c(), k), 520.0);
                let sz = g.size() + vec2(28.0, 16.0);
                let r = Rect::from_min_size(pos2(sc.center().x - sz.x / 2.0, y - sz.y), sz);
                pt.rect_filled(r, 6.0, a(deep(), k * 0.96));
                pt.rect_stroke(r, 6.0, Stroke::new(1.0_f32, a(*c, k)), StrokeKind::Inside);
                pt.galley(r.min + vec2(14.0, 8.0), g, a(text_c(), k));
                y -= sz.y + 6.0;
            }
        }
        self.screenshot(ctx);
        let moving = self.s.decks.iter().any(|d| d.state == St::Playing) || self.s.mic_on || self.s.recording || !self.s.fx_on.is_empty();
        if self.shot.is_some() || moving {
            ctx.request_repaint_after(std::time::Duration::from_millis(if self.shot.is_some() { 10 } else { 22 }));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.c.quit.store(true, Relaxed);
        for e in self.c.enc.lock().iter() {
            e.stop();
        }
        for s in self.c.scripts.lock().iter() {
            s.stop();
        }
        self.c.lib.lock().dirty = true;
        self.c.save();
        std::thread::sleep(std::time::Duration::from_millis(250));
        self.c.eng.quit.store(true, Relaxed);
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.016, 0.027, 0.05, 1.0]
    }
}
use egui::Id as Id_;
impl Studio {
    fn screenshot(&mut self, ctx: &Context) {
        let s = match &mut self.shot {
            Some(s) => s,
            None => return,
        };
        s.frames += 1;
        if s.frames >= 120 && !s.asked {
            s.asked = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(im) = img {
            let b: Vec<u8> = im.pixels.iter().flat_map(|p| p.to_array()).collect();
            if let Some(d) = s.file.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let ok = image::save_buffer(&s.file, &b, im.size[0] as u32, im.size[1] as u32, image::ColorType::Rgba8);
            if let Err(e) = ok {
                eprintln!("could not save the picture: {e}");
                std::process::exit(1);
            }
            self.shot = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if s.frames > 600 {
            eprintln!("no picture was produced");
            std::process::exit(2);
        }
    }
}
