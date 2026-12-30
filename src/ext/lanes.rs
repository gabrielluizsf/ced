//! Árvore de ramos ao lado de uma lista (`lead.kind = "lanes"`): cada linha desenha o seu pedaço,
//! e os pedaços se encontram na divisa entre uma linha e outra.

use super::render::{arr, b, color, f, s};
use crate::theme::Theme;
use eframe::egui::{self, epaint::CubicBezierShape, Color32, Pos2, Rect, Stroke, Ui};
use serde_json::Value;

const STEP: f32 = 14.0;
/// Colunas além desta ficam por cima da última: o texto precisa caber.
const MAX_LANES: f32 = 12.0;

fn lane_x(left: f32, lane: f32) -> f32 { left + 14.0 + lane.clamp(0.0, MAX_LANES - 1.0) * STEP }

/// Largura ocupada, igual em todas as linhas da lista (`lanes` = total de colunas).
pub(super) fn width(v: &Value) -> f32 { 14.0 + f(v, "lanes").unwrap_or(1.0).clamp(1.0, MAX_LANES) * STEP }

fn tint(v: &Value, t: &Theme) -> Color32 { color(s(v, "color"), t).unwrap_or_else(|| t.c_dim()) }

/// Linhas que só passam, ao lado do detalhe aberto entre dois commits.
pub(super) fn rail(ui: &Ui, rect: Rect, v: &Value, t: &Theme) {
    let bottom = rect.bottom() + ui.spacing().item_spacing.y;
    for l in arr(v, "lines") {
        ui.painter().vline(lane_x(rect.left(), f(l, "to").unwrap_or(0.0)), rect.top()..=bottom, Stroke::new(2.0_f32, tint(l, t)));
    }
}

pub(super) fn paint(ui: &Ui, rect: Rect, v: &Value, t: &Theme) {
    let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom() + ui.spacing().item_spacing.y);
    for l in arr(v, "lines") {
        let (x0, x1) = (lane_x(rect.left(), f(l, "from").unwrap_or(0.0)), lane_x(rect.left(), f(l, "to").unwrap_or(0.0)));
        let (y0, y1) = match s(l, "part") { "in" => (top, mid), "out" => (mid, bottom), _ => (top, bottom) };
        let stroke = Stroke::new(2.0_f32, tint(l, t));
        if x0 == x1 { ui.painter().vline(x0, y0..=y1, stroke); continue; }
        let half = (y0 + y1) / 2.0;
        let points = [Pos2::new(x0, y0), Pos2::new(x0, half), Pos2::new(x1, half), Pos2::new(x1, y1)];
        ui.painter().add(egui::Shape::CubicBezier(CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke)));
    }
    let at = Pos2::new(lane_x(rect.left(), f(v, "lane").unwrap_or(0.0)), mid);
    let c = tint(v, t);
    ui.painter().circle_filled(at, 6.5, t.c_bg());
    if b(v, "hollow", false) { ui.painter().circle_stroke(at, 4.0, Stroke::new(2.0_f32, c)); } else { ui.painter().circle_filled(at, 4.5, c); }
    if b(v, "ring", false) { ui.painter().circle_stroke(at, 7.5, Stroke::new(1.5_f32, c)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn width_follows_the_lanes_and_is_limited() {
        assert!(width(&json!({"lanes": 3})) > width(&json!({"lanes": 1})));
        assert_eq!(width(&json!({"lanes": 0})), width(&json!({})));
        assert_eq!(width(&json!({"lanes": 1e12})), 14.0 + MAX_LANES * STEP);
        assert!(lane_x(0.0, 1e12) < width(&json!({"lanes": 1e12})));
    }
}
