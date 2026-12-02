//! The look: dark glass, neon edges, drawn icons and glowing controls.
use egui::*;
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// One complete look: every colour the program draws with, its type face and corner shape.
pub struct Theme {
    pub name: &'static str,
    pub about: &'static str,
    pub bg: Color32,
    pub panel: Color32,
    pub well: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub acc: Color32,
    pub acc2: Color32,
    /// The main type face (a Windows font file) and its vertical nudge.
    pub font: &'static str,
    pub nudge: f32,
    pub radius: u8,
    pub light: bool,
}
const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const THEMES: [Theme; 5] = [
    Theme {
        name: "Neon Cyan",
        about: "Dark glass with cyan and magenta light (the default)",
        bg: c(4, 7, 13), panel: c(9, 16, 28), well: c(5, 10, 18), line: c(27, 48, 72),
        text: c(214, 232, 252), dim: c(118, 144, 174),
        green: c(52, 240, 160), amber: c(255, 184, 60), red: c(255, 70, 104),
        acc: c(38, 222, 255), acc2: c(255, 62, 208),
        font: "bahnschrift.ttf", nudge: 0.075, radius: 4, light: false,
    },
    Theme {
        name: "Steampunk",
        about: "Brass, copper and dark walnut, with a classic serif face",
        bg: c(18, 12, 8), panel: c(40, 28, 18), well: c(14, 9, 6), line: c(112, 80, 44),
        text: c(242, 224, 188), dim: c(176, 146, 104),
        green: c(118, 196, 150), amber: c(236, 172, 64), red: c(214, 84, 52),
        acc: c(226, 172, 78), acc2: c(204, 112, 62),
        font: "constan.ttf", nudge: 0.02, radius: 2, light: false,
    },
    Theme {
        name: "Synthwave",
        about: "Midnight purple with hot pink and electric blue",
        bg: c(13, 5, 22), panel: c(27, 12, 43), well: c(9, 3, 16), line: c(74, 38, 108),
        text: c(250, 228, 255), dim: c(174, 134, 204),
        green: c(70, 240, 200), amber: c(255, 190, 80), red: c(255, 64, 110),
        acc: c(255, 70, 200), acc2: c(70, 214, 255),
        font: "bahnschrift.ttf", nudge: 0.075, radius: 6, light: false,
    },
    Theme {
        name: "Matrix Terminal",
        about: "Black console with phosphor green and lime",
        bg: c(2, 9, 4), panel: c(6, 20, 10), well: c(1, 6, 2), line: c(26, 72, 38),
        text: c(200, 255, 212), dim: c(104, 170, 122),
        green: c(60, 255, 120), amber: c(220, 230, 80), red: c(255, 90, 80),
        acc: c(60, 255, 130), acc2: c(190, 255, 60),
        font: "bahnschrift.ttf", nudge: 0.075, radius: 0, light: false,
    },
    Theme {
        name: "Chrome Daylight",
        about: "Bright brushed steel with blue and magenta trim",
        bg: c(214, 221, 230), panel: c(236, 241, 247), well: c(200, 209, 220), line: c(150, 166, 188),
        text: c(18, 28, 44), dim: c(86, 100, 122),
        green: c(0, 150, 96), amber: c(200, 120, 0), red: c(210, 30, 66),
        acc: c(0, 110, 210), acc2: c(200, 30, 140),
        font: "bahnschrift.ttf", nudge: 0.075, radius: 5, light: true,
    },
];
static THEME: AtomicUsize = AtomicUsize::new(0);
pub fn set_theme(i: usize) {
    THEME.store(i.min(THEMES.len() - 1), Relaxed);
}
pub fn th() -> &'static Theme {
    &THEMES[THEME.load(Relaxed)]
}
pub fn acc() -> Color32 {
    th().acc
}
pub fn acc2() -> Color32 {
    th().acc2
}
pub fn bg() -> Color32 {
    th().bg
}
pub fn panel() -> Color32 {
    th().panel
}
pub fn well_c() -> Color32 {
    th().well
}
pub fn line_c() -> Color32 {
    th().line
}
pub fn text_c() -> Color32 {
    th().text
}
pub fn dim() -> Color32 {
    th().dim
}
pub fn green() -> Color32 {
    th().green
}
pub fn amber() -> Color32 {
    th().amber
}
pub fn red() -> Color32 {
    th().red
}
/// Between the background and a panel (menu bars, title strips).
pub fn deep() -> Color32 {
    mix(th().bg, th().panel, 0.5)
}
/// A raised surface: buttons and headers at rest.
pub fn raised() -> Color32 {
    mix(th().panel, th().line, 0.25)
}
/// Fader and slider knobs.
pub fn knob(k: f32) -> Color32 {
    mix(th().line, th().text, k)
}
pub fn a(c: Color32, k: f32) -> Color32 {
    c.gamma_multiply(k.clamp(0.0, 1.0))
}
pub fn mix(x: Color32, y: Color32, t: f32) -> Color32 {
    let f = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(f(x.r(), y.r()), f(x.g(), y.g()), f(x.b(), y.b()))
}
pub fn f(s: f32) -> FontId {
    FontId::new(s, FontFamily::Proportional)
}
pub fn fm(s: f32) -> FontId {
    FontId::new(s, FontFamily::Monospace)
}

static FONT_SET: AtomicUsize = AtomicUsize::new(usize::MAX);
/// Loads the theme's type face first, with Segoe UI and symbols behind it for missing letters.
fn fonts(ctx: &Context) {
    let t = th();
    let key = t.font.len() * 1000 + t.font.bytes().map(|b| b as usize).sum::<usize>();
    if FONT_SET.swap(key, Relaxed) == key {
        return;
    }
    let mut d = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or("C:\\Windows".into());
    let mut add = |name: &str, file: &str, fam: FontFamily, nudge: f32| {
        if let Ok(b) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            let mut fd = FontData::from_owned(b);
            fd.tweak.y_offset_factor = nudge;
            d.font_data.insert(name.into(), std::sync::Arc::new(fd));
            d.families.entry(fam).or_default().insert(0, name.into());
        }
    };
    add("symbols", "seguisym.ttf", FontFamily::Proportional, 0.0);
    add("segoe", "segoeui.ttf", FontFamily::Proportional, 0.0);
    add("main", t.font, FontFamily::Proportional, t.nudge);
    add("consola", "consola.ttf", FontFamily::Monospace, 0.0);
    ctx.set_fonts(d);
}
pub fn install(ctx: &Context) {
    style(ctx);
}
pub fn style(ctx: &Context) {
    fonts(ctx);
    let t = th();
    let mut v = if t.light { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = bg();
    v.window_fill = mix(deep(), panel(), 0.4);
    v.window_stroke = Stroke::new(1.0_f32, a(acc(), 0.6));
    v.window_corner_radius = CornerRadius::same(t.radius * 2);
    v.window_shadow = Shadow { offset: [0, 6], blur: 30, spread: 2, color: a(acc(), if t.light { 0.10 } else { 0.18 }) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if t.light { 60 } else { 160 }) };
    v.menu_corner_radius = CornerRadius::same(t.radius + 2);
    v.extreme_bg_color = well_c();
    v.faint_bg_color = mix(panel(), line_c(), 0.1);
    v.override_text_color = Some(text_c());
    v.selection.bg_fill = a(acc(), 0.30);
    v.selection.stroke = Stroke::new(1.0_f32, acc());
    v.hyperlink_color = acc();
    let w = &mut v.widgets;
    for (s, fill, edge) in [
        (&mut w.noninteractive, panel(), line_c()),
        (&mut w.inactive, raised(), line_c()),
        (&mut w.hovered, mix(panel(), line_c(), 0.5), acc()),
        (&mut w.active, mix(panel(), acc(), 0.35), acc()),
        (&mut w.open, mix(panel(), line_c(), 0.4), acc()),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0_f32, edge);
        s.fg_stroke = Stroke::new(1.0_f32, text_c());
        s.corner_radius = CornerRadius::same(t.radius);
    }
    let mut s = Style { visuals: v, ..Default::default() };
    s.spacing.item_spacing = vec2(8.0, 6.0);
    s.spacing.button_padding = vec2(10.0, 4.0);
    s.spacing.scroll.bar_width = 7.0;
    s.spacing.scroll.floating = false;
    s.spacing.scroll.bar_inner_margin = 2.0;
    s.spacing.scroll.bar_outer_margin = 0.0;
    s.interaction.selectable_labels = false;
    s.interaction.tooltip_delay = 0.5;
    for (t, sz) in [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Heading, 19.0), (TextStyle::Small, 11.5)] {
        s.text_styles.insert(t, f(sz));
    }
    s.text_styles.insert(TextStyle::Monospace, fm(13.0));
    ctx.set_style(s);
}

/// Maps a window's design coordinates onto the space it really has.
#[derive(Clone, Copy)]
pub struct Lay {
    pub o: Pos2,
    pub sx: f32,
    pub sy: f32,
    pub k: f32,
}
impl Lay {
    pub fn new(r: Rect, w: f32, h: f32) -> Lay {
        let (sx, sy) = (r.width() / w, r.height() / h);
        Lay { o: r.min, sx, sy, k: sx.min(sy).clamp(0.72, 1.7) }
    }
    pub fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w * self.sx, h * self.sy))
    }
    pub fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.o.x + x * self.sx, self.o.y + y * self.sy)
    }
    pub fn f(&self, s: f32) -> FontId {
        f(s * self.k)
    }
    /// A square (or fixed-shape) box centred in the given design box.
    pub fn c(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let r = self.r(x, y, w, h);
        Rect::from_center_size(r.center(), vec2(w, h) * self.k)
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
pub enum Ic {
    Play,
    Pause,
    Stop,
    Next,
    Prev,
    Eject,
    Fade,
    Beat,
    Plus,
    Minus,
    Save,
    Search,
    Refresh,
    Choose,
    Gear,
    Edit,
    Up,
    Down,
    Left,
    Right,
    Rec,
    Mic,
    Close,
    Clear,
    Dsp,
    Vol,
    Lock,
    Zero,
    Loop,
}
pub fn icon(p: &Painter, r: Rect, i: Ic, c: Color32) {
    let s = r.width().min(r.height());
    let o = r.center();
    let at = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let st = Stroke::new((s * 0.09).max(1.2), c);
    let tri = |a: Pos2, b: Pos2, d: Pos2| p.add(Shape::convex_polygon(vec![a, b, d], c, Stroke::NONE));
    let bx = |x: f32, y: f32, w: f32, h: f32| p.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h) * s), 1.0, c);
    match i {
        Ic::Play => {
            tri(at(-0.2, -0.28), at(0.3, 0.0), at(-0.2, 0.28));
        }
        Ic::Pause => {
            bx(-0.22, -0.26, 0.16, 0.52);
            bx(0.06, -0.26, 0.16, 0.52);
        }
        Ic::Stop => {
            bx(-0.22, -0.22, 0.44, 0.44);
        }
        Ic::Next => {
            tri(at(-0.3, -0.26), at(0.0, 0.0), at(-0.3, 0.26));
            tri(at(-0.04, -0.26), at(0.24, 0.0), at(-0.04, 0.26));
            bx(0.22, -0.26, 0.09, 0.52);
        }
        Ic::Prev => {
            tri(at(0.2, -0.26), at(-0.2, 0.0), at(0.2, 0.26));
            bx(-0.28, -0.26, 0.09, 0.52);
        }
        Ic::Eject => {
            tri(at(-0.28, 0.06), at(0.0, -0.28), at(0.28, 0.06));
            bx(-0.28, 0.14, 0.56, 0.12);
        }
        Ic::Fade => {
            tri(at(-0.32, -0.2), at(0.32, 0.22), at(-0.32, 0.22));
        }
        Ic::Beat => {
            bx(-0.3, -0.18, 0.6, 0.13);
            bx(-0.3, 0.07, 0.6, 0.13);
        }
        Ic::Plus => {
            bx(-0.26, -0.06, 0.52, 0.12);
            bx(-0.06, -0.26, 0.12, 0.52);
        }
        Ic::Minus => {
            bx(-0.26, -0.06, 0.52, 0.12);
        }
        Ic::Save => {
            p.rect_stroke(Rect::from_min_max(at(-0.28, -0.28), at(0.28, 0.28)), 2.0, st, StrokeKind::Middle);
            bx(-0.14, -0.28, 0.28, 0.2);
            bx(-0.18, 0.06, 0.36, 0.2);
        }
        Ic::Search => {
            p.circle_stroke(at(-0.06, -0.06), s * 0.2, st);
            p.line_segment([at(0.1, 0.1), at(0.3, 0.3)], Stroke::new(st.width * 1.4, c));
        }
        Ic::Refresh | Ic::Loop => {
            let pts: Vec<Pos2> = (0..16).map(|k| { let t = 0.6 + k as f32 / 15.0 * 4.9; at(0.25 * t.cos(), 0.25 * t.sin()) }).collect();
            let e = pts[15];
            p.add(Shape::line(pts, st));
            tri(pos2(e.x - s * 0.14, e.y - s * 0.02), pos2(e.x + s * 0.14, e.y - s * 0.06), pos2(e.x + s * 0.03, e.y + s * 0.17));
        }
        Ic::Choose => {
            p.rect_stroke(Rect::from_min_max(at(-0.28, -0.28), at(0.16, 0.28)), 1.0, st, StrokeKind::Middle);
            p.line_segment([at(-0.1, 0.02), at(0.24, 0.02)], st);
            tri(at(0.16, -0.14), at(0.34, 0.02), at(0.16, 0.18));
        }
        Ic::Gear => {
            for k in 0..8 {
                let t = k as f32 * 0.785;
                p.line_segment([at(0.18 * t.cos(), 0.18 * t.sin()), at(0.3 * t.cos(), 0.3 * t.sin())], Stroke::new(st.width * 1.3, c));
            }
            p.circle_stroke(o, s * 0.17, st);
        }
        Ic::Edit => {
            p.line_segment([at(-0.2, 0.24), at(0.24, -0.2)], Stroke::new(st.width * 2.0, c));
            p.line_segment([at(-0.3, 0.3), at(-0.1, 0.28)], st);
        }
        Ic::Up => {
            p.add(Shape::line(vec![at(-0.24, 0.12), at(0.0, -0.14), at(0.24, 0.12)], Stroke::new(st.width * 1.4, c)));
        }
        Ic::Down => {
            p.add(Shape::line(vec![at(-0.24, -0.12), at(0.0, 0.14), at(0.24, -0.12)], Stroke::new(st.width * 1.4, c)));
        }
        Ic::Left => {
            p.add(Shape::line(vec![at(0.12, -0.24), at(-0.14, 0.0), at(0.12, 0.24)], Stroke::new(st.width * 1.4, c)));
        }
        Ic::Right => {
            p.add(Shape::line(vec![at(-0.12, -0.24), at(0.14, 0.0), at(-0.12, 0.24)], Stroke::new(st.width * 1.4, c)));
        }
        Ic::Rec => {
            p.circle_filled(o, s * 0.24, c);
        }
        Ic::Mic => {
            p.rect_filled(Rect::from_min_max(at(-0.11, -0.34), at(0.11, 0.06)), s * 0.11, c);
            let pts: Vec<Pos2> = (0..12).map(|k| { let t = k as f32 / 11.0 * 3.1416; at(0.22 * t.cos(), -0.04 + 0.24 * t.sin()) }).collect();
            p.add(Shape::line(pts, st));
            p.line_segment([at(0.0, 0.2), at(0.0, 0.36)], st);
            p.line_segment([at(-0.14, 0.36), at(0.14, 0.36)], st);
        }
        Ic::Close | Ic::Clear => {
            p.line_segment([at(-0.2, -0.2), at(0.2, 0.2)], st);
            p.line_segment([at(0.2, -0.2), at(-0.2, 0.2)], st);
            if i == Ic::Clear {
                p.rect_stroke(Rect::from_min_max(at(-0.32, -0.32), at(0.32, 0.32)), 2.0, Stroke::new(1.0_f32, c), StrokeKind::Middle);
            }
        }
        Ic::Dsp => {
            for (k, h) in [(-0.24, 0.3), (-0.08, 0.5), (0.08, 0.22), (0.24, 0.42)] {
                p.line_segment([at(k, 0.26), at(k, 0.26 - h)], Stroke::new(st.width * 1.2, c));
            }
        }
        Ic::Vol => {
            bx(-0.32, -0.1, 0.16, 0.2);
            p.add(Shape::convex_polygon(vec![at(-0.16, -0.1), at(0.06, -0.28), at(0.06, 0.28), at(-0.16, 0.1)], c, Stroke::NONE));
            let pts: Vec<Pos2> = (0..8).map(|k| { let t = -0.8 + k as f32 / 7.0 * 1.6; at(0.06 + 0.22 * t.cos(), 0.22 * t.sin()) }).collect();
            p.add(Shape::line(pts, st));
        }
        Ic::Lock => {
            bx(-0.2, -0.04, 0.4, 0.3);
            let pts: Vec<Pos2> = (0..10).map(|k| { let t = 3.1416 + k as f32 / 9.0 * 3.1416; at(0.13 * t.cos(), -0.04 + 0.2 * t.sin()) }).collect();
            p.add(Shape::line(pts, st));
        }
        Ic::Zero => {
            tri(at(-0.2, -0.22), at(0.22, 0.0), at(-0.2, 0.22));
        }
    }
}

fn plate(p: &Painter, r: Rect, rd: f32, on: bool, hov: bool, down: bool, c: Color32) {
    if on {
        for k in 1..4 {
            p.rect_stroke(r.expand(k as f32), rd + k as f32, Stroke::new(1.0_f32, a(c, 0.16 / k as f32)), StrokeKind::Outside);
        }
    }
    let base = if on { mix(panel(), c, 0.34) } else if down { mix(panel(), c, 0.26) } else if hov { mix(panel(), c, 0.15) } else { raised() };
    p.rect_filled(r, rd, base);
    let top = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + r.height() * 0.45));
    p.rect_filled(top.shrink(1.0), rd, a(Color32::WHITE, if on { 0.06 } else { 0.025 }));
    p.rect_stroke(r, rd, Stroke::new(1.0_f32, if on || hov { c } else { mix(line_c(), c, 0.2) }), StrokeKind::Inside);
}
pub fn btn(ui: &mut Ui, r: Rect, text: &str, size: f32, on: bool, c: Color32) -> Response {
    let rs = ui.interact(r, ui.id().with((text, r.min.x as i32, r.min.y as i32)), Sense::click_and_drag());
    let p = ui.painter();
    plate(p, r, 4.0, on, rs.hovered(), rs.is_pointer_button_down_on(), c);
    let col = if on { mix(text_c(), c, 0.25) } else if rs.hovered() { c } else { text_c() };
    p.with_clip_rect(r.intersect(p.clip_rect())).text(r.center(), Align2::CENTER_CENTER, text, f(size), col);
    named(rs, text)
}
pub fn ibtn(ui: &mut Ui, r: Rect, i: Ic, on: bool, c: Color32, tip: &str) -> Response {
    let rs = ui.interact(r, ui.id().with((tip, r.min.x as i32, r.min.y as i32)), Sense::click_and_drag());
    let p = ui.painter();
    plate(p, r, 4.0, on, rs.hovered(), rs.is_pointer_button_down_on(), c);
    let s = r.width().min(r.height()) * 0.74;
    icon(p, Rect::from_center_size(r.center(), vec2(s, s)), i, if on || rs.hovered() { c } else { text_c() });
    let rs = named(rs, tip);
    if tip.is_empty() { rs } else { rs.on_hover_text(tip) }
}
/// Button with a small light in front of its name.
pub fn led_btn(ui: &mut Ui, r: Rect, text: &str, size: f32, on: bool, c: Color32) -> Response {
    let rs = ui.interact(r, ui.id().with((text, r.min.x as i32, r.min.y as i32)), Sense::click_and_drag());
    let p = ui.painter();
    plate(p, r, 4.0, on, rs.hovered(), rs.is_pointer_button_down_on(), c);
    let l = pos2(r.min.x + r.height() * 0.5, r.center().y);
    let q = r.height() * 0.17;
    if on {
        p.circle_filled(l, q * 2.2, a(c, 0.22));
    }
    p.circle_filled(l, q, if on { c } else { line_c() });
    p.circle_stroke(l, q, Stroke::new(1.0_f32, mix(line_c(), c, 0.5)));
    p.text(pos2(l.x + (r.max.x - l.x) * 0.5, r.center().y), Align2::CENTER_CENTER, text, f(size), if on { mix(text_c(), c, 0.3) } else { text_c() });
    named(rs, text)
}
fn named(rs: Response, t: &str) -> Response {
    let s = t.to_string();
    rs.widget_info(move || WidgetInfo::labeled(WidgetType::Button, true, &s));
    rs
}
/// Round transport button with a ring of light.
pub fn round(ui: &mut Ui, r: Rect, i: Ic, on: bool, c: Color32, tip: &str) -> Response {
    let d = r.width().min(r.height());
    let rr = Rect::from_center_size(r.center(), vec2(d, d));
    let rs = ui.interact(rr, ui.id().with((tip, r.min.x as i32, r.min.y as i32)), Sense::click());
    let p = ui.painter();
    let o = rr.center();
    let k = d * 0.5;
    if on || rs.hovered() {
        for n in 1..5 {
            p.circle_stroke(o, k - 2.0 + n as f32, Stroke::new(1.5_f32, a(c, 0.22 / n as f32)));
        }
    }
    p.circle_filled(o, k - 2.0, raised());
    p.circle_filled(pos2(o.x, o.y - k * 0.18), k * 0.62, a(Color32::WHITE, 0.03));
    p.circle_stroke(o, k - 2.0, Stroke::new(if on { 2.2_f32 } else { 1.3_f32 }, if on || rs.hovered() { c } else { mix(line_c(), c, 0.45) }));
    p.circle_stroke(o, k - 6.0, Stroke::new(1.0_f32, a(c, if on { 0.4 } else { 0.12 })));
    let s = d * 0.56 * if rs.is_pointer_button_down_on() { 0.9 } else { 1.0 };
    icon(p, Rect::from_center_size(o, vec2(s, s)), i, if on || rs.hovered() { c } else { text_c() });
    named(rs, tip).on_hover_text(tip)
}
/// Vertical fader. Double-click returns it to `home`.
pub fn vfader(ui: &mut Ui, r: Rect, id: &str, v: &mut f32, lo: f32, hi: f32, home: f32, c: Color32) -> Response {
    let rs = ui.interact(r, ui.id().with((id, r.min.x as i32, r.min.y as i32)), Sense::click_and_drag());
    let kn = (r.height() * 0.1).clamp(8.0, 13.0);
    let tr = r.shrink2(vec2(0.0, kn * 0.5));
    if rs.dragged() || rs.is_pointer_button_down_on() {
        if let Some(p) = rs.interact_pointer_pos() {
            let t = 1.0 - (p.y - tr.min.y) / tr.height().max(1.0);
            *v = lo + (hi - lo) * t.clamp(0.0, 1.0);
            if (*v - home).abs() < (hi - lo) * 0.012 {
                *v = home;
            }
        }
    }
    if rs.double_clicked() {
        *v = home;
    }
    if rs.hovered() {
        let s = ui.input(|i| i.raw_scroll_delta.y);
        if s != 0.0 {
            *v = (*v + (hi - lo) * 0.02 * s.signum()).clamp(lo, hi);
        }
    }
    let p = ui.painter();
    let x = r.center().x;
    for k in 0..=10 {
        let y = tr.min.y + tr.height() * k as f32 / 10.0;
        let w = if k % 5 == 0 { 0.46 } else { 0.32 };
        p.line_segment([pos2(x - r.width() * w, y), pos2(x + r.width() * w, y)], Stroke::new(1.0_f32, a(line_c(), 0.7)));
    }
    let g = Rect::from_min_max(pos2(x - 3.0, tr.min.y), pos2(x + 3.0, tr.max.y));
    p.rect_filled(g, 3.0, well_c());
    p.rect_stroke(g, 3.0, Stroke::new(1.0_f32, line_c()), StrokeKind::Inside);
    let y = |q: f32| tr.max.y - (q - lo) / (hi - lo) * tr.height();
    let base = if lo < 0.0 { y(0.0) } else { tr.max.y };
    let ky = y(*v);
    p.rect_filled(Rect::from_x_y_ranges(x - 2.0..=x + 2.0, base.min(ky)..=base.max(ky)), 2.0, a(c, 0.85));
    let hy = y(home);
    p.line_segment([pos2(x - r.width() * 0.5, hy), pos2(x - 5.0, hy)], Stroke::new(1.0_f32, a(c, 0.7)));
    let k = Rect::from_center_size(pos2(x, ky), vec2(r.width() * 0.82, kn));
    if rs.hovered() || rs.dragged() {
        p.rect_filled(k.expand(3.0), 5.0, a(c, 0.18));
    }
    p.rect_filled(k, 3.0, knob(0.08));
    p.rect_filled(Rect::from_min_max(k.min, pos2(k.max.x, k.center().y)), 3.0, knob(0.2));
    p.rect_stroke(k, 3.0, Stroke::new(1.0_f32, mix(line_c(), c, 0.8)), StrokeKind::Inside);
    p.line_segment([pos2(k.min.x + 3.0, ky), pos2(k.max.x - 3.0, ky)], Stroke::new(1.5_f32, c));
    rs
}
pub fn hslider(ui: &mut Ui, r: Rect, id: &str, v: &mut f32, lo: f32, hi: f32, home: f32, c: Color32) -> Response {
    let rs = ui.interact(r, ui.id().with((id, r.min.x as i32, r.min.y as i32)), Sense::click_and_drag());
    let kn = (r.height() * 0.5).clamp(8.0, 12.0);
    let tr = r.shrink2(vec2(kn * 0.5, 0.0));
    if rs.dragged() || rs.is_pointer_button_down_on() {
        if let Some(p) = rs.interact_pointer_pos() {
            *v = lo + (hi - lo) * ((p.x - tr.min.x) / tr.width().max(1.0)).clamp(0.0, 1.0);
            if (*v - home).abs() < (hi - lo) * 0.015 {
                *v = home;
            }
        }
    }
    if rs.double_clicked() {
        *v = home;
    }
    let p = ui.painter();
    let y = r.center().y;
    let g = Rect::from_min_max(pos2(tr.min.x, y - 3.0), pos2(tr.max.x, y + 3.0));
    p.rect_filled(g, 3.0, well_c());
    p.rect_stroke(g, 3.0, Stroke::new(1.0_f32, line_c()), StrokeKind::Inside);
    let x = |q: f32| tr.min.x + (q - lo) / (hi - lo) * tr.width();
    let b = if lo < 0.0 { x(0.0) } else { tr.min.x };
    let kx = x(*v);
    p.rect_filled(Rect::from_x_y_ranges(b.min(kx)..=b.max(kx), y - 2.0..=y + 2.0), 2.0, a(c, 0.85));
    let k = Rect::from_center_size(pos2(kx, y), vec2(kn, r.height().min(22.0) * 0.86));
    if rs.hovered() || rs.dragged() {
        p.rect_filled(k.expand(3.0), 5.0, a(c, 0.18));
    }
    p.rect_filled(k, 3.0, knob(0.15));
    p.rect_stroke(k, 3.0, Stroke::new(1.0_f32, mix(line_c(), c, 0.8)), StrokeKind::Inside);
    p.line_segment([pos2(kx, k.min.y + 3.0), pos2(kx, k.max.y - 3.0)], Stroke::new(1.5_f32, c));
    rs
}
pub fn well(p: &Painter, r: Rect) {
    p.rect_filled(r, 4.0, well_c());
    p.rect_stroke(r, 4.0, Stroke::new(1.0_f32, line_c()), StrokeKind::Inside);
}
pub fn lcd(p: &Painter, r: Rect) {
    p.rect_filled(r, 5.0, mix(well_c(), acc(), 0.07));
    let mut y = r.min.y + 2.0;
    while y < r.max.y {
        p.line_segment([pos2(r.min.x + 2.0, y), pos2(r.max.x - 2.0, y)], Stroke::new(1.0_f32, Color32::from_black_alpha(if th().light { 14 } else { 46 })));
        y += 3.0;
    }
    p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, a(acc(), 0.5)), StrokeKind::Inside);
    p.rect_stroke(r.expand(1.0), 6.0, Stroke::new(1.0_f32, a(acc(), 0.14)), StrokeKind::Outside);
}
pub fn vu(p: &Painter, r: Rect, v: [f32; 2], scale: bool, k: f32) {
    well(p, r);
    let r = r.shrink(4.0);
    let lw = if scale { 17.0 * k } else { 0.0 };
    let bot = if scale { 13.0 * k } else { 0.0 };
    let bars = Rect::from_min_max(r.min, pos2(r.max.x - lw, r.max.y - bot));
    let pos = |db: f32| ((db + 36.0) / 36.0).clamp(0.0, 1.0).powf(1.2);
    let n = (bars.height() / 4.0).max(8.0) as usize;
    let w = (bars.width() - 3.0) / 2.0;
    for ch in 0..2 {
        let db = 20.0 * v[ch].max(1e-5).log10();
        let lit = pos(db);
        let x = bars.min.x + ch as f32 * (w + 3.0);
        for i in 0..n {
            let t = i as f32 / n as f32;
            let y = bars.max.y - (i + 1) as f32 * bars.height() / n as f32;
            let seg = Rect::from_min_size(pos2(x, y + 1.0), vec2(w, bars.height() / n as f32 - 1.5));
            let c = if t > 0.9 { red() } else if t > 0.74 { amber() } else { mix(acc(), green(), t) };
            p.rect_filled(seg, 1.0, if t < lit { c } else { a(c, 0.13) });
        }
    }
    if scale {
        for d in [0, 3, 7, 10, 15, 20, 30] {
            let y = bars.max.y - pos(-(d as f32)) * bars.height();
            p.text(pos2(r.max.x, y.clamp(bars.min.y + 4.0, bars.max.y - 3.0)), Align2::RIGHT_CENTER, d.to_string(), f(8.5 * k), dim());
        }
        p.text(pos2(bars.min.x + w * 0.5, r.max.y), Align2::CENTER_BOTTOM, "L", f(9.0 * k), dim());
        p.text(pos2(bars.min.x + w * 1.5 + 3.0, r.max.y), Align2::CENTER_BOTTOM, "R", f(9.0 * k), dim());
        p.text(pos2(r.max.x, r.max.y), Align2::RIGHT_BOTTOM, "dB", f(8.5 * k), dim());
    }
}
/// One line of text cut to a width.
pub fn line(p: &Painter, at: Pos2, w: f32, t: &str, font: FontId, c: Color32) -> f32 {
    let mut j = text::LayoutJob::simple_singleline(t.into(), font, c);
    j.wrap = text::TextWrapping { max_width: w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(j);
    let used = g.size().x;
    p.galley(at, g, c);
    used
}
fn hash(s: &str) -> u32 {
    s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}
/// Generated cover art: a disc unique to the song, turning while it plays.
pub fn disc(p: &Painter, r: Rect, key: &str, spin: f32, level: f32) {
    well(p, r);
    let o = r.center();
    let k = r.width().min(r.height()) * 0.46;
    let h = hash(key);
    let empty = key.is_empty();
    let c1 = if empty { line_c() } else { mix(acc(), acc2(), (h % 100) as f32 / 100.0) };
    let c2 = if empty { mix(line_c(), panel(), 0.5) } else { mix(acc2(), amber(), ((h >> 8) % 100) as f32 / 100.0) };
    p.circle_filled(o, k, deep());
    if level > 0.01 {
        p.circle_stroke(o, k + 1.0, Stroke::new(2.0_f32, a(c1, level.min(1.0))));
    }
    for n in 0..7 {
        p.circle_stroke(o, k * (0.94 - n as f32 * 0.075), Stroke::new(1.0_f32, a(c1, 0.10 + 0.04 * ((h >> n) & 1) as f32)));
    }
    let arms = 3 + (h >> 16) % 4;
    for n in 0..arms {
        let t0 = spin + n as f32 * std::f32::consts::TAU / arms as f32;
        let pts: Vec<Pos2> = (0..18).map(|i| { let u = i as f32 / 17.0; let t = t0 + u * 1.2; let q = k * (0.42 + 0.5 * u); pos2(o.x + q * t.cos(), o.y + q * t.sin()) }).collect();
        p.add(Shape::line(pts, Stroke::new(1.6_f32, a(if n % 2 == 0 { c1 } else { c2 }, 0.75))));
    }
    p.circle_filled(o, k * 0.36, mix(panel(), c1, 0.5));
    p.circle_filled(o, k * 0.28, mix(panel(), c2, 0.35));
    p.circle_filled(o, k * 0.06, bg());
    p.circle_stroke(o, k, Stroke::new(1.2_f32, a(c1, 0.8)));
}
