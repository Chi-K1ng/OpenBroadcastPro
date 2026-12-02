//! Encoders, relays, graph, scheduler, scripts, FTP, FM and event log windows.
use crate::app::*;
use crate::config::*;
use crate::core::*;
use crate::decks::m2;
use crate::encoder::Enc;
use crate::library::Id;
use crate::panels::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use std::cell::RefCell;
use std::sync::atomic::Ordering::*;
use std::sync::Arc;

fn tool(t: Rect, k: f32) -> Rect {
    Rect::from_min_size(t.min + vec2(4.0 + k * 29.0, 3.0), vec2(26.0, 26.0))
}

impl Studio {
    fn enc_sel(&mut self) -> Vec<Arc<Enc>> {
        let sel = self.list_state("enc").sel;
        self.c.enc.lock().iter().filter(|e| sel.contains(&e.cfg.lock().id)).cloned().collect()
    }
    fn enc_cmd(&mut self, k: u8) {
        let cur = self.enc_sel();
        let all: Vec<Arc<Enc>> = self.c.enc.lock().clone();
        match k {
            0 => {
                let name = self.c.cfg.lock().station.name.clone();
                self.dlg.encoder = Some((true, EncCfg { name, ..Default::default() }));
            }
            1 => {
                if let Some(e) = cur.first() {
                    let c = e.cfg.lock().clone();
                    self.dlg.encoder = Some((false, c));
                }
            }
            2 => {
                cur.iter().for_each(|e| e.stop());
                self.c.enc.lock().retain(|e| !cur.iter().any(|x| Arc::ptr_eq(x, e)));
                self.c.mark();
            }
            3 => cur.iter().for_each(|e| e.start(&self.c)),
            4 => cur.iter().for_each(|e| e.stop()),
            5 => all.iter().for_each(|e| e.start(&self.c)),
            _ => all.iter().for_each(|e| e.stop()),
        }
    }
    fn enc_menu(&mut self, ui: &mut Ui) {
        for (k, n) in ["New", "Config", "Delete", "Start", "Stop", "Start all", "Stop all"].iter().enumerate() {
            if k == 3 || k == 5 {
                ui.separator();
            }
            if mi(ui, n, "") {
                self.enc_cmd(k as u8);
            }
        }
    }
    pub fn encoders(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, _) = split(b, 32.0, 0.0);
        let all: Vec<Arc<Enc>> = self.c.enc.lock().clone();
        let mut x = t.min.x + 4.0;
        let mut at = |w: f32, gap: f32| {
            let r = Rect::from_min_size(pos2(x, t.min.y + 3.0), vec2(w, 26.0));
            x += w + 3.0 + gap;
            r
        };
        let mn = btn(ui, at(62.0, 6.0), "Menu ▾", 12.5, false, acc());
        let any = all.iter().any(|e| e.online.load(Relaxed));
        let mut cmd = None;
        for (k, i, c, tip, gap) in [
            (0u8, Ic::Plus, green(), "Add new encoder", 0.0),
            (1, Ic::Gear, acc(), "Configure currently selected encoder", 0.0),
            (2, Ic::Minus, red(), "Remove currently selected encoder", 6.0),
            (3, Ic::Play, green(), "Start currently selected encoder", 0.0),
            (4, Ic::Stop, red(), "Stop currently selected encoder", 6.0),
        ] {
            if ibtn(ui, at(26.0, gap), i, false, c, tip).clicked() {
                cmd = Some(k);
            }
        }
        if btn(ui, at(70.0, 0.0), "Start all", 12.5, false, green()).clicked() {
            cmd = Some(5);
        }
        if btn(ui, at(70.0, 0.0), "Stop all", 12.5, any, red()).clicked() {
            cmd = Some(6);
        }
        self.drop_menu(ui, &mn, "encmenu", |s, ui| s.enc_menu(ui));
        if let Some(k) = cmd {
            self.enc_cmd(k);
        }
        let rows: Vec<(Id, Vec<String>, Color32)> = all
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let c = e.cfg.lock().clone();
                let st = e.status.lock().clone();
                let on = e.online.load(Relaxed);
                let up = e.since.lock().map(|s| s.elapsed().as_secs()).unwrap_or(0);
                let k = e.detail.lock().clone();
                let d = if on {
                    format!("{}  -  {}  {:.1} MB", c.describe(), m2(up as f64), e.bytes.load(Relaxed) as f64 / 1e6)
                } else if k.is_empty() {
                    c.describe()
                } else {
                    format!("{}  -  {k}", c.describe())
                };
                let col = if on { green() } else if e.running.load(Relaxed) { amber() } else { text_c() };
                (c.id, vec![(i + 1).to_string(), c.format(), st, d], col)
            })
            .collect();
        let mk = |i: usize| {
            let mut r = Row::new(rows[i].0, 0, rows[i].1.clone());
            r.color = Some(rows[i].2);
            r
        };
        let mut st = self.list_state("enc");
        let o = {
            let me = RefCell::new(&mut *self);
            list(ui, m, "enc", &[("#", 30.0, true), ("Format", 190.0, false), ("Status", 78.0, false), ("Description", 0.0, false)], rows.len(), &mut st, &mk, false, &mut |ui| me.borrow_mut().enc_menu(ui))
        };
        self.after_list("enc", st, &o);
        if o.dbl.is_some() {
            self.enc_cmd(1);
        }
        if rows.is_empty() {
            ui.painter().text(m.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, "Press + to stream to a server or record the show", f(12.5), dim());
        }
    }
    pub fn relays(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, _) = split(b, 32.0, 0.0);
        let cf = self.c.cfg.lock().relays.clone();
        let stats = self.c.relays.lock().clone();
        let sel = self.list_state("relays").sel;
        let first = (0..cf.len()).find(|i| sel.contains(&(*i as Id + 1)));
        if ibtn(ui, tool(t, 0.0), Ic::Plus, false, green(), "Add new relay").clicked() {
            self.dlg.relay = Some((None, RelayCfg { kind: RelayKind::Icecast, host: "localhost".into(), port: 8000, sid: 1, mount: "/live".into(), alias: String::new(), graph: true }));
        }
        if ibtn(ui, tool(t, 1.0), Ic::Minus, false, red(), "Delete selected relay").clicked() {
            if let Some(i) = first {
                self.c.cfg.lock().relays.remove(i);
                self.c.mark();
            }
        }
        if ibtn(ui, tool(t, 2.0), Ic::Gear, false, acc(), "Configure selected relay").clicked() {
            if let Some(i) = first {
                self.dlg.relay = Some((Some(i), cf[i].clone()));
            }
        }
        let mk = |i: usize| {
            let c = &cf[i];
            let s = stats.get(i).cloned().unwrap_or_default();
            let who = if c.alias.is_empty() { &c.host } else { &c.alias };
            let v = if !s.online { "Offline".into() } else if s.max == 0 { format!("{}", s.listeners) } else { format!("{}/{}", s.listeners, s.max) };
            let mut r = Row::new(i as Id + 1, 0, vec![(i + 1).to_string(), if s.server.is_empty() { "Waiting...".into() } else { s.server.clone() }, s.format.clone(), v, format!("{who}:{}  {}", c.port, s.detail)]);
            r.color = Some(if s.online { green() } else { dim() });
            r
        };
        let mut st = self.list_state("relays");
        let o = list(ui, m, "relays", &[("#", 30.0, true), ("Server", 96.0, false), ("Format", 90.0, false), ("Viewers", 74.0, false), ("Details", 0.0, false)], cf.len(), &mut st, &mk, false, &mut |_| {});
        self.after_list("relays", st, &o);
        if let Some(i) = o.dbl {
            self.dlg.relay = Some((Some(i as usize - 1), cf[i as usize - 1].clone()));
        }
    }
    pub fn graph(&mut self, ui: &mut Ui, b: Rect) {
        let p = ui.painter();
        let r = b.shrink(6.0);
        well(p, r);
        let g = Rect::from_min_max(r.min + vec2(34.0, 26.0), r.max - vec2(14.0, 22.0));
        let l = self.c.listeners.lock().clone();
        let max = l.iter().map(|x| x.1).max().unwrap_or(0).max(4) as f32;
        let top = (max * 1.15 / 4.0).ceil() * 4.0;
        for k in 0..=4 {
            let y = g.max.y - g.height() * k as f32 / 4.0;
            p.line_segment([pos2(g.min.x, y), pos2(g.max.x, y)], Stroke::new(1.0_f32, a(line_c(), 0.7)));
            p.text(pos2(g.min.x - 5.0, y), Align2::RIGHT_CENTER, format!("{}", (top * k as f32 / 4.0).round()), f(10.0), dim());
        }
        let now = chrono::Local::now();
        for k in 0..=3 {
            let x = g.min.x + g.width() * k as f32 / 3.0;
            let t = now - chrono::Duration::minutes(60 - 20 * k as i64);
            p.text(pos2(x, g.max.y + 4.0), Align2::CENTER_TOP, t.format("%H:%M").to_string(), f(10.0), dim());
        }
        let t1 = now.timestamp();
        let pts: Vec<Pos2> = l.iter().filter(|x| t1 - x.0 <= 3600).map(|x| pos2(g.max.x - (t1 - x.0) as f32 / 3600.0 * g.width(), g.max.y - x.1 as f32 / top * g.height())).collect();
        for w in pts.windows(2) {
            let mut m = Mesh::default();
            for (q, k) in [(w[0], 0.35), (w[1], 0.35), (pos2(w[1].x, g.max.y), 0.02), (pos2(w[0].x, g.max.y), 0.02)] {
                m.colored_vertex(q, a(acc(), k));
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            p.add(m);
        }
        if pts.len() > 1 {
            p.add(Shape::line(pts, Stroke::new(1.8_f32, acc())));
        }
        let (v, k) = self.c.viewers();
        p.text(r.min + vec2(10.0, 7.0), Align2::LEFT_TOP, format!("Current: {v}"), f(12.0), acc());
        p.text(r.min + vec2(100.0, 7.0), Align2::LEFT_TOP, format!("Peak: {k}"), f(12.0), acc2());
        if self.c.cfg.lock().relays.is_empty() {
            p.text(g.center() + vec2(0.0, g.height() / 8.0), Align2::CENTER_CENTER, "No relays set up", f(11.5), dim());
        }
    }
    pub fn scheduler(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, _) = split(b, 32.0, 0.0);
        let ev = self.c.cfg.lock().events.clone();
        let sel = self.list_state("events").sel;
        let first = ev.iter().position(|e| sel.contains(&e.id));
        if ibtn(ui, tool(t, 0.0), Ic::Plus, false, green(), "Add new scheduled event").clicked() {
            self.dlg.new_event();
        }
        if ibtn(ui, tool(t, 1.0), Ic::Minus, false, red(), "Delete selected event").clicked() {
            self.c.cfg.lock().events.retain(|e| !sel.contains(&e.id));
            self.c.mark();
        }
        if ibtn(ui, tool(t, 2.3), Ic::Edit, false, acc(), "Edit selected event").clicked() {
            if let Some(i) = first {
                self.dlg.edit_event(&ev[i]);
            }
        }
        for (k, ic, d, tip) in [(3.6, Ic::Up, -1i32, "Move item up"), (4.6, Ic::Down, 1, "Move item down")] {
            if ibtn(ui, tool(t, k), ic, false, acc(), tip).clicked() {
                if let Some(i) = first {
                    let j = i as i32 + d;
                    if j >= 0 && (j as usize) < ev.len() {
                        self.c.cfg.lock().events.swap(i, j as usize);
                        self.c.mark();
                    }
                }
            }
        }
        let rn = Rect::from_min_size(t.min + vec2(4.0 + 5.9 * 29.0, 3.0), vec2(74.0, 26.0));
        if btn(ui, rn, "Run now", 12.5, false, acc2()).clicked() {
            if let Some(i) = first {
                let (c, e) = (self.c.clone(), ev[i].clone());
                std::thread::spawn(move || c.run_event(&e));
            }
        }
        let mk = |i: usize| {
            let e = &ev[i];
            let t: Vec<String> = e.times.iter().map(|t| if t.recurring { format!("{} {}", DAYS[t.day.min(10)], t.time) } else { format!("{} {}", t.date, t.time) }).collect();
            Row::new(e.id, 0, vec![(i + 1).to_string(), e.name.clone(), e.action.label().into(), t.join(", ")])
        };
        let mut st = self.list_state("events");
        let o = list(ui, m, "events", &[("#", 30.0, true), ("Name", 140.0, false), ("Action", 86.0, false), ("Information", 0.0, false)], ev.len(), &mut st, &mk, false, &mut |_| {});
        self.after_list("events", st, &o);
        if let Some(e) = o.dbl.and_then(|i| ev.iter().find(|e| e.id == i)) {
            self.dlg.edit_event(e);
        }
    }
    pub fn pal(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, _) = split(b, 32.0, 0.0);
        let l: Vec<Arc<crate::pal::Script>> = self.c.scripts.lock().clone();
        let sel = self.list_state("pal").sel;
        let cur: Vec<Arc<crate::pal::Script>> = l.iter().enumerate().filter(|(i, _)| sel.contains(&(*i as Id + 1))).map(|x| x.1.clone()).collect();
        if ibtn(ui, tool(t, 0.0), Ic::Plus, false, green(), "Add new PAL script").clicked() {
            let dir = self.c.dir.join("scripts");
            if let Some(p) = rfd::FileDialog::new().set_directory(dir).add_filter("PAL scripts", &["pal"]).pick_file() {
                self.c.scripts.lock().push(crate::pal::Script::new(&p.to_string_lossy(), false));
                self.c.mark();
            }
        }
        if ibtn(ui, tool(t, 1.0), Ic::Minus, false, red(), "Delete selected PAL Script").clicked() {
            cur.iter().for_each(|s| s.stop());
            self.c.scripts.lock().retain(|s| !cur.iter().any(|c| Arc::ptr_eq(c, s)));
            self.c.mark();
        }
        if ibtn(ui, tool(t, 2.0), Ic::Gear, false, acc(), "Start this script with the studio (on/off)").clicked() {
            cur.iter().for_each(|s| s.auto.store(!s.auto.load(Relaxed), Relaxed));
            self.c.mark();
        }
        if ibtn(ui, tool(t, 3.0), Ic::Edit, false, acc(), "Edit selected PAL Script (or write a new one)").clicked() {
            let s = match cur.first() {
                Some(s) => s.clone(),
                None => {
                    let p = self.c.dir.join("scripts").join(format!("Script {}.pal", chrono::Local::now().format("%H%M%S")));
                    let _ = std::fs::write(&p, "// New script\n\n");
                    let s = crate::pal::Script::new(&p.to_string_lossy(), false);
                    self.c.scripts.lock().push(s.clone());
                    s
                }
            };
            self.dlg.open_script(s);
        }
        if ibtn(ui, tool(t, 4.3), Ic::Play, false, green(), "Start selected PAL Script").clicked() {
            cur.iter().for_each(|s| s.start(&self.c));
        }
        if ibtn(ui, tool(t, 5.3), Ic::Pause, false, amber(), "Pause selected PAL Script").clicked() {
            cur.iter().for_each(|s| s.paused.store(!s.paused.load(Relaxed), Relaxed));
        }
        if ibtn(ui, tool(t, 6.3), Ic::Stop, false, red(), "Stop selected PAL Script").clicked() {
            cur.iter().for_each(|s| s.stop());
        }
        let mk = |i: usize| {
            let s = &l[i];
            let file = s.file.lock().clone();
            let name = std::path::Path::new(&file).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let st = s.status.lock().clone();
            let col = if s.running.load(Relaxed) { green() } else if st == "Error" { red() } else { text_c() };
            let mut r = Row::new(i as Id + 1, 0, vec![(i + 1).to_string(), name, if s.auto.load(Relaxed) { "Yes" } else { "No" }.into(), st]);
            r.color = Some(col);
            r
        };
        let mut st = self.list_state("pal");
        let o = list(ui, m, "pal", &[("#", 30.0, true), ("Script file", 0.0, false), ("Auto", 44.0, false), ("Status", 190.0, false)], l.len(), &mut st, &mk, false, &mut |_| {});
        self.after_list("pal", st, &o);
        if let Some(s) = o.dbl.and_then(|i| l.get(i as usize - 1)) {
            self.dlg.open_script(s.clone());
        }
    }
    pub fn ftp(&mut self, ui: &mut Ui, b: Rect) {
        let (t, m, s) = split(b, 30.0, 22.0);
        for (k, n) in ["FTP Log", "FTP Queue"].iter().enumerate() {
            if btn(ui, Rect::from_min_size(t.min + vec2(4.0 + k as f32 * 84.0, 3.0), vec2(80.0, 24.0)), n, 12.5, self.ftp_tab == k, acc()).clicked() {
                self.ftp_tab = k;
            }
        }
        if btn(ui, Rect::from_min_size(pos2((t.max.x - 84.0).max(t.min.x + 174.0), t.min.y + 3.0), vec2(80.0, 24.0)), if self.ftp_tab == 0 { "Clear log" } else { "Clear queue" }, 12.0, false, red()).clicked() {
            if self.ftp_tab == 0 {
                self.c.ftp_log.lock().clear();
            } else {
                self.c.ftp_queue.lock().clear();
            }
        }
        let rows: Vec<String> = if self.ftp_tab == 0 { self.c.ftp_log.lock().iter().rev().cloned().collect() } else { self.c.ftp_queue.lock().iter().map(|q| q.1.clone()).collect() };
        let mk = |i: usize| Row::new(i as Id + 1, 0, vec![rows[i].clone()]);
        let mut st = ListState::default();
        list(ui, m, "ftp", &[(if self.ftp_tab == 0 { "Log" } else { "File" }, 0.0, false)], rows.len(), &mut st, &mk, false, &mut |_| {});
        let q = self.c.ftp_queue.lock().len();
        let h = self.c.cfg.lock().web.ftp_host.clone();
        self.status(ui, s, if h.is_empty() { "No FTP server is set up" } else { &h }, &if q > 0 { format!("{q} to send") } else { "Idle".into() });
    }
    pub fn fm(&mut self, ui: &mut Ui, b: Rect) {
        let l = Lay::new(b, 338.0, 182.0);
        let p = ui.painter().clone();
        let mut c = self.c.cfg.lock().fm.clone();
        if led_btn(ui, l.r(10.0, 6.0, 80.0, 26.0), "Power", 12.5 * l.k, c.power, red()).clicked() {
            c.power = !c.power;
        }
        if led_btn(ui, l.r(96.0, 6.0, 76.0, 26.0), "RDS", 12.5 * l.k, c.rds, green()).clicked() {
            c.rds = !c.rds;
        }
        if led_btn(ui, l.r(178.0, 6.0, 62.0, 26.0), "TA", 12.5 * l.k, c.ta, amber()).clicked() {
            c.ta = !c.ta;
        }
        if btn(ui, l.r(250.0, 6.0, 80.0, 26.0), "Config", 12.5 * l.k, false, acc()).clicked() {
            self.dlg.message = Some("Transmitter control needs an FM card, which this version does not drive. The frequency and the RDS text are kept here for your own use.".into());
        }
        let r = l.r(9.0, 38.0, 320.0, 38.0);
        lcd(&p, r);
        let fx = |fq: f32| r.min.x + 8.0 + (fq - 86.0) / 22.75 * (r.width() - 16.0);
        for k in 0..=45 {
            let fq = 86.0 + k as f32 * 0.5;
            let big = k % 4 == 0;
            p.line_segment([pos2(fx(fq), r.max.y - 4.0), pos2(fx(fq), r.max.y - if big { 14.0 } else { 9.0 })], Stroke::new(1.0_f32, a(acc(), 0.6)));
            if big {
                p.text(pos2(fx(fq), r.min.y + 4.0), Align2::CENTER_TOP, format!("{fq:.0}"), l.f(10.0), acc());
            }
        }
        p.line_segment([pos2(fx(c.freq), r.min.y + 2.0), pos2(fx(c.freq), r.max.y - 2.0)], Stroke::new(2.5_f32, acc2()));
        let rs = ui.interact(r, ui.id().with("fmdial"), Sense::click_and_drag());
        if let Some(q) = rs.interact_pointer_pos() {
            c.freq = 86.0 + (q.x - r.min.x - 8.0) / (r.width() - 16.0) * 22.75;
        }
        for (x, i, d, tip) in [(76.0, Ic::Prev, -1.0, "Down 1 MHz"), (98.0, Ic::Left, -0.05, "Down 50 kHz"), (222.0, Ic::Right, 0.05, "Up 50 kHz"), (244.0, Ic::Next, 1.0f32, "Up 1 MHz")] {
            if ibtn(ui, l.c(x, 84.0, 20.0, 21.0), i, false, acc(), tip).clicked() {
                c.freq += d;
            }
        }
        c.freq = ((c.freq * 20.0).round() / 20.0).clamp(86.0, 108.75);
        let r = l.r(122.0, 80.0, 96.0, 28.0);
        lcd(&p, r);
        p.text(r.center(), Align2::CENTER_CENTER, format!("{:.3}", c.freq), l.f(19.0), acc());
        p.text(l.p(10.0, 114.0), Align2::LEFT_TOP, "RDS Radio Text", l.f(11.0), dim());
        ui.put(l.r(222.0, 110.0, 110.0, 18.0), Checkbox::new(&mut c.auto, RichText::new("Auto update").size(11.0 * l.k)));
        if c.auto {
            if let Some(s) = self.c.on_air() {
                c.text = s.combine();
            }
        }
        ui.put(l.r(9.0, 130.0, 262.0, 22.0), TextEdit::singleline(&mut c.text).font(l.f(12.0)));
        if btn(ui, l.r(278.0, 129.0, 52.0, 24.0), "Send", 12.5 * l.k, false, acc()).clicked() {
            self.toast("No FM card is connected", amber());
        }
        p.line_segment([l.p(9.0, 158.0), l.p(329.0, 158.0)], Stroke::new(1.0_f32, line_c()));
        p.text(l.p(10.0, 162.0), Align2::LEFT_TOP, "No FM card connected", l.f(11.0), amber());
        p.text(l.p(329.0, 162.0), Align2::RIGHT_TOP, "-:-     -:-     -:-", l.f(11.0), dim());
        self.c.cfg.lock().fm = c;
    }
    pub fn event_log(&mut self, ui: &mut Ui, b: Rect) {
        let g: Vec<LogLine> = self.c.log.lock().iter().rev().cloned().collect();
        let mk = |i: usize| {
            let e = &g[i];
            let mut r = Row::new(i as Id + 1, 0, vec![e.at.format("%H:%M:%S").to_string(), e.cat.clone(), e.kind.into(), e.msg.clone()]);
            r.color = match e.kind {
                "error" => Some(red()),
                "warning" => Some(amber()),
                _ => None,
            };
            r
        };
        let mut st = ListState::default();
        list(ui, b.shrink(2.0), "log", &[("Time", 66.0, false), ("Category", 96.0, false), ("Type", 64.0, false), ("Message", 0.0, false)], g.len(), &mut st, &mk, false, &mut |ui| {
            if mi(ui, "Clear", "") {
                self.c.log.lock().clear();
            }
        });
    }
}
