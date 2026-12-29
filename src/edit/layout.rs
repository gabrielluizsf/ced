//! Uma linha montada pelo egui na largura da janela, e a conversão entre colunas e pontos dela.
use super::{buffer::Buffer, wrap::Rows};
use eframe::egui::{text::CCursor, text::LayoutJob, Color32, FontId, Galley, Ui};
use std::sync::Arc;

pub struct Layout<'a> { pub ui: &'a Ui, pub font: &'a FontId, pub wrap: f32 }

impl Layout<'_> {
    pub fn galley(&self, line: &str) -> Arc<Galley> {
        self.ui.fonts(|f| f.layout_job(LayoutJob::simple(line.to_string(), self.font.clone(), Color32::WHITE, self.wrap)))
    }
    pub fn sync(&self, rows: &mut Rows, b: &Buffer) { self.ui.fonts(|f| rows.update(b, f, self.font, self.wrap)); }
}

pub fn cursor(g: &Galley, col: usize, hug: bool) -> eframe::egui::epaint::text::cursor::Cursor { g.from_ccursor(CCursor { index: col, prefer_next_row: !hug }) }

/// Coluna mais próxima de `x` numa fileira da linha, e se ela é o fim de uma fileira quebrada.
pub fn column(g: &Galley, row: usize, x: f32) -> (usize, bool) {
    let row = row.min(g.rows.len() - 1);
    let before: usize = g.rows[..row].iter().map(|r| r.char_count_excluding_newline()).sum();
    let c = g.rows[row].char_at(x);
    (before + c, row + 1 < g.rows.len() && c == g.rows[row].char_count_excluding_newline())
}
