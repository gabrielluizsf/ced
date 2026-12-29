//! As características do Ced em etiquetas, no centro da linha; o que não cabe desce.
use crate::theme::{with_alpha, Theme};
use eframe::egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

const HEIGHT: f32 = 26.0;
const GAP: f32 = 8.0;

pub fn show(ui: &mut Ui, t: &Theme, tags: &[&str]) {
    let max = ui.available_width();
    let color = t.c_accent2();
    let mut rows: Vec<(f32, Vec<(&str, f32)>)> = Vec::new();
    for tag in tags {
        let w = ui.fonts(|f| f.layout_no_wrap(tag.to_string(), FontId::proportional(12.5), color).size().x) + 24.0;
        match rows.last_mut().filter(|r| r.0 + GAP + w <= max) { Some(r) => { r.0 += GAP + w; r.1.push((tag, w)); } None => rows.push((w, vec![(tag, w)])) }
    }
    for (width, tags) in rows {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
        let mut x = row.left();
        for (tag, w) in tags {
            let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(w, HEIGHT));
            ui.painter().rect(r, HEIGHT / 2.0, with_alpha(color, 0.1), Stroke::new(1.0_f32, with_alpha(color, 0.7)), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, tag, FontId::proportional(12.5), color);
            x += w + GAP;
        }
    }
}
