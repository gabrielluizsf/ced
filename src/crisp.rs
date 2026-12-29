//! Ícones nítidos: lado e posição em pixels inteiros, e uma imagem para cada tamanho.
use eframe::egui::{load::Bytes, Color32, Context, Image, Pos2, Rect, Ui, Vec2};

/// Desenha um SVG. O tamanho faz parte do nome: com um nome só, o egui guarda a imagem do primeiro
/// tamanho pedido e a estica nos outros.
pub fn icon(ui: &Ui, name: &str, svg: impl Into<Bytes>, tint: Color32, center: Pos2, size: f32) {
    let r = square(ui.ctx(), center, size);
    let side = (r.width() * ui.ctx().pixels_per_point()).round() as u32;
    Image::from_bytes(format!("bytes://{name}@{side}.svg"), svg).tint(tint).paint_at(ui, r);
}

fn square(ctx: &Context, center: Pos2, size: f32) -> Rect { on_pixels(ctx.pixels_per_point(), center, size) }

fn on_pixels(ppp: f32, center: Pos2, size: f32) -> Rect {
    let side = (size * ppp).round().max(1.0);
    let at = |c: f32| (c * ppp - side / 2.0).round() / ppp;
    Rect::from_min_size(Pos2::new(at(center.x), at(center.y)), Vec2::splat(side / ppp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_icon_has_one_picture_per_size() {
        let ctx = Context::default();
        egui_extras::install_image_loaders(&ctx);
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="#fff"/></svg>"##;
        let mut sizes = Vec::new();
        for _ in 0..3 {
            let out = ctx.run(Default::default(), |ctx| {
                eframe::egui::CentralPanel::default().show(ctx, |ui| for s in [11.0, 14.0, 24.0] { icon(ui, "teste", svg.as_bytes(), Color32::WHITE, Pos2::new(50.0, 50.0), s); });
            });
            sizes.extend(out.textures_delta.set.iter().map(|(_, d)| d.image.size()));
        }
        for s in [11, 14, 24] { assert!(sizes.contains(&[s, s]), "{s}: {sizes:?}"); }
    }

    #[test]
    fn every_corner_falls_on_a_pixel() {
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            for (x, size) in [(10.0, 16.0), (10.5, 15.0), (33.37, 21.6), (7.77, 24.0)] {
                let r = on_pixels(ppp, Pos2::new(x, x * 1.7), size);
                for v in [r.left(), r.right(), r.top(), r.bottom()] { assert!((v * ppp - (v * ppp).round()).abs() < 1e-3, "{ppp} {x} {size}: {r:?}"); }
                assert!((r.center().x - x).abs() <= 1.0 && (r.width() - size).abs() <= 0.5);
            }
        }
    }
}
