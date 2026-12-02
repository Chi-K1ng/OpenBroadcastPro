//! Deck windows: display, transport, waveform, faders, cue points.
use crate::app::*;
use crate::dsp::fader_db;
use crate::engine::*;
use crate::library::Id;
use crate::library::*;
use crate::panels::*;
use crate::theme::*;
use crate::track::SR;
use crate::widgets::*;
use egui::*;
use std::sync::atomic::Ordering::*;

pub fn tm(s: f64) -> String {
    let s = s.max(0.0);
    let m = (s / 60.0) as u64;
    if m >= 60 {
        format!("{}:{:02}:{:02}", m / 60, m % 60, (s % 60.0) as u64)
    } else {
        format!("{}:{:04.1}", m, (s % 60.0 * 10.0).floor() / 10.0)
    }
}
pub fn m2(s: f64) -> String {
    format!("{:02}:{:02}", (s / 60.0) as u64, (s % 60.0) as u64)
}

impl Studio {
    pub fn deck(&mut self, ui: &mut Ui, i: usize, b: Rect) {
        let l = Lay::new(b, 398.0, 182.0);
        let d = self.s.decks[i].clone();
        let p = ui.painter().clone();
        let eng = self.c.eng.clone();
        let playing = d.state == St::Playing;
        let c = if i < 2 { acc() } else { acc2() };
        // Display
        lcd(&p, l.r(5.0, 2.0, 387.0, 41.0));
        let (mode, motion) = {
            let g = self.c.cfg.lock();
            (g.time_mode, g.motion)
        };
        let (cap, val) = match mode {
            0 => ("CURRENT", tm(d.cur)),
            1 => ("REMAINING", if d.live { "LIVE".into() } else { format!("-{}", tm(d.rem)) }),
            _ => ("TOTAL", tm(d.dur)),
        };
        p.text(l.p(386.0, 5.0), Align2::RIGHT_TOP, cap, l.f(9.5), a(acc(), 0.75));
        let low = playing && d.rem < 15.0 && !d.live && d.dur > 0.0;
        let tc = if low && (self.time * 2.0).fract() < 0.5 { amber() } else { acc() };
        let g = p.text(l.p(386.0, 42.0), Align2::RIGHT_BOTTOM, if d.loaded { val } else { "-:--".into() }, l.f(23.0), tc);
        let tr = ui.interact(g.expand(3.0), ui.id().with(("time", i)), Sense::click());
        if tr.on_hover_text("Click to change the time shown").clicked() {
            let mut c = self.c.cfg.lock();
            c.time_mode = (c.time_mode + 1) % 3;
        }
        let w = g.min.x.min(l.p(316.0, 0.0).x) - l.p(52.0, 0.0).x - 6.0;
        p.text(l.p(46.0, 5.0), Align2::RIGHT_TOP, "Title:", l.f(12.0), dim());
        p.text(l.p(46.0, 23.0), Align2::RIGHT_TOP, "Artist:", l.f(12.0), dim());
        line(&p, l.p(51.0, 4.0), w, if d.loaded { &d.title } else { "" }, l.f(14.0), text_c());
        line(&p, l.p(51.0, 23.0), w, if d.loaded { &d.artist } else { "" }, l.f(12.5), mix(text_c(), acc(), 0.4));
        // Cover
        let art = l.c(6.0, 48.0, 98.0, 98.0);
        let key = if d.loaded { format!("{}{}", d.artist, d.title) } else { String::new() };
        match self.cover(ui.ctx(), &d.picture) {
            Some(t) => {
                well(&p, art);
                p.image(t.id(), art.shrink(3.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => disc(&p, art, &key, if playing && motion { self.spin + i as f32 } else { i as f32 }, if playing { d.vu[0].max(d.vu[1]) } else { 0.0 }),
        }
        let ar = ui.interact(art, ui.id().with(("art", i)), Sense::click());
        if let Some(id) = d.song {
            if ar.on_hover_text("Click to view song information").clicked() {
                self.dlg.open_song(&self.c, id);
            }
        }
        // Info
        well(&p, l.r(111.0, 48.0, 145.0, 28.0));
        let at = d.pos / SR as f64;
        let a1 = if !d.loaded {
            String::new()
        } else if d.intro > 0.0 && at < d.intro {
            format!("Intro: {}", tm(d.intro - at))
        } else if d.outro.map(|o| at >= o).unwrap_or(false) {
            format!("Outro: {}", tm(d.rem))
        } else {
            format!("Total: {}", tm(d.dur))
        };
        let a2 = if d.bpm > 0.0 && d.bpm < 225.0 { format!("BPM: {:.1}", d.bpm as f64 * d.rspeed) } else { String::new() };
        p.text(l.p(116.0, 50.0), Align2::LEFT_TOP, a1, l.f(10.5), amber());
        p.text(l.p(251.0, 50.0), Align2::RIGHT_TOP, a2, l.f(10.5), green());
        if d.loaded && d.rate > 0 {
            let t = format!("{} kbps, {:.1} kHz, {}", d.kbps, d.rate as f32 / 1000.0, ["", "Mono", "Stereo"].get(d.ch as usize).unwrap_or(&"Multi"));
            p.text(l.p(183.0, 63.0), Align2::CENTER_TOP, t, l.f(10.0), dim());
        }
        // Transport
        let paused = d.state == St::Paused;
        if round(ui, l.c(109.0, 77.0, 46.0, 46.0), if playing { Ic::Pause } else { Ic::Play }, playing || paused, if paused { amber() } else { green() }, if playing { "Pause" } else { "Play" }).clicked() {
            if playing || paused {
                eng.st.lock().decks[i].pause();
            } else {
                let sh = ui.input(|i| i.modifiers.shift);
                self.c.play(i, sh);
            }
        }
        if round(ui, l.c(159.0, 77.0, 46.0, 46.0), Ic::Stop, false, red(), "Stop").clicked() {
            eng.st.lock().decks[i].stop();
        }
        if round(ui, l.c(209.0, 77.0, 46.0, 46.0), Ic::Next, false, c, "Next").clicked() {
            if i < 2 {
                let fade = ui.input(|i| i.modifiers.shift);
                self.c.next(i, fade);
            } else {
                self.next_aux(i);
            }
        }
        if ibtn(ui, l.c(111.0, 124.0, 25.0, 24.0), Ic::Fade, d.fade < 0.99, amber(), "Fade out and stop").clicked() {
            self.c.fade_out(i, if i < 2 { After::Eject } else { After::Stop });
        }
        if ibtn(ui, l.c(139.0, 124.0, 25.0, 24.0), Ic::Eject, false, c, "Eject, or load a file").clicked() {
            if d.loaded && d.state != St::Playing {
                eng.st.lock().decks[i].eject();
            } else if !d.loaded {
                if let Some(f) = pick_audio().into_iter().next() {
                    self.c.load_file(i, &f);
                }
            } else {
                self.toast("Stop the player before ejecting", amber());
            }
        }
        let cp = btn(ui, l.c(167.0, 124.0, 25.0, 24.0), "CP", 11.0 * l.k, false, c).on_hover_text("Cue points");
        self.cue_menu(ui, &cp, i);
        if btn(ui, l.c(195.0, 124.0, 25.0, 24.0), "EQ", 11.0 * l.k, d.eq || d.agc, green()).on_hover_text("Equaliser and processing").clicked() {
            self.dlg.open_eq(i);
        }
        let (ic, tip) = if i < 2 { (Ic::Beat, "Match the beat of the other deck") } else { (Ic::Loop, "Loop") };
        if ibtn(ui, l.c(223.0, 124.0, 25.0, 24.0), ic, i >= 2 && d.looped, acc2(), tip).clicked() {
            if i < 2 {
                self.beat_match(i);
            } else {
                eng.st.lock().decks[i].looped = !d.looped;
            }
        }
        self.waveform(ui, i, l.r(6.0, 151.0, 250.0, 27.0), &d, c);
        // Volume / pitch / tempo
        well(&p, l.r(263.0, 46.0, 62.0, 133.0));
        let md = self.slider_mode[i];
        for (k, n, tip) in [(0u8, "V", "Volume"), (1, "P", "Pitch"), (2, "T", "Tempo")] {
            let alt = (k == 1 && d.pitch != 0.0) || (k == 2 && d.tempo != 0.0);
            if btn(ui, l.r(267.0 + k as f32 * 18.5, 49.0, 17.5, 16.0), n, 10.5 * l.k, md == k, if alt { amber() } else { c }).on_hover_text(tip).clicked() {
                self.slider_mode[i] = k;
            }
        }
        let (mut v, lo, hi, home, txt) = match md {
            0 => (d.vol, 0.0, 350.0, 255.0, fader_db(d.vol)),
            1 => (d.pitch, -25.0, 25.0, 0.0, format!("Pitch {:+.1}%", d.pitch)),
            _ => (d.tempo, -25.0, 25.0, 0.0, format!("Tempo {:+.1}%", d.tempo)),
        };
        let old = v;
        let z = ui.interact(l.r(265.0, 100.0, 14.0, 20.0), ui.id().with(("zero", i)), Sense::click());
        icon(&p, l.c(265.0, 100.0, 14.0, 14.0), Ic::Zero, if z.hovered() { c } else { dim() });
        if z.on_hover_text("Back to normal").clicked() {
            v = home;
        }
        vfader(ui, l.r(279.0, 70.0, 30.0, 82.0), &format!("vol{i}{md}"), &mut v, lo, hi, home, c).on_hover_text(txt);
        if v != old {
            let mut st = eng.st.lock();
            let k = &mut st.decks[i];
            match md {
                0 => k.vol = v,
                1 => k.pitch = v,
                _ => k.tempo = v,
            }
            self.c.cfg_dirty.store(true, Relaxed);
        }
        if btn(ui, l.r(266.0, 157.0, 27.0, 19.0), "Air", 11.0 * l.k, d.air, green()).on_hover_text("Send to the air output").clicked() {
            eng.st.lock().decks[i].air = !d.air;
        }
        if btn(ui, l.r(295.0, 157.0, 27.0, 19.0), "Cue", 11.0 * l.k, d.cue, amber()).on_hover_text("Listen on the cue output").clicked() {
            eng.st.lock().decks[i].cue = !d.cue;
        }
        vu(&p, l.r(329.0, 46.0, 63.0, 133.0), d.vu, true, l.k);
        // Songs dropped here
        if let Some(g) = dropped(ui, b) {
            if playing {
                self.toast("This player is busy. Drop on an idle player.", amber());
            } else if let Some(s) = g.songs.first() {
                self.c.load_song(i, *s, None);
                if g.from == "queue" {
                    let mut l = self.c.lib.lock();
                    l.queue.retain(|q| !g.rows.contains(&q.qid));
                    l.touch();
                }
            }
        }
    }
    fn waveform(&mut self, ui: &mut Ui, i: usize, r: Rect, d: &DeckView, c: Color32) {
        let p = ui.painter().clone();
        well(&p, r);
        if !d.loaded {
            return;
        }
        let n = (r.width() as usize / 2).max(20);
        let wv = self.wave(i, n);
        let total = d.track.as_ref().map(|t| t.total()).unwrap_or(0).max(1) as f64;
        let (x0, ww) = (r.min.x + 3.0, r.width() - 6.0);
        let head = (d.pos / total).clamp(0.0, 1.0) as f32;
        for (k, v) in wv.iter().enumerate() {
            let t = k as f32 / wv.len().max(1) as f32;
            let h = (v.powf(0.8) * (r.height() - 6.0)).max(1.0);
            let x = x0 + t * ww;
            p.line_segment([pos2(x, r.center().y - h / 2.0), pos2(x, r.center().y + h / 2.0)], Stroke::new(1.4_f32, if t <= head { c } else { mix(line_c(), c, 0.35) }));
        }
        let marks = {
            let st = self.c.eng.st.lock();
            let k = &st.decks[i];
            [
                (k.start.filter(|s| *s > 0), green()),
                (k.end, red()),
                (k.xfade, acc2()),
                (Some(k.intro).filter(|s| *s > 0), amber()),
                (k.outro, amber()),
            ]
        };
        for (m, col) in marks {
            if let Some(m) = m {
                let x = x0 + (m as f64 / total) as f32 * ww;
                p.line_segment([pos2(x, r.min.y + 1.0), pos2(x, r.max.y - 1.0)], Stroke::new(1.0_f32, col));
            }
        }
        let hx = x0 + head * ww;
        p.line_segment([pos2(hx, r.min.y), pos2(hx, r.max.y)], Stroke::new(5.0_f32, a(c, 0.25)));
        p.line_segment([pos2(hx, r.min.y), pos2(hx, r.max.y)], Stroke::new(2.0_f32, Color32::WHITE));
        if d.track.as_ref().map(|t| !t.is_done()).unwrap_or(false) {
            p.text(r.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, if d.live { "streaming" } else { "reading" }, f(9.5), dim());
        }
        let rs = ui.interact(r, ui.id().with(("pos", i)), Sense::click_and_drag());
        if rs.clicked() || rs.dragged() {
            if let Some(q) = rs.interact_pointer_pos() {
                let t = ((q.x - x0) / ww).clamp(0.0, 1.0) as f64;
                let lim = d.track.as_ref().map(|t| t.len()).unwrap_or(0) as f64;
                self.c.eng.st.lock().decks[i].seek((t * total).min((lim - SR as f64 * 0.2).max(0.0)));
            }
        }
    }
    fn next_aux(&mut self, i: usize) {
        let q = {
            let mut l = self.c.lib.lock();
            if l.queue.first().map(|q| q.mic.is_none()).unwrap_or(false) {
                l.touch();
                Some(l.queue.remove(0))
            } else {
                None
            }
        };
        match q {
            Some(q) => {
                let was = self.s.decks[i].state == St::Playing;
                self.c.load_song(i, q.song, q.req);
                if was {
                    self.c.play(i, false);
                }
            }
            None => self.toast("The queue has no song to load", amber()),
        }
    }
    fn beat_match(&mut self, i: usize) {
        let ok = {
            let mut st = self.c.eng.st.lock();
            let (ob, or) = (st.decks[1 - i].bpm, st.decks[1 - i].rate());
            let d = &mut st.decks[i];
            if ob > 0.0 && d.bpm > 0.0 {
                let mut k = ob as f64 * or / d.bpm as f64;
                while k > 1.4 {
                    k /= 2.0;
                }
                while k < 0.7 {
                    k *= 2.0;
                }
                d.tempo = (((k - 1.0) * 100.0) as f32).clamp(-25.0, 25.0);
                true
            } else {
                false
            }
        };
        if ok {
            self.toast("Tempo matched", green());
        } else {
            self.toast("The beat is only known once both songs are loaded", amber());
        }
    }
    fn cue_menu(&mut self, ui: &mut Ui, rs: &Response, i: usize) {
        let pid = ui.id().with(("cue", i));
        if rs.clicked() {
            ui.memory_mut(|m| m.toggle_popup(pid));
        }
        let c = self.c.clone();
        popup_below_widget(ui, pid, rs, PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(190.0);
            ui.label(RichText::new("Set at current position").small().color(dim()));
            let (pos, id) = {
                let s = c.eng.st.lock();
                (s.decks[i].pos, s.decks[i].song)
            };
            let ms = (pos * 1000.0 / SR as f64) as u32;
            let fr = pos as usize;
            for (k, n) in ["Start", "Intro", "Outro", "Crossfade", "End"].iter().enumerate() {
                if ui.button(*n).clicked() {
                    {
                        let mut s = c.eng.st.lock();
                        let d = &mut s.decks[i];
                        match k {
                            0 => d.start = Some(fr),
                            1 => d.intro = fr,
                            2 => d.outro = Some(fr),
                            3 => d.xfade = Some(fr),
                            _ => d.end = Some(fr),
                        }
                    }
                    set_cue(&c, id, k, Some(ms));
                }
            }
            ui.separator();
            if ui.button("Clear all cue points").clicked() {
                for k in 0..5 {
                    set_cue(&c, id, k, None);
                }
                let mut s = c.eng.st.lock();
                let d = &mut s.decks[i];
                (d.start, d.intro, d.outro, d.xfade, d.end) = (None, 0, None, None, None);
            }
            if let Some(id) = id {
                let extra = c.lib.lock().song(id).map(|s| s.cue_extra.clone()).unwrap_or_default();
                if extra.len() < 10 && ui.button("Add named cue point here").clicked() {
                    if let Some(s) = c.lib.lock().song_mut(id) {
                        s.cue_extra.push((format!("Cue {}", extra.len() + 1), ms));
                    }
                }
                for (n, at) in extra {
                    if ui.button(format!("Go to {n}  ({})", tm(at as f64 / 1000.0))).clicked() {
                        c.eng.st.lock().decks[i].seek(at as f64 / 1000.0 * SR as f64);
                    }
                }
            }
        });
    }
}
fn set_cue(c: &crate::core::C, id: Option<Id>, k: usize, v: Option<u32>) {
    if let Some(id) = id {
        let mut l = c.lib.lock();
        if let Some(s) = l.song_mut(id) {
            let t: &mut Song = s;
            match k {
                0 => t.cue_start = v,
                1 => t.cue_intro = v,
                2 => t.cue_outro = v,
                3 => t.cue_xfade = v,
                _ => t.cue_end = v,
            }
        }
    }
}
