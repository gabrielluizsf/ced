//! Alinhamento do texto do terminal à grade de células.
use eframe::egui::{self, FontId};

/// Largura e altura da célula. A largura é arredondada para pixels inteiros porque o egui posiciona cada letra
/// de um trecho assim: sem isso o texto se afasta do cursor um pouco a cada letra.
pub fn cell_size(ctx: &egui::Context, font: &FontId) -> (f32, f32) {
    let ppp = ctx.pixels_per_point();
    let (w, h) = ctx.fonts(|f| (f.glyph_width(font, 'M'), f.row_height(font)));
    (((w * ppp).round() / ppp).max(1.0), h)
}

/// O caractere ocupa exatamente uma célula? Símbolos vindos de outra fonte (⏵, ✳, emoji) têm largura própria
/// e são desenhados sozinhos, para não empurrar o texto seguinte.
pub fn fits_cell(f: &egui::epaint::Fonts, font: &FontId, c: char) -> bool {
    c.is_ascii() || (f.glyph_width(font, c) - f.glyph_width(font, 'M')).abs() < 0.01
}
