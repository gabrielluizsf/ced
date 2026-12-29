//! Barra de rolagem por fileiras. A do egui conta em pontos `f32`, que não bastam para milhões de linhas.
use crate::theme::{with_alpha, Theme};
use eframe::egui::{Id, Pos2, Rect, Sense, Ui, Vec2};

pub const WIDTH: f32 = 12.0;
const MIN_HANDLE: f32 = 28.0;

/// Altura e deslocamento do puxador numa trilha de `track` pontos.
pub fn handle(track: f32, top: f64, page: f64, total: f64) -> (f32, f32) {
    let h = ((page / total.max(1.0)) as f32 * track).clamp(MIN_HANDLE.min(track), track);
    let max = (total - page).max(0.0);
    (h, if max > 0.0 { (track - h) * (top / max).clamp(0.0, 1.0) as f32 } else { 0.0 })
}

/// Desenha e devolve o novo topo.
pub fn show(ui: &Ui, id: Id, area: Rect, top: f64, page: f64, total: f64, t: &Theme) -> f64 {
    let max = (total - page).max(0.0);
    if max <= 0.0 { return top; }
    let resp = ui.interact(area, id, Sense::click_and_drag());
    let (h, y) = handle(area.height(), top, page, total);
    let mut new = top;
    if let Some(p) = resp.interact_pointer_pos() {
        // o puxador segue o ponteiro de onde foi agarrado; um clique na trilha o traz para baixo do ponteiro
        let grab = id.with("grab");
        if resp.drag_started() || resp.clicked() {
            let at = p.y - area.top() - y;
            ui.data_mut(|d| d.insert_temp(grab, if (0.0..=h).contains(&at) { at } else { h / 2.0 }));
        }
        let held = ui.data(|d| d.get_temp::<f32>(grab)).unwrap_or(h / 2.0);
        new = ((p.y - area.top() - held) / (area.height() - h).max(1.0)).clamp(0.0, 1.0) as f64 * max;
    }
    let (h, y) = handle(area.height(), new, page, total);
    let r = Rect::from_min_size(Pos2::new(area.left() + 3.0, area.top() + y), Vec2::new(area.width() - 5.0, h));
    ui.painter().rect_filled(r, 4.0, with_alpha(t.c_accent(), if resp.dragged() || resp.hovered() { 0.6 } else { 0.3 }));
    new
}
