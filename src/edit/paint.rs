//! Desenho das linhas visíveis: guarda as que já estão prontas e pinta a seleção.
use super::{layout, Sel};
use eframe::egui::{emath::GuiRounding, epaint::Mesh, pos2, Color32, Galley, Painter, Pos2, Rect, Shape, Ui};
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::Arc;

/// Linhas prontas do último quadro. Valem enquanto nada que as muda muda.
#[derive(Default)]
pub struct Cache { key: u64, fill: f32, rows: HashMap<usize, Arc<Galley>> }

impl Cache {
    pub fn keep(&mut self, ui: &Ui, key: u64, visible: &RangeInclusive<usize>) {
        // o egui refaz a imagem das letras quando ela enche: linhas antigas apontariam para o lugar errado
        let fill = ui.fonts(|f| f.font_atlas_fill_ratio());
        if self.key != key || fill < self.fill { self.rows.clear(); }
        (self.key, self.fill) = (key, fill);
        self.rows.retain(|l, _| visible.contains(l));
    }
    pub fn line(&mut self, l: usize, make: impl FnOnce() -> Arc<Galley>) -> Arc<Galley> { self.rows.entry(l).or_insert_with(make).clone() }
}

/// Retângulos da seleção numa linha. `more`: ela continua na linha seguinte.
pub fn selection(p: &Painter, g: &Galley, at: Pos2, line: usize, sel: &Sel, color: Color32) {
    let (lo, hi) = sel.sorted();
    if lo == hi || line < lo.0 || line > hi.0 { return; }
    let more = line < hi.0;
    let a = if line == lo.0 { layout::cursor(g, lo.1, false).rcursor } else { Default::default() };
    let b = if more { g.end_rcursor() } else { layout::cursor(g, hi.1, true).rcursor };
    // as letras são encostadas no ponto inteiro da tela; a seleção acompanha
    let at = at.round_to_pixels(p.pixels_per_point());
    let mut mesh = Mesh::default();
    for r in a.row..=b.row {
        let row = &g.rows[r];
        let left = if r == a.row { row.x_offset(a.column) } else { row.rect.left() };
        let right = if r < b.row { row.rect.right() } else if more { row.rect.right() + row.height() / 2.0 } else { row.x_offset(b.column) };
        mesh.add_colored_rect(Rect::from_min_max(pos2(left, row.min_y()), pos2(right, row.max_y())).translate(at.to_vec2()), color);
    }
    p.add(Shape::mesh(mesh));
}
