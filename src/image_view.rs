//! Aba de imagem: carrega fora da interface, aproxima, arrasta e passa para a próxima da pasta.

use crate::i18n::{tr, tr_args};
use crate::image_file::{self, Kind, Pixels};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, load::TexturePoll, Align2, ColorImage, FontId, Key, Pos2, Rect, Sense, SizeHint, TextureHandle, TextureId, TextureOptions, Ui, Vec2};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

const ZOOM: std::ops::RangeInclusive<f32> = 0.02..=64.0;
const FOOT: f32 = 26.0;

struct Loaded { pixels: Pixels, w: usize, h: usize, format: String, bytes: u64, place: (usize, usize) }
struct Info { w: usize, h: usize, format: String, bytes: u64, place: (usize, usize) }

pub struct ImageView {
    pub kind: Kind,
    stale: bool,
    loading: Option<Receiver<Result<Loaded, String>>>,
    tex: Option<TextureHandle>,
    info: Option<Info>,
    error: Option<String>,
    /// 0 = ajustada à janela.
    zoom: f32,
    pan: Vec2,
    svg_uri: String,
}

#[derive(Debug, PartialEq)]
pub enum Go { Prev, Next }

/// Vizinha na pasta, dando a volta.
pub fn neighbour(path: &str, go: &Go) -> Option<String> {
    let v = image_file::siblings(path);
    let i = v.iter().position(|p| p == path)?;
    let n = v.len();
    (n > 1).then(|| v[match go { Go::Next => (i + 1) % n, Go::Prev => (i + n - 1) % n }].clone())
}

fn load(path: &str, side: usize) -> Result<Loaded, String> {
    let data = image_file::read(Path::new(path))?;
    let (p, format) = image_file::decode(&data, path)?;
    let all = image_file::siblings(path);
    let place = (all.iter().position(|x| x == path).map_or(0, |i| i + 1), all.len());
    Ok(Loaded { w: p.w, h: p.h, format, bytes: data.len() as u64, place, pixels: image_file::shrink(p, side) })
}

fn size_text(b: u64) -> String { if b >= 1 << 20 { format!("{:.1} MB", b as f64 / 1048576.0) } else { format!("{} KB", b.div_ceil(1024)) } }

impl ImageView {
    pub fn open(path: &str) -> Option<ImageView> {
        image_file::kind(path).map(|kind| ImageView { kind, stale: true, loading: None, tex: None, info: None, error: None, zoom: 0.0, pan: Vec2::ZERO, svg_uri: String::new() })
    }
    pub fn raster(&self) -> bool { self.kind == Kind::Raster }
    /// Mudou no disco: a imagem atual fica na tela até a nova estar pronta.
    pub fn reload(&mut self) { self.stale = true; }
    /// Solta a memória de vídeo de uma aba que não está à vista.
    pub fn rest(&mut self) { if self.tex.take().is_some() { self.stale = true; } }

    fn pump(&mut self, ctx: &egui::Context, path: &str) {
        if let Some(r) = &self.loading {
            if let Ok(done) = r.try_recv() {
                self.loading = None;
                match done {
                    Ok(l) => {
                        // de perto, os pontos aparecem inteiros
                        let o = TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, mipmap_mode: Some(egui::TextureFilter::Linear), ..Default::default() };
                        self.tex = Some(ctx.load_texture(format!("image-{path}"), ColorImage::from_rgba_unmultiplied([l.pixels.w, l.pixels.h], &l.pixels.rgba), o));
                        self.info = Some(Info { w: l.w, h: l.h, format: l.format, bytes: l.bytes, place: l.place });
                        self.error = None;
                    }
                    // gravação pela metade: a próxima mudança do arquivo tenta de novo
                    Err(e) => if self.tex.is_none() { self.error = Some(e); },
                }
            }
        }
        if self.stale && self.loading.is_none() {
            self.stale = false;
            let (tx, rx) = channel();
            let (ctx, path, side) = (ctx.clone(), path.to_string(), ctx.input(|i| i.max_texture_side));
            std::thread::spawn(move || { let _ = tx.send(load(&path, side)); ctx.request_repaint(); });
            self.loading = Some(rx);
        }
    }

    /// (textura, largura e altura em pontos)
    fn svg(&mut self, ctx: &egui::Context, path: &str, text: &str, version: i64, width: f32) -> Option<(TextureId, Vec2)> {
        let uri = format!("bytes://{path}.{version}.svg");
        if self.svg_uri != uri {
            if !self.svg_uri.is_empty() { ctx.forget_image(&self.svg_uri); }
            ctx.include_bytes(uri.clone(), text.as_bytes().to_vec());
            self.svg_uri = uri.clone();
        }
        // desenha de novo só a cada dobro de tamanho, para ficar nítido sem refazer a cada passo
        let side = (width.clamp(64.0, 4096.0) as u32).next_power_of_two().min(ctx.input(|i| i.max_texture_side) as u32);
        match ctx.try_load_texture(&uri, TextureOptions::LINEAR, SizeHint::Width(side)) {
            Ok(TexturePoll::Ready { texture }) => { self.error = None; Some((texture.id, texture.size)) }
            Ok(_) => None,
            Err(e) => { self.error = Some(e.to_string()); None }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, path: &str, text: &str, version: i64, keys: bool, t: &Theme) -> Option<Go> {
        let ctx = ui.ctx().clone();
        let full = ui.available_rect_before_wrap();
        let area = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - FOOT));
        let resp = ui.allocate_rect(area, Sense::click_and_drag());
        let (id, size) = if self.raster() {
            self.pump(&ctx, path);
            (self.tex.as_ref().map(|x| x.id()), self.info.as_ref().map(|i| Vec2::new(i.w as f32, i.h as f32)).unwrap_or(Vec2::ZERO))
        } else {
            let shown = if self.zoom > 0.0 { self.zoom * 512.0 } else { area.width() };
            match self.svg(&ctx, path, text, version, shown) { Some((id, s)) => (Some(id), s * (512.0 / s.x.max(1.0))), None => (None, Vec2::ZERO) }
        };
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let Some(id) = id.filter(|_| size.x > 0.0) else {
            let msg = self.error.clone().unwrap_or_else(|| tr("Loading…").into());
            painter.text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(13.0), if self.error.is_some() { t.c_err() } else { t.c_dim() });
            return self.keys(ui, keys);
        };
        // pequenas ficam no tamanho real; grandes são ajustadas
        let fit = ((area.width() - 24.0) / size.x).min((area.height() - 24.0) / size.y).clamp(*ZOOM.start(), if self.raster() { 1.0 } else { 8.0 });
        let mut z = if self.zoom > 0.0 { self.zoom } else { fit };
        if resp.double_clicked() { self.zoom = if self.zoom > 0.0 { 0.0 } else { 1.0 }; self.pan = Vec2::ZERO; z = if self.zoom > 0.0 { 1.0 } else { fit }; }
        if resp.dragged() { self.pan += resp.drag_delta(); if self.zoom <= 0.0 { self.zoom = z; } }
        if let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer()) {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let k = (scroll * 0.004).exp() * pinch;
            if (k - 1.0).abs() > 0.0005 {
                let nz = (z * k).clamp(*ZOOM.start(), *ZOOM.end());
                let at = p - area.center() - self.pan;
                self.pan -= at * (nz / z - 1.0);
                self.zoom = nz;
                z = nz;
            }
        }
        let shown = size * z;
        // nunca some da tela
        let lim = (shown + area.size()) / 2.0 - Vec2::splat(40.0);
        self.pan = self.pan.clamp(-lim.max(Vec2::ZERO), lim.max(Vec2::ZERO));
        let r = Rect::from_center_size(area.center() + self.pan, shown);
        checker(&painter, r.intersect(area), t);
        painter.image(id, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
        if resp.hovered() { ctx.set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }); }
        self.foot(ui, Rect::from_min_max(Pos2::new(full.left(), area.bottom()), full.max), z, t).or_else(|| self.keys(ui, keys))
    }

    fn keys(&self, ui: &Ui, on: bool) -> Option<Go> {
        if !on || ui.ctx().wants_keyboard_input() { return None; }
        ui.input(|i| if i.modifiers.any() { None } else if i.key_pressed(Key::ArrowRight) { Some(Go::Next) } else if i.key_pressed(Key::ArrowLeft) { Some(Go::Prev) } else { None })
    }

    fn foot(&mut self, ui: &mut Ui, r: Rect, z: f32, t: &Theme) -> Option<Go> {
        ui.painter().rect_filled(r, 0.0, t.c_panel());
        let mut go = None;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(10.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            let dim = |s: String| egui::RichText::new(s).size(11.5).color(t.c_dim());
            if let Some(i) = &self.info {
                ui.label(dim(format!("{} × {}   {}   {}", i.w, i.h, i.format, size_text(i.bytes))));
                if i.place.1 > 1 { ui.label(dim(tr_args("{n} of {total} in the folder  (arrow keys)", &[("n", &i.place.0), ("total", &i.place.1)]))); }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr("Fit")).on_hover_text(tr("Fit to the window (double click)")).clicked() { self.zoom = 0.0; self.pan = Vec2::ZERO; }
                if ui.small_button(">").on_hover_text(tr("Next picture")).clicked() { go = Some(Go::Next); }
                if ui.small_button("<").on_hover_text(tr("Previous picture")).clicked() { go = Some(Go::Prev); }
                ui.label(dim(format!("{:.0}%", z * 100.0)));
            });
        });
        go
    }
}

/// Quadriculado que mostra a transparência, nas cores do tema.
fn checker(p: &egui::Painter, r: Rect, t: &Theme) {
    if !r.is_positive() { return; }
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    p.rect_filled(r, 0.0, t.c_panel());
    let (step, c) = (12.0, with_alpha(t.c_dim(), 0.18));
    let mut m = egui::Mesh::default();
    let (cols, rows) = ((r.width() / step).ceil() as i32, (r.height() / step).ceil() as i32);
    for y in 0..rows { for x in (y % 2..cols).step_by(2) { m.add_colored_rect(Rect::from_min_size(r.min + Vec2::new(x as f32, y as f32) * step, Vec2::splat(step)), c); } }
    p.add(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> String {
        let d = std::env::temp_dir().join(format!("ced-images-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for n in ["b.png", "a.png", "C.png"] { image::RgbaImage::from_pixel(30, 20, image::Rgba([0, 200, 0, 255])).save(d.join(n)).unwrap(); }
        std::fs::write(d.join("x.txt"), "").unwrap();
        d.to_string_lossy().into_owned()
    }

    #[test]
    fn walks_through_the_folder_and_around() {
        let d = folder("walk");
        let p = |n: &str| Path::new(&d).join(n).to_string_lossy().into_owned();
        assert_eq!(neighbour(&p("a.png"), &Go::Next), Some(p("b.png")));
        assert_eq!(neighbour(&p("C.png"), &Go::Next), Some(p("a.png")));
        assert_eq!(neighbour(&p("a.png"), &Go::Prev), Some(p("C.png")));
        assert_eq!(neighbour(&p("x.txt"), &Go::Next), None);
    }

    #[test]
    fn loads_shows_and_survives_a_broken_rewrite() {
        let d = folder("show");
        let path = format!("{d}/a.png");
        let ctx = egui::Context::default();
        let mut v = ImageView::open(&path).unwrap();
        let frame = |v: &mut ImageView, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))), ..Default::default() };
            let mut go = None;
            let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| go = v.show(ui, &path, "", 1, true, crate::theme::theme_at(0))); });
            go
        };
        let wait = |v: &mut ImageView| { let t = std::time::Instant::now(); loop { frame(v, vec![]); if v.loading.is_none() { return; } assert!(t.elapsed().as_secs() < 10); std::thread::sleep(std::time::Duration::from_millis(5)); } };
        wait(&mut v);
        assert_eq!(v.info.as_ref().map(|i| (i.w, i.h, i.format.as_str(), i.place)), Some((30, 20, "PNG", (1, 3))));
        std::fs::write(&path, b"metade").unwrap();
        v.reload();
        wait(&mut v);
        assert!(v.tex.is_some() && v.error.is_none(), "a imagem anterior continua na tela");
        let key = egui::Event::Key { key: Key::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        assert_eq!(frame(&mut v, vec![key]), Some(Go::Next));
        v.rest();
        assert!(v.tex.is_none() && v.stale);
    }
}
