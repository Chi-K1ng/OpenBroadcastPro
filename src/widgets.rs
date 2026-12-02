//! Song lists: headers, rows, multi-select, drag and drop, right-click menus.
use crate::library::Id;
use crate::theme::*;
use egui::*;
use std::collections::HashSet;

#[derive(Default, Clone)]
pub struct ListState {
    pub sel: HashSet<Id>,
    pub anchor: usize,
}
#[derive(Clone)]
pub struct Drag {
    pub from: &'static str,
    /// Song ids.
    pub songs: Vec<Id>,
    /// Row ids (queue entries have their own).
    pub rows: Vec<Id>,
    pub label: String,
}
pub struct Row {
    pub id: Id,
    pub song: Id,
    pub cells: Vec<String>,
    pub color: Option<Color32>,
}
impl Row {
    pub fn new(id: Id, song: Id, cells: Vec<String>) -> Row {
        Row { id, song, cells, color: None }
    }
}
#[derive(Default)]
pub struct Out {
    pub dbl: Option<Id>,
    /// Something was dropped here, before this row.
    pub drop: Option<(Drag, usize)>,
    pub hovered: bool,
    pub clicked: bool,
}
/// Columns: name, width (0 = the rest), right-aligned.
pub type Col = (&'static str, f32, bool);

#[allow(clippy::too_many_arguments)]
pub fn list(ui: &mut Ui, r: Rect, key: &'static str, cols: &[Col], n: usize, st: &mut ListState, mk: &dyn Fn(usize) -> Row, drag: bool, menu: &mut dyn FnMut(&mut Ui)) -> Out {
    let mut out = Out::default();
    let p = ui.painter().clone();
    p.rect_filled(r, 3.0, well_c());
    p.rect_stroke(r, 3.0, Stroke::new(1.0_f32, line_c()), StrokeKind::Inside);
    let hh = 19.0;
    let head = Rect::from_min_max(r.min + vec2(1.0, 1.0), pos2(r.max.x - 1.0, r.min.y + hh));
    p.rect_filled(head, 2.0, raised());
    p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0_f32, a(acc(), 0.35)));
    let sb = 9.0;
    let fixed: f32 = cols.iter().map(|c| c.1).sum();
    let flex = cols.iter().filter(|c| c.1 == 0.0).count().max(1) as f32;
    let rest = ((r.width() - 2.0 - sb - fixed) / flex).max(30.0);
    let mut xs = vec![];
    let mut x = r.min.x + 1.0;
    for c in cols {
        let w = if c.1 == 0.0 { rest } else { c.1 };
        xs.push((x, w));
        let al = if c.2 { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        let at = if c.2 { pos2(x + w - 6.0, head.center().y) } else { pos2(x + 6.0, head.center().y) };
        p.with_clip_rect(head).text(at, al, c.0, f(11.5), dim());
        x += w;
        if x < r.max.x - sb - 2.0 {
            p.line_segment([pos2(x, head.min.y + 4.0), pos2(x, head.max.y - 4.0)], Stroke::new(1.0_f32, line_c()));
        }
    }
    let body = Rect::from_min_max(pos2(r.min.x + 1.0, head.max.y + 1.0), r.max - vec2(1.0, 1.0));
    if body.height() < 8.0 {
        return out;
    }
    let bg = ui.interact(body, ui.id().with((key, "bg")), Sense::click());
    bg.context_menu(|ui| menu(ui));
    if bg.clicked() {
        st.sel.clear();
        out.clicked = true;
    }
    let rh = 19.0;
    let mut drop_row = n;
    let mut ui2 = ui.new_child(UiBuilder::new().max_rect(body).id_salt(key));
    ui2.set_clip_rect(body.intersect(ui.clip_rect()));
    ui2.spacing_mut().item_spacing = vec2(0.0, 0.0);
    ScrollArea::vertical().id_salt(key).auto_shrink([false, false]).drag_to_scroll(false).show_rows(&mut ui2, rh, n, |ui, range| {
        for i in range {
            let row = mk(i);
            let (rect, rs) = ui.allocate_exact_size(vec2(ui.available_width(), rh), if drag { Sense::click_and_drag() } else { Sense::click() });
            let on = st.sel.contains(&row.id);
            let p = ui.painter();
            if on {
                p.rect_filled(rect, 2.0, a(acc(), 0.22));
                p.rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rh)), 0.0, acc());
            } else if rs.hovered() {
                p.rect_filled(rect, 2.0, a(acc(), 0.08));
            } else if i % 2 == 1 {
                p.rect_filled(rect, 0.0, a(Color32::WHITE, 0.025));
            }
            for (k, c) in cols.iter().enumerate() {
                let (x, w) = xs[k];
                let t = row.cells.get(k).map(|s| s.as_str()).unwrap_or("");
                let col = if k == 1 || cols.len() < 3 || row.color.is_some() { row.color.unwrap_or(text_c()) } else { dim() };
                let col = if on { mix(col, Color32::WHITE, 0.4) } else { col };
                if c.2 {
                    p.text(pos2(x + w - 6.0, rect.center().y), Align2::RIGHT_CENTER, t, f(12.5), col);
                } else {
                    line(p, pos2(x + 6.0, rect.center().y - 8.5), w - 8.0, t, f(12.5), col);
                }
            }
            if rs.clicked() || (rs.secondary_clicked() && !on) {
                out.clicked = true;
                let m = ui.input(|i| i.modifiers);
                if m.shift && n > 0 {
                    let (a, b) = (st.anchor.min(i), st.anchor.max(i));
                    if !m.command {
                        st.sel.clear();
                    }
                    for j in a..=b.min(n - 1) {
                        st.sel.insert(mk(j).id);
                    }
                } else if m.command && rs.clicked() {
                    if !st.sel.remove(&row.id) {
                        st.sel.insert(row.id);
                    }
                    st.anchor = i;
                } else {
                    st.sel.clear();
                    st.sel.insert(row.id);
                    st.anchor = i;
                }
            }
            if rs.double_clicked() {
                out.dbl = Some(row.id);
            }
            if drag && rs.drag_started() {
                if !st.sel.contains(&row.id) {
                    st.sel.clear();
                    st.sel.insert(row.id);
                    st.anchor = i;
                }
                let (mut songs, mut rows) = (vec![], vec![]);
                for j in 0..n {
                    let q = mk(j);
                    if st.sel.contains(&q.id) {
                        songs.push(q.song);
                        rows.push(q.id);
                    }
                }
                let label = if songs.len() == 1 { row.cells.get(1).cloned().unwrap_or_default() } else { format!("{} songs", songs.len()) };
                DragAndDrop::set_payload(ui.ctx(), Drag { from: key, songs, rows, label });
            }
            if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                if rect.contains(pp) {
                    drop_row = if pp.y < rect.center().y { i } else { i + 1 };
                    if DragAndDrop::has_payload_of_type::<Drag>(ui.ctx()) {
                        let y = if pp.y < rect.center().y { rect.min.y } else { rect.max.y };
                        p.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], Stroke::new(2.0_f32, acc2()));
                    }
                }
            }
            rs.context_menu(|ui| menu(ui));
        }
    });
    let inside = ui.input(|i| i.pointer.hover_pos()).map(|q| body.contains(q) && ui.clip_rect().contains(q)).unwrap_or(false);
    out.hovered = inside;
    if inside && DragAndDrop::has_payload_of_type::<Drag>(ui.ctx()) && top(ui, r) {
        p.rect_stroke(r, 3.0, Stroke::new(1.5_f32, acc2()), StrokeKind::Inside);
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(d) = DragAndDrop::take_payload::<Drag>(ui.ctx()) {
                out.drop = Some(((*d).clone(), drop_row));
            }
        }
    }
    if n == 0 {
        p.with_clip_rect(body).text(body.center(), Align2::CENTER_CENTER, "—", f(13.0), a(dim(), 0.4));
    }
    out
}
fn top(ui: &Ui, _r: Rect) -> bool {
    ui.input(|i| i.pointer.hover_pos()).map(|p| ui.ctx().layer_id_at(p).map(|l| l == ui.layer_id()).unwrap_or(true)).unwrap_or(false)
}
/// A dropped song landing on an area (deck, category...).
pub fn dropped(ui: &Ui, r: Rect) -> Option<Drag> {
    let p = ui.input(|i| i.pointer.hover_pos())?;
    if !r.contains(p) || !DragAndDrop::has_payload_of_type::<Drag>(ui.ctx()) || !top(ui, r) {
        return None;
    }
    ui.painter().rect_stroke(r, 4.0, Stroke::new(2.0_f32, acc2()), StrokeKind::Inside);
    if ui.input(|i| i.pointer.any_released()) {
        return DragAndDrop::take_payload::<Drag>(ui.ctx()).map(|d| (*d).clone());
    }
    None
}
