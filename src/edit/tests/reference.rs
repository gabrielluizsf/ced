//! O editor antigo, sobre o campo do egui, como era antes do campo próprio.
use super::old;
use crate::edit::view::diag_color;
use crate::highlight::{build_job, Highlighter, Runs, Underline};
use crate::lsp::{char_col, Diag};
use crate::theme::{with_alpha, Theme};
use crate::ui::take_key;
use eframe::egui::{self, text::{CCursor, CCursorRange}, Align2, FontId, Id, Key, Pos2, Rect, Stroke, Vec2};
use std::sync::Arc;

pub struct Old { pub text: String, pub path: String, pub unit: &'static str, pub diags: Vec<Diag>, pub colors: Option<(String, Runs)> }

fn diag_range(text: &str, d: &Diag) -> (usize, usize) {
    let c = |line: usize, col: usize| old::char_idx(text, line, char_col(old::line_text(text, line), col));
    let (a, b) = (c(d.l1, d.c1), c(d.l2, d.c2));
    (a, if b <= a { a + 1 } else { b })
}

pub fn selection(ctx: &egui::Context, id: Id) -> (usize, usize) {
    egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()).map_or((0, 0), |r| (r.secondary.index, r.primary.index))
}

pub fn select(ctx: &egui::Context, id: Id, tail: usize, head: usize) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(tail), CCursor::new(head))));
    st.store(ctx, id);
}

fn edit(ctx: &egui::Context, id: Id, text: &mut String, f: impl FnOnce(&mut String, usize, usize) -> (usize, usize)) {
    let (a, b) = selection(ctx, id);
    let n = text.chars().count();
    let (na, nb) = f(text, a.min(b).min(n), a.max(b).min(n));
    select(ctx, id, na, nb);
}

fn keys(ctx: &egui::Context, d: &mut Old, id: Id) {
    let unit = d.unit;
    if take_key(ctx, Key::Enter, false, false, false) {
        edit(ctx, id, &mut d.text, |t, lo, hi| {
            let ins = old::newline_with_indent(t, lo);
            old::replace_chars(t, lo, hi, &ins);
            let p = lo + ins.chars().count();
            (p, p)
        });
    }
    let back = take_key(ctx, Key::Tab, false, true, false);
    if back || take_key(ctx, Key::Tab, false, false, false) {
        edit(ctx, id, &mut d.text, |t, lo, hi| {
            let multi = old::line_col(t, lo).0 != old::line_col(t, hi).0;
            if back || multi { old::indent_lines(t, lo, hi, unit, back) }
            else { old::replace_chars(t, lo, hi, unit); let p = lo + unit.chars().count(); (p, p) }
        });
    }
}

pub fn show(ui: &mut egui::Ui, d: &mut Old, id: Id, t: &'static Theme, hl: &Highlighter, font: &FontId) {
    let (char_w, row_h) = ui.fonts(|f| (f.glyph_width(font, '0'), f.row_height(font)));
    keys(ui.ctx(), d, id);
    let gutter_w = old::line_count(&d.text).to_string().len().max(3) as f32 * char_w + 22.0;
    let avail = ui.available_size();
    let Old { text, path, diags, colors, .. } = d;
    egui::ScrollArea::both().id_salt(("ed-scroll", id)).auto_shrink(false).show_viewport(ui, |ui, viewport| {
        let origin = ui.cursor().min;
        let line_bg = ui.painter().add(egui::Shape::Noop);
        let mut layouter = |ui: &egui::Ui, txt: &str, wrap: f32| -> Arc<egui::Galley> {
            let marks: Vec<Underline> = diags.iter().map(|g| {
                let (a, b) = diag_range(txt, g);
                Underline { start: old::char_to_byte(txt, a), end: old::char_to_byte(txt, b), color: diag_color(g.sev, t) }
            }).collect();
            if colors.as_ref().is_none_or(|c| c.0 != txt) { *colors = Some((txt.into(), hl.colors(txt, path, t))); }
            ui.fonts(|f| f.layout_job(build_job(txt, &colors.as_ref().unwrap().1, &marks, font, wrap)))
        };
        let out = egui::TextEdit::multiline(text)
            .id(id).font(font.clone()).frame(false).lock_focus(true)
            .desired_width(f32::INFINITY).min_size(Vec2::new(avail.x - 4.0, avail.y - 4.0))
            .margin(egui::Margin { left: (gutter_w + 8.0) as i8, right: 12, top: 4, bottom: 40 })
            .layouter(&mut layouter).show(ui);
        let cur = out.cursor_range.map(|r| r.primary);
        if let Some(c) = cur {
            let top_left = out.galley_pos + out.galley.pos_from_cursor(&c).min.to_vec2();
            ui.painter().set(line_bg, egui::Shape::rect_filled(Rect::from_min_size(Pos2::new(origin.x + viewport.min.x + gutter_w, top_left.y), Vec2::new(viewport.width(), row_h)), 0.0, crate::theme::mixc(t.bg, t.accent, 0.07)));
        }
        let gx = origin.x + viewport.min.x;
        let grect = Rect::from_min_max(Pos2::new(gx, origin.y + viewport.min.y), Pos2::new(gx + gutter_w, origin.y + viewport.max.y));
        ui.painter().rect_filled(grect, 0.0, t.c_bg());
        ui.painter().vline(grect.right() - 0.5, grect.y_range(), Stroke::new(1.0_f32, t.c_line()));
        let cur_line = cur.map(|c| old::line_col(text, c.ccursor.index).0);
        let (mut ln, mut new_line) = (0, true);
        for pr in &out.galley.rows {
            let y = out.galley_pos.y + pr.rect.min.y;
            if new_line {
                if y + row_h >= grect.top() && y <= grect.bottom() {
                    ui.painter().text(Pos2::new(grect.right() - 10.0, y + row_h / 2.0), Align2::RIGHT_CENTER, (ln + 1).to_string(), font.clone(), if cur_line == Some(ln) { t.c_fg() } else { with_alpha(t.c_dim(), 0.8) });
                    if let Some(g) = diags.iter().filter(|g| g.l1 == ln).map(|g| g.sev).min() { ui.painter().circle_filled(Pos2::new(grect.left() + 7.0, y + row_h / 2.0), 3.0, diag_color(g, t)); }
                }
                ln += 1;
            }
            new_line = pr.ends_with_newline;
        }
    });
}
