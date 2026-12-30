//! Linhas em árvore de `item`: recuo por nível (`depth`), guias verticais e a seta de abrir/fechar (`fold`).

use super::render::{f, paint_icon, s};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{Pos2, Rect, Stroke, Ui};
use serde_json::Value;

const STEP: f32 = 16.0;
/// Daqui em diante o recuo para de crescer: o nome precisa caber.
const MAX_DEPTH: f32 = 16.0;

fn depth(n: &Value) -> f32 { f(n, "depth").unwrap_or(0.0).clamp(0.0, MAX_DEPTH).floor() }

pub(super) fn indent(n: &Value) -> f32 { depth(n) * STEP }

/// Guias dos níveis acima e a seta da pasta, centrada em `cx`.
pub(super) fn paint(ui: &Ui, rect: Rect, cx: f32, n: &Value, t: &Theme) {
    // a guia atravessa o espaço até a próxima linha, para não ficar tracejada
    let bottom = rect.bottom() + ui.spacing().item_spacing.y;
    for k in 0..depth(n) as usize {
        ui.painter().vline(rect.left() + 16.0 + k as f32 * STEP, rect.top()..=bottom, Stroke::new(1.0_f32, with_alpha(t.c_dim(), 0.3)));
    }
    let icon = match s(n, "fold") { "open" => "chevron-down", "closed" => "chevron-right", _ => return };
    paint_icon(ui, Pos2::new(cx, rect.center().y), icon, t.c_dim(), 12.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn indent_grows_by_level_and_is_limited() {
        assert_eq!(indent(&json!({})), 0.0);
        assert_eq!(indent(&json!({"depth": 2})), 2.0 * STEP);
        for bad in [json!({"depth": -5}), json!({"depth": "x"})] { assert_eq!(indent(&bad), 0.0); }
        assert_eq!(indent(&json!({"depth": 1e12})), MAX_DEPTH * STEP);
    }
}
