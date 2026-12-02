//! Queue, history, requests and playlist windows.
use crate::app::*;
use crate::config::*;
use crate::core::*;
use crate::dialogs::Do;
use crate::engine::*;
use crate::library::Id;
use crate::library::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use std::cell::RefCell;
use std::collections::HashSet;

pub const LIST3: [Col; 3] = [("ETA", 64.0, true), ("Artist - Title", 0.0, false), ("Duration", 62.0, true)];
pub fn split(b: Rect, top: f32, bot: f32) -> (Rect, Rect, Rect) {
    (
        Rect::from_min_max(b.min, pos2(b.max.x, b.min.y + top)),
        Rect::from_min_max(pos2(b.min.x, b.min.y + top), pos2(b.max.x, b.max.y - bot)),
        Rect::from_min_max(pos2(b.min.x, b.max.y - bot), b.max),
    )
}
pub fn mi(ui: &mut Ui, t: &str, k: &str) -> bool {
    let mut b = Button::new(t);
    if !k.is_empty() {
        b = b.shortcut_text(k);
    }
    let r = ui.add(b).clicked();
    if r {
        ui.close_menu();
    }
    r
}
pub fn pick_audio() -> Vec<std::path::PathBuf> {
    rfd::FileDialog::new().add_filter("All media files", &AUDIO_EXT).add_filter("All files", &["*"]).pick_files().unwrap_or_default()
}

impl Studio {
    pub fn panel(&mut self, ui: &mut Ui, p: P, b: Rect) {
        match p {
            P::DeckA | P::DeckB | P::Aux1 | P::Aux2 | P::Aux3 => self.deck(ui, deck_of(p), b),
            P::Queue => self.queue(ui, b),
            P::History => self.history(ui, b),
            P::Requests => self.requests(ui, b),
            P::Playlist => self.playlist(ui, b),
            P::SoundFx => self.sound_fx(ui, b),
            P::VoiceFx => self.voice_fx(ui, b),
            P::VoiceTrack => self.voice_track(ui, b),
            P::Crossfade => self.crossfade(ui, b),
            P::Volume => self.volume(ui, b),
            P::Clock => self.clock(ui, b),
            P::Encoders => self.encoders(ui, b),
            P::Relays => self.relays(ui, b),
            P::Graph => self.graph(ui, b),
            P::Scheduler => self.scheduler(ui, b),
            P::Pal => self.pal(ui, b),
            P::Ftp => self.ftp(ui, b),
            P::Fm => self.fm(ui, b),
            P::EventLog => self.event_log(ui, b),
        }
    }
    pub fn status(&self, ui: &Ui, r: Rect, left: &str, right: &str) {
        let p = ui.painter();
        p.rect_filled(r, 0.0, deep());
        line(p, pos2(r.min.x + 6.0, r.center().y - 8.0), r.width() * 0.6, left, f(11.5), dim());
        let q = Rect::from_min_max(pos2(r.max.x - 116.0, r.min.y + 2.0), r.max - vec2(3.0, 2.0));
        if r.width() > 240.0 {
            lcd(p, q);
            p.text(q.center(), Align2::CENTER_CENTER, right, f(11.0), acc());
        }
    }
    pub fn drop_menu(&mut self, ui: &mut Ui, rs: &Response, key: &str, f2: impl FnOnce(&mut Studio, &mut Ui)) {
        let id = ui.id().with(key);
        if rs.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        popup_below_widget(ui, id, rs, PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(200.0);
            f2(self, ui)
        });
    }
    pub fn after_list(&mut self, k: &'static str, st: ListState, o: &Out) {
        if o.clicked {
            self.active = k;
        }
        self.lists.insert(k, st);
    }

    // ---- Queue ------------------------------------------------------------------------
    fn queue(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, s) = split(b, 32.0, 22.0);
        let mut x = t.min.x + 4.0;
        let mut at = |gap: f32| {
            let r = Rect::from_min_size(pos2(x, t.min.y + 3.0), vec2(26.0, 26.0));
            x += 29.0 + gap;
            r
        };
        let add = ibtn(ui, at(0.0), Ic::Plus, false, green(), "Add files to queue");
        let rem = ibtn(ui, at(0.0), Ic::Minus, false, red(), "Remove selected files from queue");
        let save = ibtn(ui, at(8.0), Ic::Save, false, acc(), "Save queue as playlist");
        let find = ibtn(ui, at(0.0), Ic::Search, false, acc(), "Search for a song");
        let refr = ibtn(ui, at(8.0), Ic::Refresh, false, acc(), "Refresh list of songs");
        let choose = ibtn(ui, at(0.0), Ic::Choose, false, acc2(), "Put another song into the queue");
        let next = ibtn(ui, at(0.0), Ic::Next, false, acc2(), "Play next song in Queue");
        self.drop_menu(ui, &add, "q_add", |s, ui| s.queue_add_menu(ui));
        self.drop_menu(ui, &rem, "q_rem", |s, ui| s.queue_remove_menu(ui));
        self.drop_menu(ui, &save, "q_save", |s, ui| {
            let ids = s.queue_songs();
            if mi(ui, "Save as M3U", "") {
                s.save_list(&ids, false);
            }
            if mi(ui, "Save as CSV", "") {
                s.save_list(&ids, true);
            }
        });
        if find.clicked() {
            self.dlg.search = Some(Default::default());
        }
        if refr.clicked() {
            self.c.lib.lock().touch();
        }
        if choose.clicked() {
            self.choose_next();
        }
        if next.clicked() {
            self.play_next();
        }
        let d = &self.s.decks[self.c.lead()];
        let rem_s = if d.state == St::Playing { d.rem } else { 0.0 };
        let (rows, total) = {
            let l = self.c.lib.lock();
            let mut eta = chrono::Local::now() + chrono::Duration::milliseconds((rem_s * 1000.0) as i64);
            let rows: Vec<Row> = l
                .queue
                .iter()
                .map(|q| {
                    let t = eta.format("%H:%M:%S").to_string();
                    let (n, d, col) = match (q.mic, l.song(q.song)) {
                        (Some(s), _) => ("Mic / Linein - Live recording".to_string(), s * 1000, Some(red())),
                        (_, Some(s)) => (s.combine(), s.dur, q.req.map(|_| amber())),
                        _ => ("<missing>".into(), 0, Some(red())),
                    };
                    eta += chrono::Duration::milliseconds(d as i64);
                    let mut r = Row::new(q.qid, q.song, vec![t, n, mmss(d)]);
                    r.color = col;
                    r
                })
                .collect();
            let total: u64 = l.queue.iter().filter_map(|q| l.song(q.song)).map(|s| s.dur as u64).sum();
            (rows, total)
        };
        let mut st = self.list_state("queue");
        let mk = |i: usize| Row { id: rows[i].id, song: rows[i].song, cells: rows[i].cells.clone(), color: rows[i].color };
        let o = {
            let me = RefCell::new(&mut *self);
            list(ui, m, "queue", &LIST3, rows.len(), &mut st, &mk, true, &mut |ui| me.borrow_mut().queue_menu(ui))
        };
        self.after_list("queue", st, &o);
        if o.dbl.is_some() {
            self.play_next();
        }
        if let Some((d, at)) = o.drop {
            let mut l = self.c.lib.lock();
            if d.from == "queue" {
                let mv: Vec<QItem> = l.queue.iter().filter(|q| d.rows.contains(&q.qid)).cloned().collect();
                let before = l.queue.iter().take(at).filter(|q| !d.rows.contains(&q.qid)).count();
                l.queue.retain(|q| !d.rows.contains(&q.qid));
                for (k, q) in mv.into_iter().enumerate() {
                    let n = l.queue.len();
                    l.queue.insert((before + k).min(n), q);
                }
            } else {
                for (k, s) in d.songs.iter().filter(|s| **s > 0).enumerate() {
                    let qid = l.new_id();
                    let n = l.queue.len();
                    l.queue.insert((at + k).min(n), QItem { qid, song: *s, req: None, mic: None });
                }
            }
            l.touch();
        }
        self.status(ui, s, &format!("{} tracks ({})", rows.len(), mmss(total as u32)), if rows.is_empty() { "Idle" } else { "Ready" });
    }
    pub fn queue_songs(&self) -> Vec<Id> {
        self.c.lib.lock().queue.iter().filter(|q| q.mic.is_none()).map(|q| q.song).collect()
    }
    fn queue_add_menu(&mut self, ui: &mut Ui) {
        if mi(ui, "Add Files", "Ctrl+O") {
            self.add_files(Dest::QueueBottom);
        }
        if mi(ui, "Add Directory", "Ctrl+D") {
            self.add_dir(Dest::QueueBottom);
        }
        if mi(ui, "Add URL", "Ctrl+U") {
            self.dlg.url = Some((String::new(), Dest::QueueBottom));
        }
        if mi(ui, "Add Playlist", "Ctrl+L") {
            self.add_list(Dest::QueueBottom);
        }
        if mi(ui, "Add Mic / Linein", "Ctrl+M") {
            self.dlg.mic = Some((0, 5, 0));
        }
    }
    fn queue_remove_menu(&mut self, ui: &mut Ui) {
        let sel = self.list_state("queue").sel;
        if mi(ui, "Remove", "Del") {
            self.queue_keep(|q| !sel.contains(&q.qid));
        }
        if mi(ui, "Crop", "Shift+Del") {
            self.queue_keep(|q| sel.contains(&q.qid));
        }
        if mi(ui, "Clear", "Ctrl+Del") {
            self.queue_keep(|_| false);
        }
        if mi(ui, "Remove duplicates", "") {
            let mut seen = HashSet::new();
            let n = self.c.lib.lock().queue.len();
            self.queue_keep(|q| q.mic.is_some() || seen.insert(q.song));
            let k = n - self.c.lib.lock().queue.len();
            self.toast(&format!("{k} duplicate tracks removed"), acc());
        }
        ui.separator();
        let songs = self.selected_songs("queue");
        self.delete_items(ui, songs);
    }
    fn queue_keep(&mut self, mut keep: impl FnMut(&QItem) -> bool) {
        let mut l = self.c.lib.lock();
        l.queue.retain(|q| keep(q));
        l.touch();
    }
    fn delete_items(&mut self, ui: &mut Ui, songs: Vec<Id>) {
        if mi(ui, "Delete from ALL", "Ctrl+Shift+Del") && !songs.is_empty() {
            self.dlg.confirm(&format!("Delete {} song(s) from the library and every category?", songs.len()), Do::Delete(songs.clone(), false));
        }
        if mi(ui, "Delete physical file", "") && !songs.is_empty() {
            self.dlg.confirm(&format!("WARNING: delete {} file(s) from your disk for good?", songs.len()), Do::Delete(songs, true));
        }
    }
    fn queue_menu(&mut self, ui: &mut Ui) {
        if mi(ui, "Play next", "Enter") {
            self.play_next();
        }
        if mi(ui, "Choose next", "Ctrl+N") {
            self.choose_next();
        }
        ui.separator();
        ui.menu_button("Add", |ui| self.queue_add_menu(ui));
        ui.menu_button("Remove", |ui| self.queue_remove_menu(ui));
        if mi(ui, "Save as M3U", "Ctrl+S") {
            let ids = self.queue_songs();
            self.save_list(&ids, false);
        }
        ui.separator();
        if mi(ui, "Search", "Ctrl+F") {
            self.dlg.search = Some(Default::default());
        }
        if mi(ui, "Shuffle", "Ctrl+R") {
            self.shuffle_queue();
        }
        ui.separator();
        if mi(ui, "Select all", "Ctrl+A") {
            self.select("queue", false);
        }
        if mi(ui, "Invert selection", "Ctrl+I") {
            self.select("queue", true);
        }
        ui.separator();
        if mi(ui, "Song Info", "Alt+S") {
            self.info("queue");
        }
    }
    fn shuffle_queue(&mut self) {
        use rand::seq::SliceRandom;
        let mut l = self.c.lib.lock();
        l.queue.shuffle(&mut rand::thread_rng());
        l.touch();
    }
    fn rows_of(&mut self, k: &str) -> Vec<(Id, Id)> {
        let l = self.c.lib.lock();
        match k {
            "queue" => l.queue.iter().map(|q| (q.qid, q.song)).collect(),
            "history" => l.history.iter().enumerate().map(|(i, h)| (i as Id + 1, h.song)).collect(),
            "requests" => l.requests.iter().filter(|r| r.code == 200 && r.status == "new").map(|r| (r.id, r.song)).collect(),
            _ => self.view_ids.iter().map(|i| (*i, *i)).collect(),
        }
    }
    pub fn select(&mut self, k: &'static str, invert: bool) {
        let rows = self.rows_of(k);
        let mut s = self.list_state(k);
        s.sel = rows.iter().map(|r| r.0).filter(|i| !invert || !s.sel.contains(i)).collect();
        self.lists.insert(k, s);
    }
    pub fn selected_songs(&mut self, k: &'static str) -> Vec<Id> {
        let s = self.list_state(k).sel;
        self.rows_of(k).into_iter().filter(|r| s.contains(&r.0) && r.1 > 0).map(|r| r.1).collect()
    }
    pub fn info(&mut self, k: &'static str) {
        if let Some(id) = self.selected_songs(k).first() {
            self.dlg.open_song(&self.c, *id);
        }
    }
    fn choose_next(&mut self) {
        match self.c.choose_next() {
            Some(id) => self.c.lib.lock().enqueue(id, false, None),
            None => self.toast("Nothing fits the rotation rules right now", amber()),
        }
    }
    fn play_next(&mut self) {
        let sel = self.list_state("queue").sel;
        {
            // The chosen song moves to the front first.
            let mut l = self.c.lib.lock();
            if let Some(k) = l.queue.iter().position(|q| sel.contains(&q.qid)) {
                let q = l.queue.remove(k);
                l.queue.insert(0, q);
                l.touch();
            }
        }
        let lead = self.c.lead().min(1);
        if self.s.decks[lead].state == St::Playing {
            // Anything waiting on the other deck makes room.
            if self.s.decks[1 - lead].state != St::Playing {
                self.c.eng.st.lock().decks[1 - lead].eject();
            }
            self.c.next(lead, true);
        } else {
            self.c.eng.st.lock().decks[0].eject();
            self.c.play(0, false);
        }
    }
    pub fn add_files(&mut self, to: Dest) {
        let f = pick_audio();
        if !f.is_empty() {
            self.c.add_paths(f, false, to);
        }
    }
    pub fn add_dir(&mut self, to: Dest) {
        if let Some(d) = rfd::FileDialog::new().pick_folder() {
            self.c.add_paths(vec![d], true, to);
        }
    }
    pub fn add_list(&mut self, to: Dest) {
        if let Some(d) = rfd::FileDialog::new().add_filter("Playlists", &["m3u", "m3u8", "pls", "asx", "wpl"]).pick_file() {
            self.c.add_paths(vec![d], false, to);
        }
    }
    pub fn save_list(&mut self, ids: &[Id], csv: bool) {
        let (n, e, t) = if csv { ("Playlist.csv", "csv", self.c.csv(ids)) } else { ("Playlist.m3u", "m3u", self.c.m3u(ids)) };
        if let Some(p) = rfd::FileDialog::new().set_file_name(n).add_filter(e, &[e]).save_file() {
            match std::fs::write(&p, t) {
                Ok(()) => self.toast("Saved", green()),
                Err(e) => self.toast(&format!("Could not save: {e}"), red()),
            }
        }
    }

    // ---- History and requests -----------------------------------------------------------
    fn history(&mut self, ui: &mut Ui, b: Rect) {
        let (_, m, s) = split(b, 0.0, 22.0);
        let (n, rows) = {
            let l = self.c.lib.lock();
            let rows: Vec<(Id, Id, Vec<String>, bool)> = l
                .history
                .iter()
                .enumerate()
                .rev()
                .take(500)
                .map(|(i, h)| {
                    let name = if h.artist.is_empty() { h.title.clone() } else { format!("{} - {}", h.artist, h.title) };
                    (i as Id + 1, h.song, vec![h.at.format("%H:%M:%S").to_string(), name, mmss(h.dur)], h.request)
                })
                .collect();
            (l.history.len(), rows)
        };
        let mk = |i: usize| {
            let h = &rows[i];
            let mut r = Row::new(h.0, h.1, h.2.clone());
            r.color = if h.3 { Some(amber()) } else { None };
            r
        };
        let mut st = self.list_state("history");
        let cols: [Col; 3] = [("Time", 64.0, true), LIST3[1], LIST3[2]];
        let o = {
            let me = RefCell::new(&mut *self);
            list(ui, m, "history", &cols, rows.len(), &mut st, &mk, true, &mut |ui| {
                let mut g = me.borrow_mut();
                for (t, k, d) in [("Queue Bottom", "Enter", Dest::QueueBottom), ("Queue Top", "Ctrl+Enter", Dest::QueueTop)] {
                    if mi(ui, t, k) {
                        let s = g.selected_songs("history");
                        g.c.deliver(&s, &d);
                    }
                }
                ui.separator();
                if mi(ui, "Search", "Ctrl+F") {
                    g.dlg.search = Some(Default::default());
                }
                if mi(ui, "Song Info", "Alt+S") {
                    g.info("history");
                }
            })
        };
        self.after_list("history", st, &o);
        if let Some(h) = o.dbl.and_then(|r| rows.iter().find(|h| h.0 == r)) {
            let mut l = self.c.lib.lock();
            if l.song(h.1).is_some() {
                l.enqueue(h.1, false, None);
            }
        }
        self.status(ui, s, &format!("{n} track{} played", if n == 1 { "" } else { "s" }), "Idle");
    }
    fn requests(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, s) = split(b, 32.0, 22.0);
        if ibtn(ui, Rect::from_min_size(t.min + vec2(4.0, 3.0), vec2(26.0, 26.0)), Ic::Refresh, false, acc(), "Refresh the list of requested tracks").clicked() {
            self.c.lib.lock().touch();
        }
        if ibtn(ui, Rect::from_min_size(t.min + vec2(33.0, 3.0), vec2(26.0, 26.0)), Ic::Clear, false, red(), "Clear the list of requested tracks").clicked() {
            self.ignore_requests(None);
        }
        let rows: Vec<(Id, Id, Vec<String>)> = {
            let l = self.c.lib.lock();
            l.requests
                .iter()
                .filter(|r| r.code == 200 && r.status == "new")
                .map(|r| {
                    let s = l.song(r.song);
                    let who = if r.name.is_empty() { String::new() } else { format!("  ({})", r.name) };
                    let name = s.map(|s| s.combine()).unwrap_or("?".into());
                    (r.id, r.song, vec![r.eta.format("%H:%M:%S").to_string(), name + &who, mmss(s.map(|s| s.dur).unwrap_or(0))])
                })
                .collect()
        };
        let mk = |i: usize| Row::new(rows[i].0, rows[i].1, rows[i].2.clone());
        let mut st = self.list_state("requests");
        let o = {
            let me = RefCell::new(&mut *self);
            list(ui, m, "requests", &LIST3, rows.len(), &mut st, &mk, true, &mut |ui| {
                let mut g = me.borrow_mut();
                if mi(ui, "Move to Bottom of Queue", "Enter") {
                    g.take_requests(false);
                }
                if mi(ui, "Move to Top of Queue", "Ctrl+Enter") {
                    g.take_requests(true);
                }
                if mi(ui, "Ignore selected requests", "Del") {
                    let s = g.list_state("requests").sel;
                    g.ignore_requests(Some(s));
                }
                if mi(ui, "Ignore all requests", "Ctrl+Del") {
                    g.ignore_requests(None);
                }
                ui.separator();
                if mi(ui, "Song Info", "Alt+S") {
                    g.info("requests");
                }
            })
        };
        self.after_list("requests", st, &o);
        if o.dbl.is_some() {
            self.take_requests(false);
        }
        let h = self.c.http.lock().clone();
        let on = self.c.cfg.lock().req.on;
        self.status(ui, s, &format!("{} waiting - {}", rows.len(), if on { &h } else { "Requests are disabled" }), if on { "Open" } else { "Closed" });
    }
    fn take_requests(&mut self, top: bool) {
        let sel = self.list_state("requests").sel;
        let inc = self.c.cfg.lock().req_inc;
        let mut l = self.c.lib.lock();
        let v: Vec<(Id, Id)> = l.requests.iter().filter(|r| sel.contains(&r.id)).map(|r| (r.id, r.song)).collect();
        for (r, s) in v {
            l.take_request(r, s, top, inc);
        }
    }
    fn ignore_requests(&mut self, which: Option<HashSet<Id>>) {
        let mut l = self.c.lib.lock();
        for r in l.requests.iter_mut().filter(|r| r.status == "new") {
            if which.as_ref().map(|w| w.contains(&r.id)).unwrap_or(true) {
                r.status = "ignored".into();
            }
        }
        l.touch();
    }

    // ---- Keys -------------------------------------------------------------------------
    pub fn list_keys(&mut self, ctx: &Context) {
        let k = |key: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, key));
        let (no, ctl, sh, alt) = (Modifiers::NONE, Modifiers::CTRL, Modifiers::SHIFT, Modifiers::ALT);
        match self.active {
            "queue" => {
                let sel = self.list_state("queue").sel;
                if k(Key::Delete, ctl) {
                    self.queue_keep(|_| false);
                }
                if k(Key::Delete, sh) {
                    self.queue_keep(|q| sel.contains(&q.qid));
                }
                if k(Key::Delete, no) {
                    self.queue_keep(|q| !sel.contains(&q.qid));
                }
                if k(Key::Enter, no) {
                    self.play_next();
                }
                if k(Key::N, ctl) {
                    self.choose_next();
                }
                if k(Key::A, ctl) {
                    self.select("queue", false);
                }
                if k(Key::I, ctl) {
                    self.select("queue", true);
                }
                if k(Key::R, ctl) {
                    self.shuffle_queue();
                }
                if k(Key::S, ctl) {
                    let ids = self.queue_songs();
                    self.save_list(&ids, false);
                }
                if k(Key::O, ctl) {
                    self.add_files(Dest::QueueBottom);
                }
                if k(Key::D, ctl) {
                    self.add_dir(Dest::QueueBottom);
                }
                if k(Key::U, ctl) {
                    self.dlg.url = Some((String::new(), Dest::QueueBottom));
                }
                if k(Key::L, ctl) {
                    self.add_list(Dest::QueueBottom);
                }
                if k(Key::M, ctl) {
                    self.dlg.mic = Some((0, 5, 0));
                }
                if k(Key::S, alt) {
                    self.info("queue");
                }
            }
            "songs" => {
                for (key, m, cmd) in [
                    (Key::Enter, ctl, 1u8),
                    (Key::Enter, no, 0),
                    (Key::Delete, ctl | sh, 14),
                    (Key::Delete, ctl, 12),
                    (Key::Delete, sh, 11),
                    (Key::Delete, no, 10),
                    (Key::A, ctl, 22),
                    (Key::I, ctl, 23),
                    (Key::R, ctl, 99),
                    (Key::S, ctl, 20),
                    (Key::O, ctl, 4),
                    (Key::D, ctl, 5),
                    (Key::U, ctl, 6),
                    (Key::L, ctl, 7),
                    (Key::S, alt, 24),
                ] {
                    if k(key, m) {
                        self.song_cmd(cmd);
                    }
                }
            }
            "history" => {
                for (m, d) in [(ctl, Dest::QueueTop), (no, Dest::QueueBottom)] {
                    if k(Key::Enter, m) {
                        let s = self.selected_songs("history");
                        self.c.deliver(&s, &d);
                    }
                }
                if k(Key::S, alt) {
                    self.info("history");
                }
            }
            "requests" => {
                if k(Key::Enter, ctl) {
                    self.take_requests(true);
                }
                if k(Key::Enter, no) {
                    self.take_requests(false);
                }
                if k(Key::Delete, ctl) {
                    self.ignore_requests(None);
                }
                if k(Key::Delete, no) {
                    let s = self.list_state("requests").sel;
                    self.ignore_requests(Some(s));
                }
            }
            _ => {}
        }
        if k(Key::F, ctl) {
            self.dlg.search = Some(Default::default());
        }
    }
}
