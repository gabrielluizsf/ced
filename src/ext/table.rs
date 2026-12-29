//! `ced.table`: tabela de dados com cabeçalho fixo. Só o que está visível é desenhado.

use super::render::{arr, f, s};
use crate::theme::{mixc, with_alpha, Theme};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use std::borrow::Cow;
use std::ops::Range;

const ROW: f32 = 22.0;
const HEAD: f32 = 24.0;
const PAD: f32 = 8.0;
/// Linhas olhadas para escolher a largura de cada coluna.
const SAMPLE: usize = 100;
const MIN_CHARS: usize = 6;
const MAX_CHARS: usize = 40;
const MAX_HOVER: usize = 4000;

/// Texto de uma célula; `None` = NULL.
fn cell(v: Option<&Value>) -> Option<Cow<'_, str>> {
    match v { None | Some(Value::Null) => None, Some(Value::String(s)) => Some(Cow::Borrowed(s)), Some(o) => Some(Cow::Owned(o.to_string())) }
}

/// No máximo `max` letras numa linha só; o segundo valor diz se algo ficou de fora.
fn clip(text: &str, max: usize) -> (String, bool) {
    let mut chars = text.chars();
    let mut out: String = chars.by_ref().take(max).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let cut = chars.next().is_some();
    if cut { out.pop(); out.push('…'); }
    (out, cut || text.chars().any(char::is_control))
}

/// Linhas que aparecem na janela `[top, top + height]` do conteúdo.
fn visible(top: f32, height: f32, total: usize) -> Range<usize> {
    let first = ((top.max(0.0) / ROW) as usize).min(total);
    first..(first + (height / ROW).ceil() as usize + 1).min(total)
}

pub fn show(ui: &mut Ui, n: &Value, t: &Theme) {
    let (cols, rows) = (arr(n, "columns"), arr(n, "rows"));
    if cols.is_empty() { return; }
    let font = FontId::monospace(12.0);
    let cw = ui.fonts(|fonts| fonts.glyph_width(&font, '0')).max(1.0);
    // bordas esquerdas das colunas; a última é a largura total
    let mut edges = vec![0.0_f32];
    for c in 0..cols.len() {
        let longest = rows.iter().take(SAMPLE).map(|r| cell(r.get(c)).map_or(4, |v| v.chars().take(MAX_CHARS).count()))
            .chain([cell(cols.get(c)).map_or(0, |v| v.chars().take(MAX_CHARS).count())]).max().unwrap_or(0);
        edges.push(edges[c] + longest.clamp(MIN_CHARS, MAX_CHARS) as f32 * cw + 2.0 * PAD);
    }
    let size = Vec2::new(edges[cols.len()], HEAD + rows.len() as f32 * ROW);
    let height = match s(n, "height") { "fill" => ui.available_height(), _ => f(n, "height").unwrap_or(300.0) }.max(HEAD + ROW);
    let fill = s(n, "height") == "fill";
    ui.push_id(("table", s(n, "id")), |ui| {
        egui::ScrollArea::both().max_height(height).auto_shrink([false, !fill]).show_viewport(ui, |ui, view| {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let painter = ui.painter();
            let clip_rect = ui.clip_rect();
            let shown: Vec<usize> = (0..cols.len()).filter(|&c| edges[c + 1] >= view.min.x && edges[c] <= view.max.x).collect();
            let text_in = |c: usize, y: f32, h: f32, text: &str, color| {
                let area = Rect::from_min_max(Pos2::new(rect.left() + edges[c], y), Pos2::new(rect.left() + edges[c + 1], y + h));
                let max = ((area.width() - 2.0 * PAD) / cw + 0.5) as usize;
                painter.with_clip_rect(area.intersect(clip_rect)).text(Pos2::new(area.left() + PAD, area.center().y), Align2::LEFT_CENTER, clip(text, max).0, font.clone(), color);
            };
            let null = with_alpha(t.c_dim(), 0.6);
            let body = rect.top() + HEAD;
            for r in visible(view.min.y, view.height(), rows.len()) {
                let y = body + r as f32 * ROW;
                if r % 2 == 1 { painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(size.x, ROW)), 0.0, mixc(t.bg, t.fg, 0.04)); }
                for &c in &shown {
                    match cell(rows[r].get(c)) { Some(v) => text_in(c, y, ROW, &v, t.c_fg()), None => text_in(c, y, ROW, "NULL", null) }
                }
            }
            // cabeçalho preso ao topo da área visível
            let top = rect.top() + view.min.y;
            painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(size.x.max(view.width()), HEAD)), 0.0, mixc(t.bg, t.fg, 0.1));
            for &c in &shown { text_in(c, top, HEAD, &cell(cols.get(c)).unwrap_or_default(), t.c_accent()); }
            painter.hline(rect.left()..=rect.left() + size.x, top + HEAD, Stroke::new(1.0_f32, with_alpha(t.c_dim(), 0.5)));

            // a célula sob o mouse
            let at = |p: Pos2| {
                if p.y < top + HEAD || p.y < body { return None; }
                let r = ((p.y - body) / ROW) as usize;
                let c = edges.windows(2).position(|e| p.x >= rect.left() + e[0] && p.x < rect.left() + e[1])?;
                (r < rows.len()).then_some((r, c))
            };
            let Some((r, c)) = resp.hover_pos().and_then(at) else { return };
            let area = Rect::from_min_size(Pos2::new(rect.left() + edges[c], body + r as f32 * ROW), Vec2::new(edges[c + 1] - edges[c], ROW));
            painter.with_clip_rect(clip_rect).rect_stroke(area, 2.0, Stroke::new(1.0_f32, t.c_accent()), egui::StrokeKind::Inside);
            let Some(value) = cell(rows[r].get(c)) else { return };
            if resp.clicked() { ui.ctx().copy_text(value.to_string()); }
            if clip(&value, ((area.width() - 2.0 * PAD) / cw + 0.5) as usize).1 {
                let mut full: String = value.chars().take(MAX_HOVER).collect();
                if full.len() < value.len() { full.push('…'); }
                resp.on_hover_ui_at_pointer(|ui| { ui.set_max_width(520.0); ui.label(egui::RichText::new(full).font(font.clone())); });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_visible_rows_are_drawn() {
        assert_eq!(visible(0.0, 220.0, 1000), 0..11);
        assert_eq!(visible(ROW * 500.0, 220.0, 1000), 500..511);
        assert_eq!(visible(ROW * 5000.0, 220.0, 10), 10..10);
        assert_eq!(visible(0.0, 220.0, 0), 0..0);
    }

    #[test]
    fn long_and_multiline_values_are_clipped_to_one_line() {
        assert_eq!(clip("abc", 3), ("abc".to_string(), false));
        assert_eq!(clip("abcdef", 4), ("abc…".to_string(), true));
        assert_eq!(clip("a\nb", 10), ("a b".to_string(), true));
        assert_eq!(cell(Some(&Value::Null)), None);
        assert_eq!(cell(None), None);
    }
}
