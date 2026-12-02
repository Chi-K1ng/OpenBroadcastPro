//! Dialog state, shared dialog pieces, and the configuration window.
use crate::app::*;
use crate::config::*;
use crate::core::*;
use crate::dsp::*;
use crate::library::Id;
use crate::library::*;
use crate::panels::mi;
use crate::theme::*;
use egui::*;
use std::sync::atomic::Ordering::*;
use std::sync::Arc;

#[derive(Clone)]
pub enum Do {
    ResetBalance,
    Verify,
    ClearHistory,
    LoadTags,
    SaveTags,
    Delete(Vec<Id>, bool),
    DeleteCat(Id),
}
#[derive(Clone)]
pub enum Ask {
    SaveLayout,
}
#[derive(Default)]
pub struct Search {
    pub text: String,
    pub field: usize,
    pub rev: String,
    pub hits: Vec<Id>,
    pub sel: crate::widgets::ListState,
    pub started: bool,
}
pub struct SongEdit {
    pub s: Song,
    pub tab: usize,
    pub own_fade: bool,
}
pub struct Apply {
    pub ids: Vec<Id>,
    pub kind: Option<char>,
    pub weight: Option<f32>,
    pub genre: Option<String>,
    pub overlay: Option<bool>,
    pub cat: Option<Id>,
}
impl Apply {
    pub fn new(ids: Vec<Id>) -> Apply {
        Apply { ids, kind: None, weight: None, genre: None, overlay: None, cat: None }
    }
}
pub struct EventEdit {
    pub e: crate::config::Event,
    pub time: String,
    pub date: String,
    pub day: usize,
    pub recurring: bool,
    pub kind: usize,
    pub text: [String; 3],
    pub enc: bool,
}
pub struct ScriptEdit {
    pub s: Arc<crate::pal::Script>,
    pub text: String,
    pub msg: String,
}
#[derive(Default)]
pub struct Dialogs {
    pub config: Option<usize>,
    pub cfg: Option<Config>,
    pub song: Option<SongEdit>,
    pub search: Option<Search>,
    pub url: Option<(String, Dest)>,
    pub mic: Option<(u32, u32, u32)>,
    pub encoder: Option<(bool, EncCfg)>,
    pub relay: Option<(Option<usize>, RelayCfg)>,
    pub event: Option<EventEdit>,
    pub script: Option<ScriptEdit>,
    pub eq: Option<usize>,
    pub eq_tab: usize,
    pub confirm: Option<(String, Do)>,
    pub ask: Option<(String, String, Ask)>,
    pub message: Option<String>,
    pub apply: Option<Apply>,
    pub reports: Option<(usize, usize)>,
    pub help: Option<usize>,
    pub about: bool,
    pub float_tree: bool,
    pub target: bool,
    devs: Option<(Vec<String>, Vec<String>)>,
}
impl Dialogs {
    pub fn open_config(&mut self, c: &C, tab: usize) {
        c.keep_sound();
        if self.cfg.is_none() {
            self.cfg = Some(c.cfg.lock().clone());
        }
        self.config = Some(tab);
        self.devs = None;
    }
    pub fn open_song(&mut self, c: &C, id: Id) {
        if let Some(s) = c.lib.lock().song(id) {
            self.song = Some(SongEdit { own_fade: s.fade.is_some(), s: s.clone(), tab: 0 });
        }
    }
    pub fn open_eq(&mut self, i: usize) {
        self.eq = Some(i);
        self.eq_tab = 0;
    }
    pub fn open_reports(&mut self) {
        self.reports = Some((0, 1));
    }
    pub fn open_script(&mut self, s: Arc<crate::pal::Script>) {
        let f = s.file.lock().clone();
        let text = std::fs::read_to_string(f).unwrap_or_default();
        self.script = Some(ScriptEdit { s, text, msg: String::new() });
    }
    pub fn confirm(&mut self, t: &str, d: Do) {
        self.confirm = Some((t.into(), d));
    }
    pub fn ask(&mut self, t: &str, v: &str, a: Ask) {
        self.ask = Some((t.into(), v.into(), a));
    }
    pub fn new_event(&mut self) {
        let n = chrono::Local::now();
        self.event = Some(EventEdit {
            e: crate::config::Event { id: n.timestamp_millis() as u64, name: "New event".into(), times: vec![], action: Action::Queue(String::new()), last: String::new() },
            time: n.format("%H:%M:00").to_string(),
            date: n.format("%Y-%m-%d").to_string(),
            day: 0,
            recurring: true,
            kind: 1,
            text: Default::default(),
            enc: true,
        });
    }
    pub fn edit_event(&mut self, e: &crate::config::Event) {
        self.new_event();
        if let Some(x) = &mut self.event {
            x.e = e.clone();
            let (k, t) = match &e.action {
                Action::Clockwheel(s) => (0, s.clone()),
                Action::Queue(s) => (1, s.clone()),
                Action::Script(s) => (2, s.clone()),
                Action::Encoders(b) => {
                    x.enc = *b;
                    (3, String::new())
                }
            };
            x.kind = k;
            if k < 3 {
                x.text[k] = t;
            }
        }
    }
}

// ---- Pieces ------------------------------------------------------------------------------
pub fn row(ui: &mut Ui, t: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(150.0, 20.0), Label::new(RichText::new(t).color(dim())));
        add(ui);
    });
}
pub fn txt(ui: &mut Ui, t: &str, v: &mut String) {
    row(ui, t, |ui| {
        ui.add(TextEdit::singleline(v).desired_width(300.0));
    });
}
pub fn num<N: emath::Numeric>(ui: &mut Ui, v: &mut N, lo: N, hi: N) {
    ui.add(DragValue::new(v).range(lo..=hi));
}
pub fn combo<T: PartialEq + Copy>(ui: &mut Ui, id: &str, v: &mut T, items: &[(T, &str)]) {
    let cur = items.iter().find(|i| i.0 == *v).map(|i| i.1).unwrap_or("");
    ComboBox::from_id_salt(id).selected_text(cur).width(190.0).show_ui(ui, |ui| {
        for (k, n) in items {
            ui.selectable_value(v, *k, *n);
        }
    });
}
pub fn head(ui: &mut Ui, t: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(t).size(15.0).color(acc()));
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment([r.left_top(), pos2(r.left() + r.width().min(460.0), r.top())], Stroke::new(1.0_f32, a(acc(), 0.3)));
    ui.add_space(4.0);
}
pub fn note(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).small().color(dim()));
}
pub fn win(t: &str, w: f32) -> Window<'static> {
    Window::new(RichText::new(t).size(15.0).color(acc())).collapsible(false).resizable(true).default_width(w).pivot(Align2::CENTER_CENTER)
}
fn fade_ui(ui: &mut Ui, id: &str, t: &str, v: &mut FadeCfg) {
    ui.checkbox(&mut v.on, RichText::new(t).strong());
    ui.add_enabled_ui(v.on, |ui| {
        for k in 0..3 {
            ui.horizontal(|ui| {
                ui.add_sized(vec2(48.0, 20.0), Label::new(RichText::new(["Curve", "Time", "Level"][k]).color(dim())));
                match k {
                    0 => combo(ui, id, &mut v.curve, &CURVES),
                    1 => {
                        ui.add(Slider::new(&mut v.ms, 0..=10000).suffix(" ms"));
                    }
                    _ => {
                        ui.add(Slider::new(&mut v.level, 0.0..=100.0).suffix(" %").fixed_decimals(0));
                    }
                }
            });
        }
    });
}
/// How the two songs overlap, drawn from the settings.
fn xgraph(ui: &mut Ui, x: &XFadeCfg) {
    let (r, _) = ui.allocate_exact_size(vec2(420.0, 110.0), Sense::hover());
    let p = ui.painter();
    well(p, r);
    let over = match x.mode {
        XMode::Disabled => 0.0,
        XMode::Fixed => x.fixed_ms as f32,
        XMode::Auto => (x.min_ms + x.max_ms) as f32 / 2.0,
    };
    let span = (over + 6000.0).max(8000.0);
    let out_end = (span + over) / 2.0;
    let in_at = out_end - over;
    let sx = |ms: f32| r.min.x + ms / span * r.width();
    let sy = |v: f32| r.max.y - 6.0 - v / 100.0 * (r.height() - 14.0);
    let (mut o, mut n) = (vec![], vec![]);
    for k in 0..=100 {
        let ms = span * k as f32 / 100.0;
        if ms <= out_end {
            let v = if x.fade_out.on && ms > in_at && over > 0.0 { curve_pct(x.fade_out.curve, (ms - in_at) / (x.fade_out.ms as f32).min(over).max(1.0), false, x.fade_out.level) } else { 100.0 };
            o.push(pos2(sx(ms), sy(v)));
        }
        if ms >= in_at {
            let v = if x.fade_in.on && over > 0.0 { curve_pct(x.fade_in.curve, (ms - in_at) / x.fade_in.ms.max(1) as f32, true, x.fade_in.level) } else { 100.0 };
            n.push(pos2(sx(ms), sy(v)));
        }
    }
    p.add(Shape::line(o, Stroke::new(2.0_f32, green())));
    p.add(Shape::line(n, Stroke::new(2.0_f32, acc())));
    p.text(r.left_bottom() + vec2(8.0, -8.0), Align2::LEFT_BOTTOM, "ending song", f(11.0), green());
    p.text(r.right_bottom() + vec2(-8.0, -8.0), Align2::RIGHT_BOTTOM, "next song", f(11.0), acc());
}
pub fn xfade_ui(ui: &mut Ui, id: &str, x: &mut XFadeCfg) {
    ui.columns(2, |c| {
        fade_ui(&mut c[0], &format!("{id}o"), "Enable fade out", &mut x.fade_out);
        fade_ui(&mut c[1], &format!("{id}i"), "Enable fade in", &mut x.fade_in);
    });
    ui.add_space(6.0);
    row(ui, "Cross-fade", |ui| combo(ui, &format!("{id}x"), &mut x.mode, &XMODES));
    match x.mode {
        XMode::Fixed => row(ui, "Overlap before the end", |ui| {
            ui.add(Slider::new(&mut x.fixed_ms, 0..=8000).suffix(" ms"));
        }),
        XMode::Auto => {
            row(ui, "Trigger at", |ui| {
                ui.add(Slider::new(&mut x.trigger_db, -60.0..=-1.0).suffix(" dB").fixed_decimals(0));
            });
            row(ui, "Min. fade time", |ui| {
                num(ui, &mut x.min_ms, 0, 10000);
                ui.label("ms");
            });
            row(ui, "Max. fade time", |ui| {
                num(ui, &mut x.max_ms, 0, 10000);
                ui.label("ms");
            });
        }
        _ => {}
    }
    xgraph(ui, x);
}
/// The editor for clockwheels and "add to queue" lists.
pub fn wheel(ui: &mut Ui, c: &C, t: &mut String, more: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Category", |ui| {
            let mut names: Vec<String> = c.lib.lock().cats.iter().map(|c| c.name.clone()).collect();
            names.extend(CONTENT.iter().map(|x| format!("{} (All)", x.1)));
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for n in names {
                    ui.menu_button(&n, |ui| {
                        for (_, k, d) in SELS {
                            if mi(ui, d, k) {
                                t.push_str(&format!("Cat['{n}'].QueueBottom({k}, EnforceRules);\n"));
                            }
                        }
                    });
                }
            });
        });
        if ui.button("Directory").clicked() {
            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                t.push_str(&format!("Dir['{}'].QueueBottom(smRandom, EnforceRules);\n", d.display()));
            }
        }
        if more {
            if ui.button("Playlist").clicked() {
                if let Some(d) = rfd::FileDialog::new().add_filter("Playlists", &["m3u", "m3u8", "pls"]).pick_file() {
                    t.push_str(&format!("Queue.AddList('{}', ipBottom);\n", d.display()));
                }
            }
            if ui.button("File").clicked() {
                if let Some(d) = rfd::FileDialog::new().add_filter("Audio", &AUDIO_EXT).pick_file() {
                    t.push_str(&format!("Queue.AddFile('{}', ipTop);\n", d.display()));
                }
            }
            if ui.button("URL").clicked() {
                t.push_str("Queue.AddURL('http://', ipTop);\n");
            }
        }
        if ui.button("Request").clicked() {
            t.push_str("Req.QueueBottom;\n");
        }
        if ui.button("Clear").clicked() {
            t.clear();
        }
        if ui.button("Load").clicked() {
            if let Some(p) = rfd::FileDialog::new().set_directory(c.dir.join("scripts")).add_filter("Category rotation scripts", &["cwf", "txt"]).pick_file() {
                *t = std::fs::read_to_string(p).unwrap_or_default();
            }
        }
        if ui.button("Save").clicked() {
            if let Some(p) = rfd::FileDialog::new().set_directory(c.dir.join("scripts")).set_file_name("Rotation.cwf").save_file() {
                let _ = std::fs::write(p, &*t);
            }
        }
    });
    ui.add(TextEdit::multiline(t).code_editor().desired_width(f32::INFINITY).desired_rows(8));
}
pub fn eq_ui(ui: &mut Ui, e: &mut EqSet, id: &str) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut e.on, "Enable EQ");
        ComboBox::from_id_salt(id).selected_text("Presets").show_ui(ui, |ui| {
            for (n, v) in EQ_PRESETS {
                if ui.selectable_label(false, n).clicked() {
                    e.db = v;
                    e.on = true;
                }
            }
        });
    });
    ui.horizontal(|ui| {
        for i in 0..10 {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(36.0, 150.0), Sense::hover());
                vfader(ui, r, &format!("{id}{i}"), &mut e.db[i], -12.0, 12.0, 0.0, if e.on { green() } else { dim() });
                ui.add_sized(vec2(36.0, 14.0), Label::new(RichText::new(format!("{:+.1}", e.db[i])).size(10.5)));
                ui.add_sized(vec2(36.0, 14.0), Label::new(RichText::new(EQ_NAMES[i]).size(10.5).color(dim())));
            });
        }
    });
}
pub fn agc_ui(ui: &mut Ui, g: &mut AgcSet, id: &str) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut g.on, RichText::new("Processing on").strong());
        ComboBox::from_id_salt((id, "agc")).selected_text("Presets").show_ui(ui, |ui| {
            for (n, v) in agc_presets() {
                if ui.selectable_label(false, n).clicked() {
                    *g = v;
                }
            }
        });
    });
    ui.add_enabled_ui(g.on, |ui| {
        let s = |ui: &mut Ui, t: &str, v: &mut f32, lo: f32, hi: f32, u: &str| {
            row(ui, t, |ui| {
                ui.add(Slider::new(v, lo..=hi).suffix(u).fixed_decimals(1));
            });
        };
        ui.checkbox(&mut g.agc_on, "Gated level control");
        s(ui, "Gate level", &mut g.gate, -60.0, 0.0, " dB");
        s(ui, "Max gain", &mut g.max_gain, 0.0, 30.0, " dB");
        ui.checkbox(&mut g.wide_on, "Stereo expander");
        s(ui, "Level", &mut g.wide, 0.0, 100.0, " %");
        s(ui, "Threshold", &mut g.wide_thr, -60.0, 0.0, " dB");
        ui.checkbox(&mut g.bass_on, "Bass EQ");
        s(ui, "Frequency", &mut g.bass_freq, 30.0, 200.0, " Hz");
        s(ui, "Gain", &mut g.bass_gain, 0.0, 12.0, " dB");
        ui.checkbox(&mut g.db_on, "Dual-band processor");
        s(ui, "Drive", &mut g.drive, 0.0, 18.0, " dB");
        s(ui, "Compressor threshold", &mut g.thr, -40.0, 0.0, " dB");
        s(ui, "Compressor ratio", &mut g.ratio, 1.0, 20.0, " :1");
        s(ui, "Limiter, low band", &mut g.lim_lo, -20.0, 0.0, " dB");
        s(ui, "Limiter, high band", &mut g.lim_hi, -20.0, 0.0, " dB");
        ui.checkbox(&mut g.clip_on, "Clipper");
        s(ui, "Clipper level", &mut g.clip, -6.0, 0.0, " dB");
        s(ui, "Output level", &mut g.out, 0.0, 150.0, " %");
    });
}

/// A theme drawn in its own colours: a little desk with its name, a sample and its lights.
fn theme_card(ui: &mut Ui, t: &crate::theme::Theme, on: bool) -> Response {
    let (r, rs) = ui.allocate_exact_size(vec2(ui.available_width().min(440.0), 54.0), Sense::click());
    let p = ui.painter();
    let rd = t.radius as f32 + 2.0;
    p.rect_filled(r, rd, t.bg);
    let inner = r.shrink(6.0);
    let face = Rect::from_min_max(inner.min, pos2(inner.min.x + 120.0, inner.max.y));
    p.rect_filled(face, rd, t.panel);
    p.rect_stroke(face, rd, Stroke::new(1.0_f32, t.line), StrokeKind::Inside);
    for (k, col) in [t.acc, t.acc2, t.green, t.amber, t.red].into_iter().enumerate() {
        p.circle_filled(pos2(face.min.x + 14.0 + k as f32 * 22.0, face.center().y), 6.0, col);
    }
    let x = face.max.x + 12.0;
    p.text(pos2(x, inner.min.y + 1.0), Align2::LEFT_TOP, t.name, f(15.0), t.text);
    p.text(pos2(x, inner.max.y - 1.0), Align2::LEFT_BOTTOM, t.about, f(11.5), t.dim);
    let edge = if on { t.acc } else if rs.hovered() { a(t.acc, 0.6) } else { t.line };
    p.rect_stroke(r, rd, Stroke::new(if on { 2.0_f32 } else { 1.0_f32 }, edge), StrokeKind::Inside);
    if on {
        p.text(pos2(r.max.x - 10.0, r.center().y), Align2::RIGHT_CENTER, "✔", f(16.0), t.acc);
    }
    rs.on_hover_cursor(CursorIcon::PointingHand)
}

pub const CFG: [&str; 11] = ["General", "Station", "Playlist Rules", "Rotation", "Request Policy", "Cross-fading", "Audio Devices", "Processing", "Gap Killer", "Web Output", "Themes"];

impl Studio {
    pub fn show_dialogs(&mut self, ctx: &Context) {
        let mid = ctx.screen_rect().center();
        self.config_win(ctx, mid);
        self.song_info(ctx, mid);
        self.search_win(ctx, mid);
        self.encoder_win(ctx, mid);
        self.relay_win(ctx, mid);
        self.event_win(ctx, mid);
        self.script_win(ctx, mid);
        self.eq_win(ctx, mid);
        self.reports_win(ctx, mid);
        self.small_wins(ctx, mid);
        self.help_win(ctx, mid);
    }
    fn config_win(&mut self, ctx: &Context, mid: Pos2) {
        let (mut tab, mut g) = match (self.dlg.config, self.dlg.cfg.take()) {
            (Some(t), Some(g)) => (t, g),
            _ => return,
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        win("Configuration", 760.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.set_max_height(430.0);
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    for (i, n) in CFG.iter().enumerate() {
                        if ui.add_sized(vec2(146.0, 26.0), SelectableLabel::new(tab == i, *n)).clicked() {
                            tab = i;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_size(vec2(570.0, 430.0));
                    ScrollArea::vertical().max_height(430.0).auto_shrink([false, false]).id_salt("cfg").show(ui, |ui| self.config_page(ui, tab, &mut g));
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.button("   OK   ").clicked();
                cancel = ui.button("Cancel").clicked();
                if ui.button("Restore this page").on_hover_text("Back to the standard settings").clicked() {
                    let d = Config::default();
                    match tab {
                        2 => g.rules = d.rules,
                        3 => (g.logic, g.clockwheel, g.play_dec, g.req_inc, g.min_weight) = (d.logic, d.clockwheel, d.play_dec, d.req_inc, d.min_weight),
                        4 => g.req = d.req,
                        5 => g.x = d.x,
                        7 => (g.out_agc, g.out_eq) = (d.out_agc, d.out_eq),
                        8 => g.gap = d.gap,
                        _ => {}
                    }
                }
            });
        });
        self.dlg.config = Some(tab);
        if ok {
            self.take_config(g);
        } else if open && !cancel {
            self.dlg.cfg = Some(g);
            return;
        } else {
            // Colours preview live; put them back.
            let t = self.c.cfg.lock().theme;
            set_theme(t);
            style(ctx);
        }
        self.dlg.config = None;
        self.dlg.cfg = None;
    }
    fn take_config(&mut self, g: Config) {
        let dev = {
            let mut c = self.c.cfg.lock();
            let dev = c.out_dev != g.out_dev || c.cue_dev != g.cue_dev || c.mic_dev != g.mic_dev;
            // Things changed elsewhere while the dialog was open stay as they are.
            let keep = (c.desks.clone(), c.desktop, c.base, c.size, c.relays.clone(), c.events.clone(), c.fm.clone(), c.dj, c.decks.clone(), c.main_vol, c.cue_vol, c.saved_layouts.clone());
            *c = g;
            (c.desks, c.desktop, c.base, c.size, c.relays, c.events, c.fm, c.dj, c.decks, c.main_vol, c.cue_vol, c.saved_layouts) = keep;
            let mut s = self.c.eng.st.lock();
            s.out_eq = c.out_eq.clone();
            s.out_agc = c.out_agc.clone();
            s.auto_fade = c.auto_fade;
            s.voice_mode = c.voice_mode;
            s.fade_out = (c.talk_out.ms, if c.talk_out.on { c.talk_out.level } else { 0.0 }, c.talk_out.curve);
            s.fade_in = (c.talk_in.ms, if c.talk_in.on { c.talk_in.level } else { 0.0 }, c.talk_in.curve);
            // Decks work out their crossfade points again with the new settings.
            for d in s.decks.iter_mut().filter(|d| !d.next_started) {
                d.xfade = None;
            }
            drop(s);
            if dev {
                let mut d = self.c.eng.dev.lock();
                d.main = c.out_dev.clone();
                d.cue = c.cue_dev.clone();
                d.mic = c.mic_dev.clone();
            }
            dev
        };
        if dev {
            self.c.eng.reopen.store(true, Relaxed);
        }
        self.c.mark();
        self.c.save();
        self.toast("Settings saved", green());
    }
    fn config_page(&mut self, ui: &mut Ui, tab: usize, g: &mut Config) {
        match tab {
            0 => {
                head(ui, "DJ mode options");
                for m in [DjMode::Auto, DjMode::Queue, DjMode::Manual] {
                    let mut cur = self.c.cfg.lock().dj;
                    if ui.radio_value(&mut cur, m, m.label()).clicked() {
                        self.c.cfg.lock().dj = m;
                        g.dj = m;
                    }
                }
                head(ui, "Recovery");
                ui.checkbox(&mut g.recovery, "Enable Auto error recovery");
                row(ui, "Max player idle time", |ui| {
                    num(ui, &mut g.max_idle, 1, 600);
                    ui.label("seconds");
                });
                row(ui, "User response time", |ui| {
                    num(ui, &mut g.max_wait, 1, 600);
                    ui.label("seconds");
                });
                head(ui, "New songs");
                let was = BANDS.iter().position(|b| g.def_weight >= b.1 && g.def_weight < b.2).unwrap_or(2);
                let mut b = was;
                let items: Vec<(usize, &str)> = BANDS.iter().enumerate().map(|(i, b)| (i, b.0)).collect();
                row(ui, "Default song weight", |ui| combo(ui, "defw", &mut b, &items));
                if b != was {
                    g.def_weight = (BANDS[b].1 + BANDS[b].2) / 2.0;
                }
            }
            1 => {
                head(ui, "Station");
                txt(ui, "Name", &mut g.station.name);
                txt(ui, "Short Name", &mut g.station.short);
                txt(ui, "Description", &mut g.station.description);
                for (i, n) in ["Genre 1", "Genre 2", "Genre 3"].iter().enumerate() {
                    txt(ui, n, &mut g.station.genre[i]);
                }
                txt(ui, "Email", &mut g.station.email);
                txt(ui, "Website", &mut g.station.website);
            }
            2 => {
                head(ui, "Playlist rules");
                let r = &mut g.rules;
                for (t, v) in [("artist", &mut r.artist), ("title", &mut r.title), ("album", &mut r.album), ("track", &mut r.track)] {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(220.0, 20.0), Label::new(RichText::new(format!("Do not play same {t} within")).color(dim())));
                        num(ui, v, 1, 99999);
                        ui.label("minutes");
                    });
                }
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(220.0, 20.0), Label::new(RichText::new("Keep").color(dim())));
                    num(ui, &mut r.min_queue, 0, 20);
                    ui.label("songs in the queue");
                });
                ui.add_space(8.0);
                note(ui, "Small libraries need shorter times, or no song will ever fit.");
            }
            3 => {
                head(ui, "Select playlist rotation logic module");
                combo(ui, "logic", &mut g.logic, &[(Logic::Clockwheel, "Category rotation"), (Logic::Weighted, "Simple weighted rotation"), (Logic::QueueOnly, "Queue only")]);
                head(ui, "Adjust weight on events");
                row(ui, "On play, reduce by", |ui| num(ui, &mut g.play_dec, 0.0, 50.0));
                row(ui, "On request, increase by", |ui| num(ui, &mut g.req_inc, 0.0, 50.0));
                if g.logic == Logic::Weighted {
                    row(ui, "Minimum weight", |ui| num(ui, &mut g.min_weight, 0.0, 100.0));
                    ui.checkbox(&mut g.enforce, "Enforce playlist rotation rules");
                }
                if g.logic == Logic::Clockwheel {
                    head(ui, "Rotation clockwheel format");
                    wheel(ui, &self.c, &mut g.clockwheel, false);
                }
            }
            4 => {
                ui.checkbox(&mut g.req.on, RichText::new("Enable requests").strong());
                let q = &mut g.req;
                ui.add_enabled_ui(q.on, |ui| {
                    head(ui, "Request rules");
                    ui.horizontal(|ui| {
                        ui.label("The same viewer can vote");
                        num(ui, &mut q.limit, 1, 99999);
                        ui.label("times every");
                        num(ui, &mut q.interval, 1, 99999);
                        ui.label("minutes,");
                    });
                    ui.horizontal(|ui| {
                        ui.label("but no more than");
                        num(ui, &mut q.daily, 1, 99999);
                        ui.label("times per day.");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Delay request");
                        num(ui, &mut q.delay, 0, 99999);
                        ui.label("minutes and then");
                    });
                    for (i, t) in ["Leave request in list", "Put request at bottom of Queue", "Put request at top of Queue"].iter().enumerate() {
                        ui.radio_value(&mut q.insert, i as u8, *t);
                    }
                    ui.checkbox(&mut q.title, "Check against title repeat rule");
                    ui.checkbox(&mut q.artist, "Check against artist repeat rule");
                    ui.checkbox(&mut q.album, "Check against album repeat rule");
                    ui.checkbox(&mut q.track, "Check against track repeat rule");
                    head(ui, "Only accept requests from these IP addresses");
                    let mut t = q.allow.join("\n");
                    if ui.add(TextEdit::multiline(&mut t).desired_rows(3).hint_text("empty: everyone")).changed() {
                        q.allow = if t.trim().is_empty() { vec![] } else { t.split('\n').map(|x| x.to_string()).collect() };
                    }
                    head(ui, "Request page");
                    row(ui, "Port", |ui| num(ui, &mut q.port, 1, 65535));
                    ui.checkbox(&mut q.network, "Let other computers reach the request page (Windows may ask to allow it)");
                    note(ui, "Changes to these two take effect the next time the studio starts.");
                });
            }
            5 => {
                head(ui, "Cross-fading");
                xfade_ui(ui, "cfgx", &mut g.x);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut g.x.skip_short, "Do not crossfade or fade tracks");
                    num(ui, &mut g.x.short_secs, 1, 500);
                    ui.label("seconds or less in duration");
                });
            }
            6 => {
                if self.dlg.devs.is_none() {
                    self.dlg.devs = Some((crate::engine::output_devices(), crate::engine::input_devices()));
                }
                let (o, i) = self.dlg.devs.clone().unwrap_or_default();
                let dev = |ui: &mut Ui, t: &str, none: &str, v: &mut String, l: &[String]| {
                    row(ui, t, |ui| {
                        ComboBox::from_id_salt(t).selected_text(if v.is_empty() { none.to_string() } else { v.clone() }).width(340.0).show_ui(ui, |ui| {
                            ui.selectable_value(v, String::new(), none);
                            for d in l {
                                ui.selectable_value(v, d.clone(), d);
                            }
                        });
                    });
                };
                head(ui, "Playback");
                dev(ui, "Air output", "Windows default", &mut g.out_dev, &o);
                dev(ui, "Cue output", "Same as air output", &mut g.cue_dev, &o);
                let now = self.c.eng.out_info.lock().clone();
                note(ui, &format!("Now: {now}"));
                head(ui, "Microphone");
                dev(ui, "Recording device", "Windows default", &mut g.mic_dev, &i);
                row(ui, "Voice FX destination", |ui| combo(ui, "vmode", &mut g.voice_mode, &[(0, "None (Auto fade only)"), (1, "Mixer"), (2, "Soundcard only"), (3, "Encoders only")]));
                ui.checkbox(&mut g.auto_fade, "Automatically fade music");
                ui.columns(2, |c| {
                    fade_ui(&mut c[0], "tko", "Music fade out", &mut g.talk_out);
                    fade_ui(&mut c[1], "tki", "Music fade in", &mut g.talk_in);
                });
            }
            7 => {
                head(ui, "Air output processing");
                agc_ui(ui, &mut g.out_agc, "cfg");
                head(ui, "Air output equaliser");
                eq_ui(ui, &mut g.out_eq, "cfgeq");
            }
            8 => {
                head(ui, "Gap killer");
                let k = &mut g.gap;
                ui.checkbox(&mut k.on, "Enable gap killer (by default)");
                note(ui, "(Can be overridden on a per track basis)");
                for (t, on, v) in [("Remove silence from beginning of track", &mut k.front, &mut k.front_db), ("Remove silence from end of track", &mut k.back, &mut k.back_db)] {
                    ui.checkbox(on, t);
                    row(ui, "Trigger at", |ui| {
                        num(ui, v, -60.0, -1.0);
                        ui.label("dB");
                    });
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut k.blips, "Detect and skip blips of");
                    num(ui, &mut k.blip_ms, 0, 50);
                    ui.label("ms or less");
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut k.max_gap_on, "Trigger end of song if more than");
                    num(ui, &mut k.max_gap, 1, 20);
                    ui.label("seconds of silence is detected");
                });
            }
            9 => {
                head(ui, "Web pages");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut g.web.auto, "Auto-generate on song change. Skip for songs less than");
                    num(ui, &mut g.web.skip, 0, 999);
                    ui.label("seconds");
                });
                let mut del = None;
                for (i, h) in g.web.files.iter_mut().enumerate() {
                    ui.group(|ui| {
                        for (k, (t, v)) in [("Template", &mut h.input), ("Output file", &mut h.output)].into_iter().enumerate() {
                            row(ui, t, |ui| {
                                ui.add(TextEdit::singleline(v).desired_width(310.0));
                                if ui.button("...").clicked() {
                                    let d = rfd::FileDialog::new();
                                    if let Some(p) = if k == 0 { d.pick_file() } else { d.save_file() } {
                                        *v = p.to_string_lossy().into();
                                    }
                                }
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut h.ftp, "Upload by FTP");
                            if ui.button("Remove").clicked() {
                                del = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = del {
                    g.web.files.remove(i);
                }
                if ui.button("Add page").clicked() {
                    g.web.files.push(HtmlFile::default());
                }
                head(ui, "FTP");
                txt(ui, "Host", &mut g.web.ftp_host);
                row(ui, "Port", |ui| num(ui, &mut g.web.ftp_port, 1, 65535));
                txt(ui, "Username", &mut g.web.ftp_user);
                row(ui, "Password", |ui| {
                    ui.add(TextEdit::singleline(&mut g.web.ftp_pass).password(true).desired_width(300.0));
                });
                txt(ui, "Remote directory", &mut g.web.ftp_dir);
            }
            _ => {
                head(ui, "Theme");
                ui.label(RichText::new("Click a theme to try it; OK keeps it, Cancel goes back.").color(dim()).size(12.0));
                for (i, t) in THEMES.iter().enumerate() {
                    if theme_card(ui, t, g.theme == i).clicked() {
                        g.theme = i;
                        set_theme(i);
                        style(ui.ctx());
                    }
                }
                head(ui, "Movement");
                ui.checkbox(&mut g.motion, "Turn the discs while songs play");
                ui.checkbox(&mut g.fit, "Stretch the desktop to fit the window");
            }
        }
    }
}
