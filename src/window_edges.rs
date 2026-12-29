//! Bordas da janela sem moldura do sistema: redimensionar pelas beiradas e a linha de 1 px do tema.
use crate::theme::Theme;
use crate::titlebar::NATIVE_FRAME;
use eframe::egui::viewport::ResizeDirection;
use eframe::egui::{self, CursorIcon, Event, Id, LayerId, Order, PointerButton, Pos2, Rect, Stroke, StrokeKind, ViewportCommand};

/// Largura da faixa que redimensiona, por dentro da janela.
const BAND: f32 = 5.0;
/// Comprimento do canto ao longo da faixa, para ser fácil de acertar.
const CORNER: f32 = 12.0;

pub fn direction_at(pos: Pos2, win: Rect) -> Option<ResizeDirection> {
    if !win.contains(pos) { return None; }
    let (l, r, u, d) = (pos.x - win.left(), win.right() - pos.x, pos.y - win.top(), win.bottom() - pos.y);
    if l.min(r).min(u).min(d) > BAND { return None; }
    let (w, e, n, s) = (l <= CORNER, r <= CORNER, u <= CORNER, d <= CORNER);
    Some(match (n, s, w, e) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        _ if u <= BAND => ResizeDirection::North,
        _ if d <= BAND => ResizeDirection::South,
        _ if l <= BAND => ResizeDirection::West,
        _ => ResizeDirection::East,
    })
}

fn cursor(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
    }
}

fn fills_screen(v: Option<&egui::ViewportInfo>) -> bool {
    v.is_some_and(|v| v.maximized == Some(true) || v.fullscreen == Some(true))
}

/// Antes do egui: o clique na beirada vira redimensionamento e não chega a nada por baixo.
pub fn take_resize_press(ctx: &egui::Context, raw: &mut egui::RawInput) {
    // sem foco o X11 pode prender o ponteiro no redimensionamento
    if NATIVE_FRAME || !raw.focused || fills_screen(raw.viewports.get(&raw.viewport_id)) { return; }
    let win = raw.screen_rect.unwrap_or_else(|| ctx.screen_rect());
    raw.events.retain(|e| {
        let Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } = e else { return true };
        let Some(dir) = direction_at(*pos, win) else { return true };
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        false
    });
}

/// Depois de toda a interface: cursor das beiradas e a borda.
pub fn paint(ctx: &egui::Context, t: &Theme) {
    if NATIVE_FRAME || ctx.input(|i| fills_screen(Some(i.viewport()))) { return; }
    let win = ctx.screen_rect();
    if ctx.dragged_id().is_none() {
        if let Some(dir) = ctx.input(|i| i.pointer.hover_pos()).and_then(|p| direction_at(p, win)) { ctx.set_cursor_icon(cursor(dir)); }
    }
    ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("window-border")))
        .rect_stroke(win, 0.0, Stroke::new(1.0_f32, t.c_line()), StrokeKind::Inside);
}
