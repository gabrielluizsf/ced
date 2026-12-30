//! Foto da janela do Ced para um agente: a imagem só fica pronta no quadro seguinte.

use crate::app::*;
use crate::tasks::door::Request;
use crate::tasks::store::{private_dir, Store};
use eframe::egui::{self, ColorImage};
use serde_json::{json, Value};
use std::path::Path;

fn save(img: &ColorImage, dir: &Path) -> Result<Value, String> {
    let [w, h] = img.size;
    let px: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    let pic = image::RgbImage::from_raw(w as u32, h as u32, px).ok_or("empty picture")?;
    Store::local_parent(dir)?;
    // uma só, sempre a mais nova: não acumula fotos da tela do usuário
    let (tmp, path) = (dir.join("ced.tmp.png"), dir.join("ced.png"));
    pic.save(&tmp).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(json!({ "path": path.to_string_lossy(), "width": w, "height": h }))
}

impl Store {
    fn local_parent(dir: &Path) -> Result<(), String> {
        if let Some(p) = dir.parent() { private_dir(p).map_err(|e| e.to_string())?; }
        private_dir(dir).map_err(|e| e.to_string())
    }
}

impl App {
    pub(crate) fn screen_ask(&mut self, r: Request) {
        self.shots.push(r);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        self.ctx.request_repaint();
    }

    pub(crate) fn screen_tick(&mut self, ctx: &egui::Context) {
        if self.shots.is_empty() { return; }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        let Some(img) = img else { return };
        let done = save(&img, &Store::local_dir().join("screens"));
        for r in self.shots.drain(..) { r.answer(done.clone()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_saved_with_its_colors() {
        let d = std::env::temp_dir().join(format!("ced-screen-{}", std::process::id()));
        let v = save(&ColorImage::new([3, 2], egui::Color32::from_rgb(9, 8, 7)), &d.join("screens")).unwrap();
        let back = image::open(v["path"].as_str().unwrap()).unwrap().to_rgb8();
        assert_eq!((back.dimensions(), back.get_pixel(2, 1).0), ((3, 2), [9, 8, 7]));
        std::fs::remove_dir_all(d).unwrap();
    }
}
