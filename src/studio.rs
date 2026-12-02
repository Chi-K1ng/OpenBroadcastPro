//! Sound effects, microphone, voice tracking, crossfade, volume and clock windows.
use crate::app::*;
use crate::core::*;
use crate::decks::m2;
use crate::dsp::fader_db;
use crate::library::Id;
use crate::library::*;
use crate::panels::*;
use crate::theme::*;
use crate::track::{Track, SR};
use crate::widgets::*;
use egui::*;
use std::sync::Arc;

impl Studio {
    // ---- Sound effects ----------------------------------------------------------------
    pub fn sound_fx(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 338.0, 182.0);
        let p = ui.painter().clone();
        let v = match &self.fx_cat {
            Dest::Cat(c) => View::Cat(*c),
            _ => View::AllType('X'),
        };
        let ids: Vec<Id> = self.c.lib.lock().view(&v);
        let pages = ids.len().saturating_sub(1) / 16 + 1;
        self.fx_page = self.fx_page.min(pages - 1);
        let m = btn(ui, l.r(6.0, 5.0, 58.0, 25.0), "Menu ▾", 12.0 * l.k, false, acc());
        self.drop_menu(ui, &m, "fxmenu", |s, ui| {
            if mi(ui, "Sound FX (All)", "") {
                s.fx_cat = Dest::Type('X');
            }
            let cats: Vec<(Id, String)> = s.c.lib.lock().cats.iter().map(|c| (c.id, c.name.clone())).collect();
            for (i, n) in cats {
                if mi(ui, &n, "") {
                    s.fx_cat = Dest::Cat(i);
                }
            }
            ui.separator();
            if mi(ui, "Add sound effects...", "") {
                s.add_files(Dest::Type('X'));
            }
        });
        if ibtn(ui, l.c(70.0, 5.0, 26.0, 25.0), Ic::Refresh, false, acc(), "Refresh").clicked() {
            self.c.lib.lock().touch();
            self.c.auto.lock().fx_cache.clear();
        }
        if btn(ui, l.r(102.0, 5.0, 30.0, 25.0), "EQ", 12.0 * l.k, self.s.fx_eq, green()).clicked() {
            self.dlg.open_eq(100);
        }
        if round(ui, l.c(140.0, 3.0, 29.0, 29.0), Ic::Left, false, acc(), "Previous page").clicked() {
            self.fx_page = self.fx_page.saturating_sub(1);
        }
        p.text(l.p(208.0, 17.5), Align2::CENTER_CENTER, format!("Page {}/{}", self.fx_page + 1, pages), l.f(12.0), dim());
        if round(ui, l.c(246.0, 3.0, 29.0, 29.0), Ic::Right, false, acc(), "Next page").clicked() {
            self.fx_page = (self.fx_page + 1).min(pages - 1);
        }
        for k in 0..16 {
            let r = l.r(5.0 + (k % 4) as f32 * 68.0, 37.0 + (k / 4) as f32 * 36.0, 65.0, 33.0);
            let n = self.fx_page * 16 + k;
            let s = ids.get(n).and_then(|i| self.c.lib.lock().song(*i).map(|s| (s.id, s.title.clone(), s.dur)));
            let (id, t, d) = match s {
                Some(s) => s,
                None => {
                    p.rect_filled(r, 4.0, well_c());
                    p.rect_stroke(r, 4.0, Stroke::new(1.0_f32, a(line_c(), 0.5)), StrokeKind::Inside);
                    continue;
                }
            };
            let on = self.s.fx_on.iter().find(|f| f.0 == id).map(|f| f.1);
            let hue = mix(acc(), acc2(), (k % 4) as f32 / 3.0);
            let rs = ui.interact(r, ui.id().with(("fx", k)), Sense::click());
            let hot = on.is_some() || rs.hovered();
            p.rect_filled(r, 4.0, if on.is_some() { mix(panel(), hue, 0.45) } else if hot { mix(panel(), hue, 0.22) } else { raised() });
            if let Some(o) = on {
                p.rect_filled(Rect::from_min_size(pos2(r.min.x, r.max.y - 3.0), vec2(r.width() * o.min(1.0), 3.0)), 1.0, hue);
            }
            p.rect_stroke(r, 4.0, Stroke::new(1.0_f32, if hot { hue } else { mix(line_c(), hue, 0.35) }), StrokeKind::Inside);
            line(&p, r.min + vec2(4.0, 2.0), r.width() - 8.0, &t, l.f(11.0), text_c());
            p.text(r.left_bottom() + vec2(4.0, -2.0), Align2::LEFT_BOTTOM, format!("0:{:04.1}", d as f32 / 1000.0), l.f(9.0), dim());
            p.text(r.right_bottom() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM, (n + 1).to_string(), l.f(9.0), hue);
            if rs.clicked() {
                self.c.fx_play(id);
            }
            rs.context_menu(|ui| {
                if mi(ui, "Song Info", "") {
                    self.dlg.open_song(&self.c, id);
                }
                if mi(ui, "Stop", "") {
                    self.c.eng.st.lock().fx.retain(|f| f.slot != id);
                }
            });
        }
        if let Some(d) = dropped(ui, b) {
            self.apply_drop(&v, &d.songs);
        }
        p.text(l.p(307.0, 4.0), Align2::CENTER_TOP, "Volume", l.f(10.0), dim());
        let mut v = self.s.fx_vol;
        vfader(ui, l.r(292.0, 20.0, 30.0, 106.0), "fxv", &mut v, 0.0, 350.0, 255.0, acc()).on_hover_text(fader_db(v));
        if v != self.s.fx_vol {
            self.c.eng.st.lock().fx_vol = v;
            self.c.mark();
        }
        if btn(ui, l.r(280.0, 131.0, 26.0, 19.0), "Air", 11.0 * l.k, self.s.fx_air, green()).clicked() {
            self.c.eng.st.lock().fx_air = !self.s.fx_air;
        }
        if btn(ui, l.r(308.0, 131.0, 26.0, 19.0), "Cue", 11.0 * l.k, self.s.fx_cue, amber()).clicked() {
            self.c.eng.st.lock().fx_cue = !self.s.fx_cue;
        }
        if btn(ui, l.r(280.0, 154.0, 54.0, 24.0), "STOP", 12.5 * l.k, !self.s.fx_on.is_empty(), red()).clicked() {
            self.c.eng.st.lock().fx.clear();
        }
    }

    // ---- Microphone -------------------------------------------------------------------
    pub fn voice_fx(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 338.0, 182.0);
        let p = ui.painter().clone();
        let e = self.c.eng.clone();
        if btn(ui, l.r(14.0, 6.0, 50.0, 24.0), "Config", 12.0 * l.k, false, acc()).clicked() {
            self.dlg.open_config(&self.c, 6);
        }
        let eq = e.st.lock().mic_eq.on;
        if btn(ui, l.r(67.0, 6.0, 32.0, 24.0), "EQ", 12.0 * l.k, eq, green()).clicked() {
            self.dlg.open_eq(101);
        }
        if led_btn(ui, l.r(14.0, 36.0, 85.0, 27.0), "Mic On", 12.5 * l.k, self.s.mic_on, green()).clicked() {
            let mut s = e.st.lock();
            s.mic_on = !self.s.mic_on;
            if !s.mic_on {
                s.talk = false;
                s.lock_talk = false;
            }
        }
        // Press to talk
        let r = l.r(14.0, 69.0, 85.0, 75.0);
        let rs = ui.interact(r, ui.id().with("talk"), Sense::click_and_drag());
        let down = rs.is_pointer_button_down_on();
        let live = self.s.mic_on && (self.s.talk || self.s.lock || down);
        let c = if live { red() } else { acc() };
        p.rect_filled(r, 6.0, if live { mix(panel(), red(), 0.3) } else { raised() });
        if live {
            let k = (self.time * 5.0).sin() as f32 * 0.5 + 0.5;
            for n in 1..5 {
                p.rect_stroke(r.expand(n as f32), 7.0, Stroke::new(1.0_f32, a(red(), 0.3 * k / n as f32)), StrokeKind::Outside);
            }
        }
        p.rect_stroke(r, 6.0, Stroke::new(1.2_f32, if rs.hovered() || live { c } else { mix(line_c(), c, 0.4) }), StrokeKind::Inside);
        icon(&p, Rect::from_center_size(r.center() - vec2(0.0, 9.0 * l.k), vec2(44.0, 44.0) * l.k), Ic::Mic, if live { red() } else { text_c() });
        p.text(pos2(r.center().x, r.max.y - 5.0), Align2::CENTER_BOTTOM, if live { "ON AIR" } else { "PRESS TO TALK" }, l.f(10.5), if live { red() } else { dim() });
        if down && !self.s.mic_on {
            e.st.lock().mic_on = true;
        }
        if down != self.s.talk {
            e.st.lock().talk = down;
        }
        if led_btn(ui, l.r(14.0, 149.0, 85.0, 27.0), "Lock talk", 12.5 * l.k, self.s.lock, red()).clicked() {
            let mut s = e.st.lock();
            s.lock_talk = !self.s.lock;
            if s.lock_talk {
                s.mic_on = true;
            }
        }
        p.text(l.p(146.0, 3.0), Align2::CENTER_TOP, "Music", l.f(12.5), text_c());
        p.text(l.p(146.0, 20.0), Align2::CENTER_TOP, "Volume", l.f(10.0), dim());
        let mut v = self.s.music_vol;
        vfader(ui, l.r(130.0, 38.0, 32.0, 108.0), "musv", &mut v, 0.0, 350.0, 255.0, acc()).on_hover_text(format!("Music volume: {}", fader_db(v)));
        if v != self.s.music_vol {
            e.st.lock().music_vol = v;
            self.c.mark();
        }
        if led_btn(ui, l.r(119.0, 152.0, 54.0, 20.0), "Auto", 11.0 * l.k, self.s.auto_fade, green()).on_hover_text("Fade the music down while you talk").clicked() {
            e.st.lock().auto_fade = !self.s.auto_fade;
        }
        p.text(l.p(218.0, 3.0), Align2::CENTER_TOP, "Mic", l.f(12.5), text_c());
        for (k, n, tip) in [(0u8, "V", "Volume"), (1, "S", "Voice speed and pitch")] {
            if btn(ui, l.r(198.0 + k as f32 * 21.0, 19.0, 19.0, 17.0), n, 10.5 * l.k, self.mic_mode == k, acc2()).on_hover_text(tip).clicked() {
                self.mic_mode = k;
            }
        }
        let vol = self.mic_mode == 0;
        let (mut v, lo, hi, home) = if vol { (self.s.mic_vol, 0.0, 350.0, 255.0) } else { (self.s.mic_speed, -40.0, 40.0, 0.0) };
        let old = v;
        let tip = if vol { format!("Volume: {}", fader_db(v)) } else { format!("Speed: {v:+.1}") };
        vfader(ui, l.r(202.0, 40.0, 32.0, 106.0), if vol { "micv" } else { "mics" }, &mut v, lo, hi, home, acc2()).on_hover_text(tip);
        if v != old {
            let mut s = e.st.lock();
            if vol {
                s.mic_vol = v
            } else {
                s.mic_speed = v
            }
        }
        if btn(ui, l.r(190.0, 152.0, 27.0, 20.0), "Air", 11.0 * l.k, self.s.mic_air, green()).clicked() {
            e.st.lock().mic_air = !self.s.mic_air;
        }
        if btn(ui, l.r(219.0, 152.0, 27.0, 20.0), "Cue", 11.0 * l.k, self.s.mic_cue, amber()).clicked() {
            e.st.lock().mic_cue = !self.s.mic_cue;
        }
        vu(&p, l.r(260.0, 4.0, 73.0, 160.0), self.s.mic_vu, true, l.k);
        let t = if live { "On-Air".to_string() } else if self.s.mic_on { e.mic_info.lock().clone() } else { "Idle...".into() };
        line(&p, l.p(258.0, 166.0), 78.0 * l.sx, &t, l.f(10.0), if live { red() } else { dim() });
    }

    // ---- Voice tracking ----------------------------------------------------------------
    pub fn voice_track(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 338.0, 182.0);
        let p = ui.painter().clone();
        let e = self.c.eng.clone();
        if self.vt.was_rec && !self.s.recording {
            let r = std::mem::take(&mut e.st.lock().rec);
            self.vt.samples = Arc::new(r);
            self.vt.pos = 0.0;
            self.vt.file = None;
        }
        self.vt.was_rec = self.s.recording;
        let rec = self.s.recording;
        if led_btn(ui, l.r(9.0, 6.0, 83.0, 27.0), if rec { "Stop" } else { "Record" }, 12.5 * l.k, rec, red()).clicked() {
            let mut s = e.st.lock();
            if !rec {
                s.rec.clear();
                s.rec_play = None;
            }
            s.recording = !rec;
        }
        let playing = self.s.rec_play.is_some();
        let has = !self.vt.samples.is_empty();
        let n = self.vt.samples.len() / 2;
        if led_btn(ui, l.r(96.0, 6.0, 83.0, 27.0), if playing { "Stop " } else { "Play" }, 12.5 * l.k, playing, green()).clicked() && has && !rec {
            let next = if playing {
                None
            } else {
                let at = if self.vt.pos > 0.99 { 0 } else { (self.vt.pos * n as f32) as usize };
                Some((Track::from_samples(&self.vt.samples), at))
            };
            e.st.lock().rec_play = next;
        }
        let ed = btn(ui, l.r(9.0, 37.0, 83.0, 27.0), "Edit ▾", 12.5 * l.k, false, acc());
        self.drop_menu(ui, &ed, "vtedit", |s, ui| {
            let n = s.vt.samples.len();
            let cut = ((s.vt.pos * (n / 2) as f32) as usize * 2).min(n);
            if mi(ui, "New VoiceTrack", "") {
                s.vt.samples = Arc::new(vec![]);
                s.vt.file = None;
                s.vt.desc.clear();
                s.vt.pos = 0.0;
            }
            if mi(ui, "Delete before current position", "") {
                s.vt.samples = Arc::new(s.vt.samples[cut..].to_vec());
                s.vt.pos = 0.0;
            }
            if mi(ui, "Delete after current position", "") {
                s.vt.samples = Arc::new(s.vt.samples[..cut].to_vec());
            }
            ui.separator();
            if mi(ui, "Clear", "") {
                s.vt.samples = Arc::new(vec![]);
            }
            if mi(ui, "Delete", "") {
                if let Some(f) = s.vt.file.take() {
                    let _ = std::fs::remove_file(&f);
                }
                s.vt.samples = Arc::new(vec![]);
            }
        });
        let so = btn(ui, l.r(96.0, 37.0, 83.0, 27.0), "Store ▾", 12.5 * l.k, false, acc());
        self.drop_menu(ui, &so, "vtstore", |s, ui| {
            for (k, t) in ["Store only...", "Store & Queue...", "Quick queue"].iter().enumerate() {
                if mi(ui, t, "") {
                    s.store_voice(k);
                }
            }
        });
        let (cur, tot) = if rec {
            let t = self.s.rec_len as f64 / SR as f64;
            (t, t)
        } else {
            let t = n as f64 / SR as f64;
            if let Some(pp) = self.s.rec_play {
                self.vt.pos = pp as f32 / n.max(1) as f32;
            }
            (self.vt.pos as f64 * t, t)
        };
        for (k, (nm, v)) in [("Cur", cur), ("Tot", tot), ("Rem", tot - cur)].iter().enumerate() {
            let y = 7.0 + k as f32 * 19.0;
            p.text(l.p(211.0, y + 8.0), Align2::RIGHT_CENTER, *nm, l.f(11.0), dim());
            let r = l.r(215.0, y, 46.0, 17.0);
            lcd(&p, r);
            p.text(r.center(), Align2::CENTER_CENTER, m2(*v), l.f(12.0), if rec { red() } else { acc() });
        }
        let r = l.r(9.0, 70.0, 196.0, 27.0);
        well(&p, r);
        if rec {
            p.text(r.center(), Align2::CENTER_CENTER, "RECORDING", l.f(12.0), a(red(), 0.5 + 0.5 * (self.time * 4.0).sin().abs() as f32));
        } else if has {
            let m = (r.width() / 2.0) as usize;
            for k in 0..m {
                let a0 = k * n / m;
                let a1 = ((k + 1) * n / m).max(a0 + 1).min(n);
                let st = ((a1 - a0.min(a1)) / 24).max(1);
                let v = (a0..a1).step_by(st).map(|i| (self.vt.samples[i * 2] as f32 / 32768.0).abs()).fold(0.0, f32::max);
                let x = r.min.x + 2.0 + k as f32 * 2.0;
                let h = (v * (r.height() - 6.0)).max(1.0);
                let col = if (k as f32 / m as f32) < self.vt.pos { acc2() } else { mix(line_c(), acc2(), 0.5) };
                p.line_segment([pos2(x, r.center().y - h / 2.0), pos2(x, r.center().y + h / 2.0)], Stroke::new(1.2_f32, col));
            }
            let x = r.min.x + self.vt.pos * r.width();
            p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(2.0_f32, Color32::WHITE));
            let rs = ui.interact(r, ui.id().with("vtpos"), Sense::click_and_drag());
            if let Some(q) = rs.interact_pointer_pos() {
                self.vt.pos = ((q.x - r.min.x) / r.width()).clamp(0.0, 1.0);
                if let Some(x) = e.st.lock().rec_play.as_mut() {
                    x.1 = (self.vt.pos * n as f32) as usize;
                }
            }
        }
        if btn(ui, l.r(212.0, 71.0, 50.0, 25.0), "Config", 12.0 * l.k, false, acc()).clicked() {
            self.dlg.open_config(&self.c, 6);
        }
        p.line_segment([l.p(9.0, 102.0), l.p(262.0, 102.0)], Stroke::new(1.0_f32, line_c()));
        p.text(l.p(74.0, 116.0), Align2::RIGHT_CENTER, "Description", l.f(11.5), dim());
        ui.put(l.r(79.0, 106.0, 184.0, 21.0), TextEdit::singleline(&mut self.vt.desc).font(l.f(12.0)).margin(vec2(4.0, 2.0)));
        p.text(l.p(74.0, 141.0), Align2::RIGHT_CENTER, "Play", l.f(11.5), dim());
        ui.put(l.r(79.0, 131.0, 42.0, 21.0), DragValue::new(&mut self.vt.limit).range(0..=999));
        p.text(l.p(126.0, 141.0), Align2::LEFT_CENTER, "times and then", l.f(11.5), dim());
        let kinds: Vec<String> = TYPES.iter().map(|t| format!("{} - {}", t.0, t.1)).collect();
        let kr: Vec<&str> = kinds.iter().map(|s| s.as_str()).collect();
        pick(ui, l.r(209.0, 131.0, 54.0, 21.0), "vta", &LIMIT_ACTIONS, &mut self.vt.action);
        p.text(l.p(74.0, 166.0), Align2::RIGHT_CENTER, "Track type", l.f(11.5), dim());
        pick(ui, l.r(79.0, 156.0, 184.0, 21.0), "vtk", &kr, &mut self.vt.kind);
        vu(&p, l.r(270.0, 4.0, 63.0, 173.0), self.s.rec_vu, true, l.k);
    }
    fn store_voice(&mut self, how: usize) {
        if self.vt.samples.is_empty() {
            self.toast("Record something first", amber());
            return;
        }
        let name = if self.vt.desc.trim().is_empty() { format!("VoiceTrack {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")) } else { self.vt.desc.trim().to_string() };
        let safe: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let dir = self.c.dir.join("voice");
        let path = if how == 2 { Some(dir.join(format!("{safe}.wav"))) } else { rfd::FileDialog::new().set_directory(&dir).set_file_name(format!("{safe}.wav")).add_filter("WAVE", &["wav"]).save_file() };
        let path = match path {
            Some(p) => p,
            None => return,
        };
        if let Err(e) = crate::encoder::write_wav(&path, &self.vt.samples) {
            self.toast(&format!("Could not save: {e}"), red());
            return;
        }
        let kind = TYPES[self.vt.kind].0;
        if let Some(id) = self.c.import(&path, kind) {
            let mut l = self.c.lib.lock();
            if let Some(s) = l.song_mut(id) {
                s.title = name;
                s.kind = kind;
                s.limit = self.vt.limit;
                s.limit_action = LIMIT_ACTIONS[self.vt.action].into();
            }
            if how > 0 {
                l.enqueue(id, false, None);
            }
        }
        self.vt.file = Some(path);
        self.toast(if how > 0 { "Voice track stored and queued" } else { "Voice track stored" }, green());
    }

    // ---- Crossfade --------------------------------------------------------------------
    pub fn crossfade(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 338.0, 182.0);
        let p = ui.painter().clone();
        well(&p, l.r(5.0, 3.0, 150.0, 175.0));
        let graph = |r: Rect, cross: bool| {
            for k in 0..=18 {
                let t = k as f32 / 18.0;
                let x = r.min.x + t * r.width();
                let (ga, gb) = if cross { ((t * 1.5708).cos(), (t * 1.5708).sin()) } else { (1.0 - ((t - 0.5) * 2.0).max(0.0), 1.0 - ((0.5 - t) * 2.0).max(0.0)) };
                let (m, h) = (r.center().y, r.height() * 0.46);
                p.line_segment([pos2(x, m - 4.0), pos2(x, m - 4.0 - h * ga)], Stroke::new(1.0_f32, a(green(), 0.5)));
                p.circle_filled(pos2(x, m - 4.0 - h * ga), 1.8, green());
                p.line_segment([pos2(x, m + 4.0), pos2(x, m + 4.0 + h * gb)], Stroke::new(1.0_f32, a(acc(), 0.5)));
                p.circle_filled(pos2(x, m + 4.0 + h * gb), 1.8, acc());
            }
        };
        p.text(l.p(80.0, 6.0), Align2::CENTER_TOP, "Manual Crossfade", l.f(11.0), dim());
        graph(l.r(18.0, 24.0, 124.0, 42.0), true);
        let (x0, m0) = (self.xfade, self.mfade);
        hslider(ui, l.r(13.0, 34.0, 134.0, 22.0), "xf", &mut self.xfade, -100.0, 100.0, 0.0, acc2()).on_hover_text("Deck A to the left, Deck B to the right. Double-click: both");
        p.text(l.p(13.0, 82.0), Align2::LEFT_CENTER, "X-Fade", l.f(10.5), dim());
        p.text(l.p(147.0, 82.0), Align2::RIGHT_CENTER, "Peak", l.f(10.5), dim());
        if btn(ui, l.r(56.0, 71.0, 50.0, 22.0), "Auto", 12.5 * l.k, false, acc2()).on_hover_text("Crossfade to the next song").clicked() {
            let d = self.c.lead();
            self.c.next(d, true);
        }
        p.text(l.p(80.0, 97.0), Align2::CENTER_TOP, "Manual Fade", l.f(11.0), dim());
        graph(l.r(18.0, 113.0, 124.0, 42.0), false);
        hslider(ui, l.r(13.0, 123.0, 134.0, 22.0), "mf", &mut self.mfade, -100.0, 100.0, 0.0, acc2());
        if btn(ui, l.r(64.0, 160.0, 32.0, 14.0), "▴", 9.0 * l.k, false, acc()).on_hover_text("Reset both faders").clicked() {
            self.mfade = 0.0;
            self.xfade = 0.0;
        }
        if x0 != self.xfade || m0 != self.mfade {
            self.set_x();
        }
        // Tempo
        for k in 0..2 {
            let y = 6.0 + k as f32 * 38.0;
            let d = self.s.decks[k].clone();
            let c = if k == 0 { green() } else { acc() };
            p.text(l.p(163.0, y + 11.0), Align2::LEFT_CENTER, ["A", "B"][k], l.f(16.0), c);
            let mut t = d.tempo;
            hslider(ui, l.r(179.0, y, 101.0, 22.0), &format!("tp{k}"), &mut t, -25.0, 25.0, 0.0, c);
            if ibtn(ui, l.c(285.0, y, 20.0, 21.0), Ic::Left, false, c, "Slower").clicked() {
                t -= 0.1;
            }
            if ibtn(ui, l.c(308.0, y, 20.0, 21.0), Ic::Right, false, c, "Faster").clicked() {
                t += 0.1;
            }
            p.text(l.p(181.0, y + 23.0), Align2::LEFT_TOP, format!("{:+.1}%", d.tempo), l.f(10.0), dim());
            if btn(ui, l.r(220.0, y + 23.0, 24.0, 12.0), "0", 9.0 * l.k, false, c).clicked() {
                t = 0.0;
            }
            let bpm = if d.bpm > 0.0 && d.bpm < 225.0 { format!("{:.1} BPM", d.bpm as f64 * d.rspeed) } else { "--- BPM".into() };
            p.text(l.p(328.0, y + 23.0), Align2::RIGHT_TOP, bpm, l.f(10.0), text_c());
            if t != d.tempo {
                self.c.eng.st.lock().decks[k].tempo = t.clamp(-25.0, 25.0);
            }
        }
        // Smooth beat fade: slide from each deck's own tempo to a shared one.
        let (b0, f0) = (self.beat_x, self.beat_f);
        hslider(ui, l.r(166.0, 84.0, 163.0, 21.0), "bx", &mut self.beat_x, 0.0, 100.0, 0.0, acc2());
        for (x, v) in [(168.0, 0.0), (304.0, 100.0)] {
            if btn(ui, l.r(x, 106.0, 24.0, 12.0), "▴", 8.0 * l.k, false, acc()).clicked() {
                self.beat_x = v;
            }
        }
        p.text(l.p(248.0, 112.0), Align2::CENTER_CENTER, "Smooth Beat Fade", l.f(10.5), dim());
        p.text(l.p(180.0, 119.0), Align2::CENTER_TOP, "A<>B", l.f(9.0), dim());
        p.text(l.p(316.0, 119.0), Align2::CENTER_TOP, "A=B", l.f(9.0), dim());
        hslider(ui, l.r(166.0, 132.0, 163.0, 21.0), "bf", &mut self.beat_f, -100.0, 100.0, 0.0, acc2());
        for (x, v) in [(168.0, -100.0), (236.0, 0.0), (304.0, 100.0)] {
            if btn(ui, l.r(x, 154.0, 24.0, 12.0), "▴", 8.0 * l.k, false, acc()).clicked() {
                self.beat_f = v;
            }
        }
        p.text(l.p(180.0, 167.0), Align2::CENTER_TOP, "A-B", l.f(9.0), dim());
        p.text(l.p(248.0, 167.0), Align2::CENTER_TOP, "Beat Fade", l.f(10.0), dim());
        p.text(l.p(316.0, 167.0), Align2::CENTER_TOP, "B-A", l.f(9.0), dim());
        if b0 != self.beat_x {
            self.set_beat(self.beat_x / 100.0, 0.5);
        }
        if f0 != self.beat_f {
            // left: both follow A's tempo, right: both follow B's
            self.set_beat(1.0, (self.beat_f + 100.0) / 200.0);
        }
    }
    fn set_x(&mut self) {
        let t = (self.xfade + 100.0) / 200.0;
        let m = (self.mfade + 100.0) / 200.0;
        let ma = 1.0 - ((m - 0.5) * 2.0).max(0.0);
        let mb = 1.0 - ((0.5 - m) * 2.0).max(0.0);
        // Equal power, scaled so the middle leaves both decks at full level.
        let g = |x: f32| ((x * 1.5708).cos().max(0.0) * 1.4142).min(1.0);
        let mut s = self.c.eng.st.lock();
        s.decks[0].xgain = g(t) * ma;
        s.decks[1].xgain = g(1.0 - t) * mb;
    }
    fn set_beat(&mut self, amount: f32, pos: f32) {
        let mut s = self.c.eng.st.lock();
        let (a0, b0) = (s.decks[0].bpm, s.decks[1].bpm);
        if a0 > 0.0 && b0 > 0.0 {
            let t = a0 + (b0 - a0) * pos;
            s.decks[0].tempo = ((t / a0 - 1.0) * 100.0 * amount).clamp(-25.0, 25.0);
            s.decks[1].tempo = ((t / b0 - 1.0) * 100.0 * amount).clamp(-25.0, 25.0);
        }
    }

    // ---- Volume and clock ---------------------------------------------------------------
    pub fn volume(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 151.0, 182.0);
        let p = ui.painter().clone();
        for k in 0..2 {
            let x = 6.0 + k as f32 * 48.0;
            let c = [green(), amber()][k];
            let (mut v, on) = [(self.s.main_vol, self.s.main_on && !self.s.mute), (self.s.cue_vol, self.s.cue_on)][k];
            let old = v;
            vfader(ui, l.r(x + 7.0, 6.0, 30.0, 136.0), &format!("mv{k}"), &mut v, 0.0, 255.0, 200.0, c).on_hover_text(fader_db(v));
            let hit = btn(ui, l.r(x, 148.0, 45.0, 28.0), ["Air", "Cue"][k], 12.5 * l.k, on, c).clicked();
            if hit || v != old {
                let mut s = self.c.eng.st.lock();
                if k == 0 {
                    s.main_vol = v;
                    if hit && s.mute {
                        s.mute = false;
                    } else if hit {
                        s.main_on = !s.main_on;
                    }
                } else {
                    s.cue_vol = v;
                    s.cue_on ^= hit;
                }
                drop(s);
                self.c.mark();
            }
        }
        vu(&p, l.r(103.0, 5.0, 44.0, 172.0), self.s.vu, true, l.k * 0.9);
    }
    pub fn clock(&mut self, ui: &mut Ui, b: Rect) {
        use chrono::Timelike;
        let p = ui.painter();
        let bot = 46.0f32.min(b.height() * 0.26);
        let face = Rect::from_min_max(b.min, pos2(b.max.x, b.max.y - bot));
        let o = face.center();
        let k = face.width().min(face.height()) * 0.46;
        let n = chrono::Local::now();
        let (h, m, s) = (n.hour() as f32, n.minute() as f32, n.second() as f32 + (n.nanosecond() % 1_000_000_000) as f32 / 1e9);
        let at = |t: f32, r: f32| pos2(o.x + r * (t * std::f32::consts::TAU).sin(), o.y - r * (t * std::f32::consts::TAU).cos());
        p.circle_filled(o, k, well_c());
        p.circle_stroke(o, k, Stroke::new(1.5_f32, a(acc(), 0.6)));
        for i in 0..60 {
            let t = i as f32 / 60.0;
            let big = i % 5 == 0;
            let col = if (i as f32) <= s { acc() } else { mix(line_c(), acc(), 0.2) };
            p.line_segment([at(t, k * if big { 0.84 } else { 0.9 }), at(t, k * 0.96)], Stroke::new(if big { 2.4_f32 } else { 1.2_f32 }, col));
        }
        let hand = |t: f32, r: f32, w: f32, c: Color32| {
            p.line_segment([at(t + 0.5, k * 0.1), at(t, k * r)], Stroke::new(w + 3.0, a(c, 0.2)));
            p.line_segment([at(t + 0.5, k * 0.1), at(t, k * r)], Stroke::new(w, c));
        };
        hand((h % 12.0 + m / 60.0) / 12.0, 0.5, 4.0, text_c());
        hand((m + s / 60.0) / 60.0, 0.74, 3.0, text_c());
        hand(s / 60.0, 0.82, 1.4, acc2());
        p.circle_filled(o, 4.0, acc2());
        let d = Rect::from_min_max(pos2(b.min.x + 3.0, face.max.y), b.max - vec2(3.0 + bot, 3.0));
        lcd(p, d);
        p.text(d.center(), Align2::CENTER_CENTER, n.format("%H:%M:%S").to_string(), f((d.height() * 0.62).min(d.width() * 0.17)), acc());
        // How far the song on air has come.
        let q = Rect::from_min_max(pos2(b.max.x - bot, face.max.y), b.max - vec2(3.0, 3.0));
        let dk = &self.s.decks[self.c.lead()];
        let t = if dk.dur > 0.0 { (dk.cur / dk.dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let (c0, rr) = (q.center(), q.width().min(q.height()) * 0.42);
        p.circle_stroke(c0, rr, Stroke::new(5.0_f32, a(green(), 0.15)));
        let pts: Vec<Pos2> = (0..=40)
            .map(|i| {
                let u = t * i as f32 / 40.0 * std::f32::consts::TAU;
                pos2(c0.x + rr * u.sin(), c0.y - rr * u.cos())
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(5.0_f32, green())));
    }
}
/// A small choice box at a fixed place.
pub fn pick(ui: &mut Ui, r: Rect, id: &str, items: &[&str], v: &mut usize) {
    let rs = btn(ui, r, &format!("{} ▾", items.get(*v).unwrap_or(&"")), 11.5, false, acc());
    let pid = ui.id().with(id);
    if rs.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pid));
    }
    popup_above_or_below_widget(ui, pid, &rs, AboveOrBelow::Above, PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(120.0);
        for (i, n) in items.iter().enumerate() {
            if ui.selectable_label(*v == i, *n).clicked() {
                *v = i;
            }
        }
    });
}
