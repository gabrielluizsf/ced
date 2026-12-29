//! Pontinhos do fundo do grafo, presos a ele. São centenas e quase nunca mudam: a malha fica pronta entre os
//! quadros da animação e só é refeita quando o grafo se move, a janela muda de tamanho ou o tema troca.
use eframe::egui::epaint::{Mesh, RectShape, Tessellator};
use eframe::egui::{Color32, Id, Pos2, Rect, Shape, Ui, Vec2};
use std::sync::Arc;

type Key = (Rect, f32, Pos2, Color32, f32);

pub fn dots(area: Rect, step: f32, origin: Pos2) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut y = area.top() + (origin.y - area.top()).rem_euclid(step);
    while y < area.bottom() {
        let mut x = area.left() + (origin.x - area.left()).rem_euclid(step);
        while x < area.right() { out.push(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(1.6))); x += step; }
        y += step;
    }
    out
}

pub fn paint(ui: &Ui, id: Id, area: Rect, step: f32, origin: Pos2, back: Color32, c: Color32) {
    ui.painter().rect_filled(area, 0.0, back);
    let key: Key = (area, step, origin, c, ui.ctx().pixels_per_point());
    let mesh = ui.data(|d| d.get_temp::<(Key, Arc<Mesh>)>(id)).filter(|x| x.0 == key).map(|x| x.1).unwrap_or_else(|| {
        let options = ui.ctx().tessellation_options(|o| *o);
        // sem textura nem discos prontos: são só retângulos lisos
        let mut tess = Tessellator::new(key.4, options, [1, 1], Vec::new());
        let mut mesh = Mesh::default();
        for r in dots(area, step, origin) { tess.tessellate_rect(&RectShape::filled(r, 0.0, c), &mut mesh); }
        let mesh = Arc::new(mesh);
        ui.data_mut(|d| d.insert_temp(id, (key, mesh.clone())));
        mesh
    });
    ui.painter().add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, epaint::Primitive};

    fn mesh(draw: impl Fn(&Ui)) -> (Vec<egui::epaint::Vertex>, Vec<u32>) {
        let ctx = egui::Context::default();
        let mut out = Default::default();
        for _ in 0..3 {
            let o = ctx.run(egui::RawInput::default(), |ctx| { egui::CentralPanel::default().show(ctx, |ui| draw(ui)); });
            let (mut v, mut i) = (Vec::new(), Vec::new());
            for p in ctx.tessellate(o.shapes, 1.0) { if let Primitive::Mesh(m) = p.primitive { v.extend(m.vertices); i.extend(m.indices); } }
            out = (v, i);
        }
        out
    }

    #[test]
    fn the_stored_mesh_is_identical_to_drawing_every_dot() {
        let (area, step, origin, c) = (Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(500.0, 300.0)), 27.3, Pos2::new(111.7, 95.2), Color32::from_rgb(20, 90, 50));
        let stored = mesh(|ui| paint(ui, Id::new("x"), area, step, origin, Color32::BLACK, c));
        let each = mesh(|ui| { ui.painter().rect_filled(area, 0.0, Color32::BLACK); for r in dots(area, step, origin) { ui.painter().rect_filled(r, 0.0, c); } });
        assert!(stored.0.len() > 500);
        assert_eq!(stored, each);
    }
}
