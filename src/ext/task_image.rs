//! Nó `taskImage`: a imagem mais recente de uma tarefa. Clicar abre a original numa aba do Ced.

use super::render::{f, s};
use crate::i18n::tr;
use crate::image_file;
use crate::tasks::store::Store;
use crate::theme::Theme;
use eframe::egui::{self, ColorImage, CornerRadius, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use serde_json::Value;
use std::path::Path;

/// Uma textura por tarefa; a versão muda quando chega imagem nova. `None` = não deu para ler.
type Cached = (i64, Option<TextureHandle>);

fn load(ui: &Ui, task: &str, version: i64) -> Option<TextureHandle> {
    let id = egui::Id::new(("task-image", task.to_string()));
    if let Some((v, t)) = ui.data(|d| d.get_temp::<Cached>(id)) { if v == version { return t; } }
    let p = Store::local().picture(task).and_then(|p| std::fs::read(p).ok()).and_then(|b| image_file::decode(&b, "").ok());
    let t = p.map(|(p, _)| ui.ctx().load_texture(format!("task-{task}"), ColorImage::from_rgba_unmultiplied([p.w, p.h], &p.rgba), Default::default()));
    ui.data_mut(|d| d.insert_temp::<Cached>(id, (version, t.clone())));
    t
}

pub fn show(ui: &mut Ui, n: &Value, t: &Theme) {
    let version = n.get("version").and_then(Value::as_i64).unwrap_or(0);
    let Some(tex) = load(ui, s(n, "task"), version) else { return };
    let size = tex.size_vec2();
    let k = (ui.available_width() / size.x).min(f(n, "height").unwrap_or(220.0) / size.y).min(1.0);
    let (rect, resp) = ui.allocate_exact_size(size * k, Sense::click());
    ui.painter().image(tex.id(), rect, Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0_f32, if resp.hovered() { t.c_accent() } else { t.c_dim() }), StrokeKind::Inside);
    let source = s(n, "source");
    // só imagens: o caminho veio de um agente
    let can = image_file::kind(source).is_some() && Path::new(source).is_absolute();
    if can && resp.on_hover_text(tr("Open the full picture")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && Path::new(source).is_file() { ui.data_mut(|d| d.insert_temp(egui::Id::new(crate::app::OPEN_FILE), source.to_string())); }
}
