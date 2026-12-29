//! `graph`: cartões ligados por curvas, com luz e pulsos no que está ativo. Arrastar move, a roda do mouse aproxima.

use super::graph_layout::place;
use super::render::{arr, b, color, paint_icon, s, UiEvent};
use crate::i18n::tr;
use crate::theme::Theme;
use eframe::egui::epaint::{CubicBezierShape, StrokeKind};
use eframe::egui::{self, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;

const CARD: Vec2 = Vec2::new(236.0, 72.0);
const COLUMN: f32 = 330.0;
const ROW: f32 = 96.0;
const ZOOM: std::ops::RangeInclusive<f32> = 0.25..=2.0;

/// `c` com a opacidade `a`, sem clarear a cor.
fn with_alpha(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a) }

/// Câmera: `center` é o ponto do grafo no meio da tela. `free`: o usuário mexeu, não enquadrar mais sozinho.
#[derive(Clone, Copy, Default)]
struct Camera { center: Pos2, zoom: f32, free: bool }

struct View { area: Rect, cam: Camera }

impl View {
    fn at(&self, p: Pos2) -> Pos2 { self.area.center() + (p - self.cam.center) * self.cam.zoom }
    fn back(&self, p: Pos2) -> Pos2 { self.cam.center + (p - self.area.center()) / self.cam.zoom }
    fn px(&self, v: f32) -> f32 { v * self.cam.zoom }
}

fn fit(area: Rect, bounds: Rect) -> Camera {
    let z = (area.width() / (bounds.width() + 70.0)).min(area.height() / (bounds.height() + 90.0));
    Camera { center: bounds.center(), zoom: z.clamp(*ZOOM.start(), 1.0), free: false }
}

/// Texto numa linha só, cortado com "…" em `width`.
fn line(ui: &Ui, pos: Pos2, text: &str, font: FontId, c: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos, g, c);
}

/// Curva entre dois cartões; a de volta passa por outro lado para não cobrir a de ida.
fn curve(v: &View, a: Pos2, z: Pos2, dashed: bool) -> [Pos2; 4] {
    let half = CARD / 2.0;
    let forward = z.x > a.x + 1.0;
    let back = z.x < a.x - 1.0;
    let lift = if dashed { 14.0 } else { 0.0 };
    let (p, q, bend) = if forward { (a + Vec2::new(half.x, lift), z + Vec2::new(-half.x, lift), Vec2::new((z.x - a.x - CARD.x).max(60.0) * 0.55, 0.0)) }
        else if back { (a + Vec2::new(-half.x, lift), z + Vec2::new(half.x, lift), Vec2::new(-(a.x - z.x - CARD.x).max(60.0) * 0.55, 0.0)) }
        else { (a + Vec2::new(half.x, 0.0), z + Vec2::new(half.x, 0.0), Vec2::new(60.0, 0.0)) };
    let end = if forward || back { q - bend } else { q + bend };
    [v.at(p), v.at(p + bend), v.at(end), v.at(q)]
}

fn edge(ui: &Ui, v: &View, points: [Pos2; 4], e: &Value, hot: bool, time: f32, t: &Theme) {
    let c = color(s(e, "color"), t).unwrap_or_else(|| t.c_dim());
    let pulse = b(e, "pulse", false);
    let alpha = if hot { 1.0 } else if pulse { 0.75 } else { 0.4 };
    let shape = |w: f32, c: Color32| CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::new(w, c));
    if pulse || hot { ui.painter().add(shape(6.0, with_alpha(c, 0.12))); }
    let base = shape(if hot { 2.4 } else { 1.6 }, with_alpha(c, alpha));
    if b(e, "dashed", false) {
        let flat = base.flatten(Some(0.5));
        ui.painter().extend(Shape::dashed_line(&flat, base.stroke_as(alpha, c), 6.0, 5.0));
    } else { ui.painter().add(base.clone()); }
    if pulse {
        for k in 0..3 {
            let p = base.sample((time * 0.45 + k as f32 / 3.0).fract());
            ui.painter().circle_filled(p, v.px(7.0).max(3.5), with_alpha(c, 0.18));
            ui.painter().circle_filled(p, v.px(2.8).max(1.6), c);
        }
    }
    let label = s(e, "label");
    if !label.is_empty() && v.cam.zoom > 0.4 {
        let at = base.sample(0.5);
        let g = ui.painter().layout_no_wrap(label.to_string(), FontId::monospace(10.5), if hot { t.c_bg() } else { c });
        let r = Rect::from_center_size(at, g.size() + Vec2::new(12.0, 5.0));
        ui.painter().rect(r, 4.0, if hot { c } else { t.c_panel() }, Stroke::new(1.0_f32, with_alpha(c, 0.7)), StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, c);
    }
}

trait StrokeAs { fn stroke_as(&self, alpha: f32, c: Color32) -> Stroke; }
impl StrokeAs for CubicBezierShape { fn stroke_as(&self, alpha: f32, c: Color32) -> Stroke { Stroke::new(self.stroke.width, with_alpha(c, alpha)) } }

/// Cantos em "L" em volta do cartão, como mira.
fn brackets(ui: &Ui, r: Rect, len: f32, st: Stroke) {
    for (p, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        ui.painter().line_segment([p, p + Vec2::new(len * dx, 0.0)], st);
        ui.painter().line_segment([p, p + Vec2::new(0.0, len * dy)], st);
    }
}

struct Look { selected: bool, hover: bool, time: f32 }

fn card(ui: &Ui, v: &View, r: Rect, n: &Value, look: Look, t: &Theme) {
    let c = color(s(n, "color"), t).unwrap_or_else(|| t.c_dim());
    let (pulse, faded) = (b(n, "pulse", false), b(n, "dim", false) && !look.selected && !look.hover);
    let round = v.px(9.0);
    let breath = if pulse { 0.5 + 0.5 * (look.time * 2.4).sin() } else { 0.0 };
    if pulse || look.selected {
        for k in 1..=4 { ui.painter().rect_filled(r.expand(v.px(3.0 * k as f32)), round + v.px(3.0 * k as f32), with_alpha(c, 0.05 + 0.05 * breath)); }
    }
    ui.painter().rect_filled(r, round, t.c_panel());
    ui.painter().rect_filled(r, round, with_alpha(c, if look.hover { 0.16 } else if pulse || look.selected { 0.10 } else { 0.03 }));
    ui.painter().rect_stroke(r, round, Stroke::new(if look.selected { 2.0_f32 } else { 1.2_f32 }, with_alpha(c, if faded { 0.3 } else if pulse || look.selected { 0.95 } else { 0.6 })), StrokeKind::Inside);
    if look.selected { brackets(ui, r.expand(v.px(7.0)), v.px(16.0), Stroke::new(2.0_f32, t.c_accent())); }
    // robô num anel; no que trabalha, um arco gira
    let hub = Pos2::new(r.left() + v.px(32.0), r.center().y);
    let ring = v.px(20.0);
    ui.painter().circle(hub, ring, with_alpha(c, 0.12), Stroke::new(1.0_f32, with_alpha(c, 0.45)));
    if pulse {
        let arc: Vec<Pos2> = (0..=14).map(|k| hub + Vec2::angled(look.time * 3.0 + k as f32 * 0.13) * ring).collect();
        ui.painter().add(Shape::line(arc, Stroke::new(2.4_f32, c)));
    }
    paint_icon(ui, hub, if s(n, "icon").is_empty() { "robot" } else { s(n, "icon") }, if faded { with_alpha(c, 0.7) } else { c }, v.px(24.0));
    let (x, w) = (r.left() + v.px(62.0), r.width() - v.px(72.0));
    let font = |size: f32, mono: bool| { let z = (v.px(size) * 2.0).round() / 2.0; if mono { FontId::monospace(z) } else { FontId::proportional(z) } };
    let fg = if faded { t.c_dim() } else { t.c_fg() };
    if v.cam.zoom < 0.45 { line(ui, Pos2::new(x, r.center().y - v.px(9.0)), s(n, "title"), font(16.0, false), fg, w); return; }
    line(ui, Pos2::new(x, r.top() + v.px(9.0)), s(n, "title"), font(13.5, false), fg, w);
    line(ui, Pos2::new(x, r.top() + v.px(28.0)), s(n, "subtitle"), font(11.0, true), if pulse { c } else { t.c_dim() }, w);
    line(ui, Pos2::new(x, r.top() + v.px(47.0)), s(n, "caption"), font(10.5, false), t.c_dim(), w);
}

/// Botões de enquadrar e aproximar, no canto.
fn controls(ui: &Ui, id: egui::Id, area: Rect, t: &Theme) -> Option<&'static str> {
    let mut hit = None;
    for (k, (icon, tip)) in [("plus", tr("Zoom in")), ("minus", tr("Zoom out")), ("maximize", tr("Fit everything"))].into_iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(area.right() - 38.0, area.top() + 10.0 + k as f32 * 31.0), Vec2::splat(28.0));
        let resp = ui.interact(r, id.with(icon), Sense::click()).on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().rect(r, 5.0, if resp.hovered() { t.c_hover() } else { t.c_panel() }, Stroke::new(1.0_f32, t.c_line()), StrokeKind::Inside);
        paint_icon(ui, r.center(), icon, if resp.hovered() { t.c_fg() } else { t.c_dim() }, 15.0);
        if resp.clicked() { hit = Some(icon); }
    }
    hit
}

pub fn show(ui: &mut Ui, n: &Value, t: &Theme, out: &mut Vec<UiEvent>) {
    let nodes = arr(n, "nodes");
    let (area, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::new(80.0, 80.0)), Sense::click_and_drag());
    let id = ui.id().with(("graph", s(n, "id")));
    let ids: Vec<(&str, Option<&str>)> = nodes.iter().map(|x| (s(x, "id"), Some(s(x, "parent")).filter(|p| !p.is_empty()))).collect();
    // um agente novo empurra os outros: eles deslizam até o lugar
    let places: Vec<Pos2> = place(&ids).iter().zip(&ids).map(|((x, y), (nid, _))| Pos2::new(ui.ctx().animate_value_with_time(id.with((nid, "x")), x * COLUMN, 0.35), ui.ctx().animate_value_with_time(id.with((nid, "y")), y * ROW, 0.35))).collect();
    let bounds = places.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_center_size(*p, CARD)));
    let mut cam = ui.data(|d| d.get_temp::<Camera>(id)).unwrap_or_default();
    if (!cam.free || cam.zoom <= 0.0) && !places.is_empty() { cam = fit(area, bounds); }
    if cam.zoom <= 0.0 { cam.zoom = 1.0; }

    if resp.dragged() { cam.center -= resp.drag_delta() / cam.zoom; cam.free = true; }
    let zoom_at = |cam: &mut Camera, at: Pos2, k: f32| {
        let before = View { area, cam: *cam }.back(at);
        cam.zoom = (cam.zoom * k).clamp(*ZOOM.start(), *ZOOM.end());
        cam.center += before - View { area, cam: *cam }.back(at);
        cam.free = true;
    };
    let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer());
    if let Some(p) = pointer {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let k = (scroll * 0.0025).exp() * pinch;
        if (k - 1.0).abs() > 0.0005 { zoom_at(&mut cam, p, k); }
    }

    let v = View { area, cam };
    let clip = ui.clip_rect();
    ui.set_clip_rect(area.intersect(clip));
    super::graph_backdrop::paint(ui, id.with("dots"), v.area, v.px(32.0) * if v.cam.zoom < 0.5 { 2.0 } else { 1.0 }, v.at(Pos2::ZERO), t.c_bg(), with_alpha(t.c_accent(), 0.28));
    // volta ao zero a cada hora: em f32 a animação ficaria aos saltos depois de dias aberta
    let time = (ui.input(|i| i.time) % 3600.0) as f32;
    let index: HashMap<&str, usize> = ids.iter().enumerate().map(|(i, x)| (x.0, i)).collect();
    let rects: Vec<Rect> = places.iter().map(|p| Rect::from_center_size(v.at(*p), CARD * cam.zoom)).collect();
    let over_node = pointer.and_then(|p| rects.iter().rposition(|r| r.contains(p)));

    let selected = s(n, "selected");
    let mut over_edge = None;
    let edges: Vec<(&Value, [Pos2; 4])> = arr(n, "edges").iter().filter_map(|e| Some((e, curve(&v, places[*index.get(s(e, "from"))?], places[*index.get(s(e, "to"))?], b(e, "dashed", false))))).collect();
    if let (Some(p), None) = (pointer, over_node) {
        let near = |q: &[Pos2; 4]| { let c = CubicBezierShape::from_points_stroke(*q, false, Color32::TRANSPARENT, Stroke::NONE); (0..=24).map(|k| c.sample(k as f32 / 24.0).distance(p)).fold(f32::MAX, f32::min) };
        over_edge = edges.iter().enumerate().map(|(i, e)| (i, near(&e.1))).filter(|x| x.1 < 12.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
    }
    for (i, (e, q)) in edges.iter().enumerate() { edge(ui, &v, *q, e, over_edge == Some(i) || b(e, "selected", false), time, t); }
    for (i, x) in nodes.iter().enumerate() {
        if rects[i].expand(20.0).intersects(area) { card(ui, &v, rects[i], x, Look { selected: !selected.is_empty() && ids[i].0 == selected, hover: over_node == Some(i), time }, t); }
    }

    let control = controls(ui, id, area, t);
    match control {
        Some("plus") => zoom_at(&mut cam, area.center(), 1.25),
        Some("minus") => zoom_at(&mut cam, area.center(), 0.8),
        Some(_) => cam.free = false,
        None if resp.clicked() => match (over_node, over_edge) {
            (Some(i), _) if !s(n, "action").is_empty() => out.push(UiEvent { action: s(n, "action").into(), payload: json!({ "id": ids[i].0 }), confirm: None }),
            (None, Some(i)) if !s(n, "edgeAction").is_empty() => out.push(UiEvent { action: s(n, "edgeAction").into(), payload: json!({ "from": s(edges[i].0, "from"), "to": s(edges[i].0, "to") }), confirm: None }),
            (None, None) if !s(n, "action").is_empty() => out.push(UiEvent { action: s(n, "action").into(), payload: json!({ "id": "" }), confirm: None }),
            _ => {}
        },
        None => {}
    }
    ui.set_clip_rect(clip);
    if over_node.is_some() || over_edge.is_some() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); } else if resp.dragged() { ui.ctx().set_cursor_icon(CursorIcon::Grabbing); }
    ui.data_mut(|d| d.insert_temp(id, cam));
    if nodes.iter().chain(arr(n, "edges")).any(|x| b(x, "pulse", false)) { crate::motion::animate(ui.ctx()); }
}
