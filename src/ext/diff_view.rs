//! `ced.diff`: antes e depois de um texto, lado a lado ou numa coluna. Só as linhas visíveis são desenhadas.

use super::render::{arr, b, f, s};
use crate::theme::{mixc, with_alpha, Theme};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use std::ops::Range;

const ROW: f32 = 18.0;
const NUM: f32 = 44.0;
const PAD: f32 = 6.0;
const MAX_CHARS: usize = 600;

/// Uma linha só, sem controles, com no máximo `max` letras; diz também se algo ficou de fora.
fn clip(text: &str, max: usize) -> (String, bool) {
    let mut out = String::new();
    let mut len = 0;
    for c in text.chars() {
        let (c, n) = match c { '\t' => (' ', 4), c if c.is_control() => (' ', 1), c => (c, 1) };
        for _ in 0..n {
            if len == max { out.pop(); if max > 0 { out.push('…'); } return (out, true); }
            out.push(c);
            len += 1;
        }
    }
    (out, false)
}

/// Linhas que aparecem na janela `[top, top + height]` do conteúdo.
fn visible(top: f32, height: f32, total: usize) -> Range<usize> {
    let first = ((top.max(0.0) / ROW) as usize).min(total);
    first..(first + (height / ROW).ceil() as usize + 1).min(total)
}

fn number(row: &Value, k: &str) -> String { row.get(k).and_then(Value::as_u64).map_or(String::new(), |n| n.to_string()) }

pub fn show(ui: &mut Ui, n: &Value, t: &Theme) {
    let rows = arr(n, "rows");
    let split = b(n, "split", false);
    let font = FontId::monospace(12.0);
    let cw = ui.fonts(|fonts| fonts.glyph_width(&font, '0')).max(1.0);
    let max_h = if s(n, "height") == "fill" { ui.available_height().max(80.0) } else { f(n, "height").unwrap_or(300.0).max(80.0) };
    // lado a lado cada metade cabe na tela; numa coluna só, rola para o lado até a linha mais longa
    let wanted = if split { 0.0 } else {
        let longest = rows.iter().map(|r| s(r, "l").chars().take(MAX_CHARS).count()).max().unwrap_or(0);
        2.0 * NUM + longest as f32 * cw + 2.0 * PAD
    };
    // um título por coluna (antes e depois), preso no alto
    let titles = arr(n, "headers");
    let head = if titles.is_empty() { 0.0 } else { ROW };
    let (del, add) = (mixc(t.bg, t.err, 0.22), mixc(t.bg, "#3fb950", 0.2));
    ui.push_id(("diff", s(n, "id")), |ui| {
        egui::ScrollArea::both().auto_shrink([false, false]).max_height(max_h).show_viewport(ui, |ui, view| {
            let size = Vec2::new(wanted.max(view.width()), rows.len() as f32 * ROW + head);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
            let clip_rect = ui.clip_rect();
            let painter = ui.painter();
            let write = |area: Rect, text: &str, color: Color32| {
                let max = ((area.width() - 2.0 * PAD) / cw) as usize;
                painter.with_clip_rect(area.intersect(clip_rect)).text(Pos2::new(area.left() + PAD, area.center().y), Align2::LEFT_CENTER, clip(text, max).0, font.clone(), color);
            };
            let half = size.x / 2.0;
            let mut hidden = None;
            for r in visible(view.min.y - head, view.height(), rows.len()) {
                let row = &rows[r];
                let y = rect.top() + head + r as f32 * ROW;
                let span = |x: f32, w: f32| Rect::from_min_size(Pos2::new(rect.left() + x, y), Vec2::new(w, ROW));
                let kind = s(row, "k");
                if kind == "gap" {
                    painter.rect_filled(span(0.0, size.x), 0.0, mixc(t.bg, t.fg, 0.07));
                    write(span(0.0, size.x), s(row, "l"), t.c_dim());
                    continue;
                }
                // (começo, largura, fundo, colunas de número, texto) de cada lado
                let sides: &[(f32, f32, Option<Color32>, &[&str], &str)] = &if split {
                    [(0.0, half, matches!(kind, "del" | "chg").then_some(del), &["a"][..], "l"), (half, half, matches!(kind, "add" | "chg").then_some(add), &["b"][..], "r")]
                } else {
                    let bg = match kind { "del" => Some(del), "add" => Some(add), _ => None };
                    [(0.0, size.x, bg, &["a", "b"][..], "l"), (0.0, 0.0, None, &[][..], "")]
                };
                for &(x, w, bg, numbers, key) in sides.iter().filter(|side| side.1 > 0.0) {
                    if let Some(bg) = bg { painter.rect_filled(span(x, w), 0.0, bg); }
                    for (i, k) in numbers.iter().enumerate() { write(span(x + i as f32 * NUM, NUM), &number(row, k), with_alpha(t.c_dim(), 0.7)); }
                    let skip = numbers.len() as f32 * NUM;
                    let area = span(x + skip, (w - skip).max(0.0));
                    let text = s(row, key);
                    write(area, text, t.c_fg());
                    if resp.hover_pos().is_some_and(|p| area.contains(p)) && clip(text, ((area.width() - 2.0 * PAD) / cw) as usize).1 { hidden = Some(text); }
                }
            }
            if split { painter.vline(rect.left() + half, rect.y_range(), Stroke::new(1.0_f32, with_alpha(t.c_dim(), 0.4))); }
            if head > 0.0 {
                let top = rect.top() + view.min.y;
                painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(size.x, head)), 0.0, mixc(t.bg, t.fg, 0.1));
                for (i, title) in titles.iter().take(2).enumerate() {
                    write(Rect::from_min_size(Pos2::new(rect.left() + i as f32 * half, top), Vec2::new(half, head)), title.as_str().unwrap_or(""), t.c_accent());
                }
            }
            // a linha que não coube aparece inteira sob o mouse
            if let Some(text) = hidden {
                let full = clip(text, MAX_CHARS).0;
                resp.on_hover_ui_at_pointer(|ui| { ui.set_max_width(520.0); ui.label(egui::RichText::new(full).font(font.clone())); });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draw(tree: &Value) -> usize {
        let ctx = egui::Context::default();
        let mut shapes = 0;
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))), ..Default::default() };
            let out = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| show(ui, tree, crate::theme::theme_at(0))); });
            shapes = out.shapes.len();
        }
        shapes
    }

    #[test]
    fn only_the_visible_rows_are_drawn() {
        assert_eq!(visible(ROW * 500.0, ROW * 10.0, 1000), 500..511);
        assert_eq!(visible(ROW * 5000.0, 200.0, 10), 10..10);
        let rows: Vec<Value> = (0..5000).map(|i| json!({"k": "chg", "a": i, "b": i, "l": "x", "r": "y"})).collect();
        for split in [true, false] {
            let shapes = draw(&json!({"t": "diff", "id": "d", "rows": rows, "split": split, "height": "fill", "headers": ["Before", "After"]}));
            assert!(shapes < 300, "{shapes}");
        }
    }

    #[test]
    fn broken_data_does_not_panic_and_lines_are_clipped() {
        for bad in [json!({}), json!({"rows": [1, null, {"k": "gap"}, {"a": -1, "l": 5}], "split": true, "height": -3})] { draw(&bad); }
        assert_eq!(clip("a\tb\u{7}", 20), ("a    b ".to_string(), false));
        assert_eq!(clip("abcdef", 4), ("abc…".to_string(), true));
        assert_eq!(clip("abc", 0), (String::new(), true));
    }
}
