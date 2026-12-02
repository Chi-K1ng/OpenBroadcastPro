//! The playlist window: category tree and song list.
use crate::app::*;
use crate::core::*;
use crate::dialogs::{Apply, Do};
use crate::engine::*;
use crate::library::Id;
use crate::library::*;
use crate::panels::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;

pub const SONG_MENU: [(u8, &str, &str); 23] = [
    (0, "Queue Bottom", "Enter"),
    (1, "Queue Top", "Ctrl+Enter"),
    (2, "Play in Deck A", ""),
    (3, "Play in Deck B", ""),
    (255, "", ""),
    (4, "Add Files", "Ctrl+O"),
    (5, "Add Directory", "Ctrl+D"),
    (6, "Add URL", "Ctrl+U"),
    (7, "Add Playlist", "Ctrl+L"),
    (255, "", ""),
    (10, "Remove", "Del"),
    (11, "Crop", "Shift+Del"),
    (13, "Remove duplicates", ""),
    (14, "Delete from ALL", "Ctrl+Shift+Del"),
    (15, "Delete physical file", ""),
    (255, "", ""),
    (20, "Save as M3U", "Ctrl+S"),
    (21, "Search", "Ctrl+F"),
    (22, "Select all", "Ctrl+A"),
    (23, "Invert selection", "Ctrl+I"),
    (25, "Change selected songs...", ""),
    (255, "", ""),
    (24, "Song Info", "Alt+S"),
];
pub const SORTS: [&str; 12] = [
    "By Artist", "By Title", "By Album", "By Year", "By Duration", "By Filename", "By Weight", "By Balance", "By Date added", "By Date played", "By Times played", "By Times requested",
];

impl Studio {
    fn view_dest(&self) -> Dest {
        match &self.view {
            View::Cat(c) => Dest::Cat(*c),
            View::Type(t) | View::AllType(t) => Dest::Type(*t),
            _ => Dest::Library,
        }
    }
    pub fn playlist(&mut self, ui: &mut Ui, b: Rect) {
        self.refresh_view();
        let wide = b.width() > 420.0 && b.height() < b.width() * 1.3;
        let bar = Rect::from_min_max(b.min, pos2(b.max.x, b.min.y + 30.0));
        let q = |x: f32, w: f32| Rect::from_min_size(pos2(x, bar.min.y + 3.0), vec2(w, 24.0));
        if btn(ui, q(bar.min.x + 4.0, 104.0), if self.tree_min { "▾ Categories" } else { "▴ Categories" }, 13.0, !self.tree_min, acc()).clicked() {
            self.tree_min = !self.tree_min;
        }
        if btn(ui, q(bar.max.x - 130.0, 60.0), "Float", 13.0, self.dlg.float_tree, acc()).on_hover_text("Show the categories in a window of their own").clicked() {
            self.dlg.float_tree = !self.dlg.float_tree;
        }
        if btn(ui, q(bar.max.x - 66.0, 62.0), "Target", 13.0, self.dlg.target, acc()).on_hover_text("Drop target: drag songs here to file them").clicked() {
            self.dlg.target = !self.dlg.target;
        }
        let mut rest = Rect::from_min_max(pos2(b.min.x, bar.max.y), b.max);
        if !self.tree_min {
            let tr = if wide {
                let r = Rect::from_min_max(rest.min, pos2(rest.min.x + rest.width() * 0.34, rest.max.y));
                rest.min.x = r.max.x + 3.0;
                r
            } else {
                let h = (rest.height() * 0.34).max(90.0);
                let r = Rect::from_min_max(rest.min, pos2(rest.max.x, rest.min.y + h));
                rest.min.y = r.max.y + 3.0;
                r
            };
            self.tree(ui, tr);
        }
        let (t, m, s) = split(rest, 32.0, 22.0);
        let mut x = t.min.x + 4.0;
        let mut at = |gap: f32| {
            let r = Rect::from_min_size(pos2(x, t.min.y + 3.0), vec2(26.0, 26.0));
            x += 29.0 + gap;
            r
        };
        let add = ibtn(ui, at(0.0), Ic::Plus, false, green(), "Add files to category");
        let rem = ibtn(ui, at(0.0), Ic::Minus, false, red(), "Remove selected files");
        let save = ibtn(ui, at(8.0), Ic::Save, false, acc(), "Save playlist category to file");
        let find = ibtn(ui, at(0.0), Ic::Search, false, acc(), "Find a song");
        let refr = ibtn(ui, at(0.0), Ic::Refresh, false, acc(), "Refresh the list");
        let tx = x + 6.0;
        line(ui.painter(), pos2(tx, t.center().y - 8.0), t.max.x - tx - 6.0, &self.view_name(), f(13.0), acc());
        self.drop_menu(ui, &add, "p_add", |s, ui| s.song_add_menu(ui));
        self.drop_menu(ui, &rem, "p_rem", |s, ui| {
            for (k, n, c) in [(10, "Remove", "Del"), (11, "Crop", "Shift+Del"), (12, "Clear", "Ctrl+Del"), (13, "Remove duplicates", ""), (14, "Delete from ALL", "Ctrl+Shift+Del"), (15, "Delete physical file", "")] {
                if mi(ui, n, c) {
                    s.song_cmd(k);
                }
            }
        });
        self.drop_menu(ui, &save, "p_save", |s, ui| {
            let ids = s.view_ids.clone();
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
            self.shuffled = false;
            self.c.lib.lock().touch();
        }
        // Group views list their groups first.
        if let View::Group(fld, az) = self.view.clone() {
            let g = self.c.lib.lock().groups(fld, az);
            let mk = |i: usize| Row::new(i as Id + 1, 0, vec![(i + 1).to_string(), g[i].clone()]);
            let mut st = ListState::default();
            let o = list(ui, m, "groups", &[("#", 44.0, true), ("Select Group", 0.0, false)], g.len(), &mut st, &mk, false, &mut |_| {});
            if let Some(n) = o.dbl.or(st.sel.iter().next().cloned()).and_then(|i| g.get(i as usize - 1)) {
                self.view = View::GroupItem(fld, az, n.clone());
            }
            self.status(ui, s, &format!("{} groups", g.len()), "Idle");
            return;
        }
        let ids = self.view_ids.clone();
        let mut st = self.list_state("songs");
        let mut want: Option<u8> = None;
        let c = self.c.clone();
        let (o, total) = {
            // The library stays open while the rows are drawn; menu choices run afterwards.
            let lib = c.lib.lock();
            let total: u64 = ids.iter().filter_map(|i| lib.song(*i)).map(|s| s.dur as u64).sum();
            let onair = lib.onair;
            let mk = |i: usize| match lib.song(ids[i]) {
                Some(s) => {
                    let mut r = Row::new(s.id, s.id, vec![(i + 1).to_string(), s.combine(), mmss(s.dur)]);
                    r.color = if onair == Some(s.id) { Some(acc()) } else if s.gone { Some(red()) } else { None };
                    r
                }
                None => Row::new(ids[i], 0, vec![]),
            };
            let cols: [Col; 3] = [("#", 44.0, true), LIST3[1], LIST3[2]];
            let o = list(ui, m, "songs", &cols, ids.len(), &mut st, &mk, true, &mut |ui| {
                ui.set_min_width(190.0);
                for (k, n, s) in SONG_MENU {
                    if n.is_empty() {
                        ui.separator();
                    } else if mi(ui, n, s) {
                        want = Some(k);
                    }
                }
                ui.menu_button("Sort", |ui| {
                    for (k, n) in SORTS.iter().enumerate() {
                        if mi(ui, n, "") {
                            want = Some(100 + k as u8);
                        }
                    }
                    ui.separator();
                    if mi(ui, "Shuffle list", "Ctrl+R") {
                        want = Some(99);
                    }
                });
            });
            (o, total)
        };
        self.after_list("songs", st, &o);
        if let Some(k) = want {
            self.song_cmd(k);
        }
        if let Some(id) = o.dbl {
            self.c.lib.lock().enqueue(id, false, None);
        }
        if let Some((d, at)) = o.drop {
            if let View::Cat(cid) = self.view {
                let mut l = self.c.lib.lock();
                if let Some(cat) = l.cat_mut(cid) {
                    let before = cat.songs.iter().take(at).filter(|s| !d.songs.contains(s)).count();
                    cat.songs.retain(|s| !d.songs.contains(s));
                    for (k, s) in d.songs.iter().enumerate() {
                        let n = cat.songs.len();
                        cat.songs.insert((before + k).min(n), *s);
                    }
                }
            } else {
                let v = self.view.clone();
                self.apply_drop(&v, &d.songs);
            }
        }
        let busy = match self.c.progress.lock().as_ref() {
            Some(p) if p.total > 0 => format!("Adding {}%", p.found * 100 / p.total.max(1)),
            Some(_) => "Adding...".into(),
            None => "Idle".to_string(),
        };
        self.status(ui, s, &format!("{} tracks ({})", ids.len(), mmss(total.min(u32::MAX as u64) as u32)), &busy);
    }
    /// Dropping songs on a smart category changes the songs to match it.
    pub fn apply_drop(&mut self, v: &View, songs: &[Id]) {
        let mut l = self.c.lib.lock();
        if let View::Cat(c) = v {
            l.put(*c, songs);
            return;
        }
        for id in songs {
            if let Some(s) = l.song_mut(*id) {
                match v {
                    View::Type(t) | View::AllType(t) => s.kind = *t,
                    View::Band(b) => {
                        s.kind = 'S';
                        s.weight = (BANDS[*b].1 + BANDS[*b].2) / 2.0;
                    }
                    View::Overlay(o) => s.overlay = *o,
                    View::Rights(r, y) => {
                        let mut p: Vec<&str> = s.rights.split(',').filter(|x| !x.is_empty() && x != r).collect();
                        if *y {
                            p.push(r);
                        }
                        s.rights = p.join(",");
                    }
                    View::Limit(k) => {
                        s.limit = [0, 1, 1, 1, 2][*k as usize];
                        s.limit_action = ["none", "none", "remove", "erase", "none"][*k as usize].into();
                    }
                    View::Bin => s.gone = true,
                    _ => {}
                }
            }
        }
    }
    fn song_add_menu(&mut self, ui: &mut Ui) {
        for (k, n, s) in [(5u8, "Add Directory", "Ctrl+D"), (4, "Add Files", "Ctrl+O"), (6, "Add URL", "Ctrl+U"), (7, "Add Playlist", "Ctrl+L")] {
            if mi(ui, n, s) {
                self.song_cmd(k);
            }
        }
    }
    pub fn song_cmd(&mut self, k: u8) {
        let sel = self.selected_songs("songs");
        let d = self.view_dest();
        let ask = |n: usize| format!("Delete {n} song(s) from the library and every category?");
        match k {
            0 => self.c.deliver(&sel, &Dest::QueueBottom),
            1 => self.c.deliver(&sel, &Dest::QueueTop),
            2 | 3 => {
                let i = (k - 2) as usize;
                if self.s.decks[i].state == St::Playing {
                    self.toast("That deck is playing", amber());
                } else if let Some(s) = sel.first() {
                    self.c.load_song(i, *s, None);
                    self.c.play(i, false);
                }
            }
            4 => self.add_files(d),
            5 => self.add_dir(d),
            6 => self.dlg.url = Some((String::new(), d)),
            7 => self.add_list(d),
            10 | 14 if sel.is_empty() => {}
            10 => match self.view {
                View::Cat(c) => {
                    if let Some(c) = self.c.lib.lock().cat_mut(c) {
                        c.songs.retain(|s| !sel.contains(s));
                    }
                }
                _ => self.dlg.confirm(&ask(sel.len()), Do::Delete(sel, false)),
            },
            11 | 12 => {
                if let View::Cat(c) = self.view {
                    if let Some(c) = self.c.lib.lock().cat_mut(c) {
                        c.songs.retain(|s| k == 11 && sel.contains(s));
                    }
                } else {
                    self.toast("This category fills itself and can't be changed that way", amber());
                }
            }
            13 => {
                if let View::Cat(c) = self.view {
                    let mut seen = std::collections::HashSet::new();
                    let keep: Vec<Id> = {
                        let l = self.c.lib.lock();
                        l.cat(c).map(|c| c.songs.iter().filter(|i| l.song(**i).map(|s| seen.insert((s.artist.to_lowercase(), s.title.to_lowercase()))).unwrap_or(false)).cloned().collect()).unwrap_or_default()
                    };
                    if let Some(c) = self.c.lib.lock().cat_mut(c) {
                        c.songs = keep;
                    }
                }
            }
            14 => self.dlg.confirm(&ask(sel.len()), Do::Delete(sel, false)),
            15 if !sel.is_empty() => self.dlg.confirm(&format!("WARNING: delete {} file(s) from your disk for good?", sel.len()), Do::Delete(sel, true)),
            20 => {
                let ids = self.view_ids.clone();
                self.save_list(&ids, false)
            }
            21 => self.dlg.search = Some(Default::default()),
            22 => self.select("songs", false),
            23 => self.select("songs", true),
            24 => self.info("songs"),
            25 if !sel.is_empty() => self.dlg.apply = Some(Apply::new(sel)),
            99 => {
                use rand::seq::SliceRandom;
                if let View::Cat(c) = self.view {
                    if let Some(c) = self.c.lib.lock().cat_mut(c) {
                        c.songs.shuffle(&mut rand::thread_rng());
                    }
                } else {
                    self.view_ids.shuffle(&mut rand::thread_rng());
                    self.shuffled = true;
                }
            }
            k if (100..112).contains(&k) => self.sort(k as usize - 100),
            _ => {}
        }
    }
    fn sort(&mut self, k: usize) {
        let ids: Vec<Id> = {
            let l = self.c.lib.lock();
            let mut v: Vec<&Song> = self.view_ids.iter().filter_map(|i| l.song(*i)).collect();
            let lc = |s: &str| s.to_lowercase();
            use std::cmp::Reverse as Rv;
            match k {
                0 => v.sort_by_key(|s| (lc(&s.artist), lc(&s.title))),
                1 => v.sort_by_key(|s| lc(&s.title)),
                2 => v.sort_by_key(|s| (lc(&s.album), s.trackno)),
                3 => v.sort_by_key(|s| s.year.clone()),
                4 => v.sort_by_key(|s| s.dur),
                5 => v.sort_by_key(|s| lc(&s.file)),
                6 => v.sort_by(|a, b| b.weight.total_cmp(&a.weight)),
                7 => v.sort_by(|a, b| a.balance.total_cmp(&b.balance)),
                8 => v.sort_by_key(|s| s.added),
                9 => v.sort_by_key(|s| Rv(s.played)),
                10 => v.sort_by_key(|s| Rv(s.count)),
                _ => v.sort_by_key(|s| Rv(s.requested)),
            }
            v.iter().map(|s| s.id).collect()
        };
        if let View::Cat(c) = self.view {
            if let Some(c) = self.c.lib.lock().cat_mut(c) {
                c.songs = ids;
            }
        } else {
            self.view_ids = ids;
            self.shuffled = true;
        }
    }

    // ---- Tree -------------------------------------------------------------------------
    pub fn tree(&mut self, ui: &mut Ui, r: Rect) {
        well(ui.painter(), r);
        let r = r.shrink(2.0);
        let mut u = ui.new_child(UiBuilder::new().max_rect(r).id_salt("tree"));
        u.set_clip_rect(r.intersect(ui.clip_rect()));
        u.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ScrollArea::vertical().id_salt("treescroll").auto_shrink([false, false]).drag_to_scroll(false).show(&mut u, |ui| self.tree_body(ui));
    }
    pub fn tree_body(&mut self, ui: &mut Ui) {
        let (open, rs) = self.node(ui, 0, "Playlist", true, None, acc());
        rs.context_menu(|ui| {
            if mi(ui, "New", "") {
                self.new_cat(0);
            }
        });
        if open {
            self.cats(ui, 0, 1);
        }
        if self.node(ui, 0, "Content", true, None, acc()).0 {
            for (t, n) in CONTENT {
                self.node(ui, 1, n, false, Some(View::Type(t)), text_c());
            }
            for (t, n) in CONTENT {
                self.node(ui, 1, &format!("{n} (All)"), false, Some(View::AllType(t)), dim());
            }
        }
        if self.node(ui, 0, "Special", true, None, acc()).0 {
            if self.node(ui, 1, "Weighted Rotation", true, None, text_c()).0 {
                for (i, b) in BANDS.iter().enumerate() {
                    self.node(ui, 2, b.0, false, Some(View::Band(i)), text_c());
                }
            }
            if self.node(ui, 1, "Overlay", true, None, text_c()).0 {
                self.node(ui, 2, "Overlay (Yes)", false, Some(View::Overlay(true)), text_c());
                self.node(ui, 2, "Overlay (No)", false, Some(View::Overlay(false)), text_c());
            }
            if self.node(ui, 1, "Song Rights", true, None, text_c()).0 {
                for (k, n) in [("broadcast", "Broadcast"), ("download", "Download"), ("on-demand", "On-demand"), ("royaltyfree", "Royalty free")] {
                    self.node(ui, 2, &format!("{n} (Yes)"), false, Some(View::Rights(k, true)), text_c());
                    self.node(ui, 2, &format!("{n} (No)"), false, Some(View::Rights(k, false)), text_c());
                }
            }
            if self.node(ui, 1, "Play limit", true, None, text_c()).0 {
                for (i, n) in LIMITS.iter().enumerate() {
                    self.node(ui, 2, n, false, Some(View::Limit(i as u8)), text_c());
                }
            }
        }
        if self.node(ui, 0, "Groups", true, None, acc()).0 {
            for (n, k, az) in [("By Artist (A to Z)", "artist", true), ("By Title (A to Z)", "title", true), ("By Artist", "artist", false), ("By Title", "title", false), ("By Album", "album", false), ("By Year", "year", false), ("By Genre", "genre", false)] {
                self.node(ui, 1, n, false, Some(View::Group(k, az)), text_c());
            }
        }
        self.node(ui, 0, "Recycle Bin", false, Some(View::Bin), acc());
    }
    fn new_cat(&mut self, parent: Id) {
        let mut l = self.c.lib.lock();
        let id = l.add_cat("New category", parent);
        let n = l.cat(id).map(|c| c.name.clone()).unwrap_or_default();
        if let Some(p) = l.cat(parent) {
            self.open.insert(p.name.clone());
        }
        self.open.insert("Playlist".into());
        self.renaming = Some((id, n));
    }
    fn cats(&mut self, ui: &mut Ui, parent: Id, depth: usize) {
        let l: Vec<(Id, String, bool)> = {
            let g = self.c.lib.lock();
            g.cats.iter().filter(|c| c.parent == parent && depth < 12).map(|c| (c.id, c.name.clone(), g.cats.iter().any(|k| k.parent == c.id))).collect()
        };
        for (id, name, kids) in l {
            if let Some((rid, mut t)) = self.renaming.clone().filter(|r| r.0 == id) {
                let e = ui
                    .horizontal(|ui| {
                        ui.add_space(depth as f32 * 14.0 + 16.0);
                        ui.add(TextEdit::singleline(&mut t).desired_width(140.0).id_salt("rename"))
                    })
                    .inner;
                if e.lost_focus() {
                    if !t.trim().is_empty() {
                        if let Some(c) = self.c.lib.lock().cat_mut(id) {
                            c.name = t.trim().into();
                        }
                    }
                    self.renaming = None;
                } else {
                    if !e.has_focus() {
                        e.request_focus();
                    }
                    self.renaming = Some((rid, t));
                }
                continue;
            }
            let (open, rs) = self.node(ui, depth, &name, kids, Some(View::Cat(id)), text_c());
            rs.context_menu(|ui| {
                if mi(ui, "New", "") {
                    self.new_cat(id);
                }
                if mi(ui, "Rename", "") {
                    self.renaming = Some((id, name.clone()));
                }
                if mi(ui, "Delete", "") {
                    self.dlg.confirm(&format!("Delete the category \"{name}\"? The songs stay in the library."), Do::DeleteCat(id));
                }
                ui.separator();
                ui.menu_button("Add", |ui| {
                    self.view = View::Cat(id);
                    self.song_add_menu(ui)
                });
            });
            if kids && open {
                self.cats(ui, id, depth + 1);
            }
        }
    }
    fn node(&mut self, ui: &mut Ui, depth: usize, name: &str, kids: bool, v: Option<View>, c: Color32) -> (bool, Response) {
        let (r, rs) = ui.allocate_exact_size(vec2(ui.available_width(), 19.0), Sense::click());
        let open = self.open.contains(name);
        let p = ui.painter().clone();
        let on = v.is_some() && v.as_ref() == Some(&self.view);
        if on {
            p.rect_filled(r, 2.0, a(acc(), 0.22));
        } else if rs.hovered() {
            p.rect_filled(r, 2.0, a(acc(), 0.08));
        }
        let x = r.min.x + 4.0 + depth as f32 * 14.0;
        if kids {
            icon(&p, Rect::from_center_size(pos2(x + 6.0, r.center().y), vec2(10.0, 10.0)), if open { Ic::Down } else { Ic::Right }, dim());
        } else {
            p.rect_filled(Rect::from_center_size(pos2(x + 6.0, r.center().y), vec2(4.0, 4.0)), 1.0, a(c, 0.7));
        }
        line(&p, pos2(x + 16.0, r.center().y - 8.0), r.max.x - x - 18.0, name, f(12.5), if on { Color32::WHITE } else { c });
        if let Some(v) = &v {
            if let Some(d) = dropped(ui, r) {
                self.apply_drop(v, &d.songs);
                self.toast(&format!("{} song(s) filed under {name}", d.songs.len()), green());
            }
        }
        if rs.clicked() {
            let arrow = kids && ui.input(|i| i.pointer.interact_pos()).map(|q| q.x < x + 14.0).unwrap_or(false);
            match v {
                Some(v) if !arrow => self.view = v,
                _ => {
                    if !self.open.remove(name) {
                        self.open.insert(name.into());
                    }
                }
            }
        }
        (open, rs)
    }
}
