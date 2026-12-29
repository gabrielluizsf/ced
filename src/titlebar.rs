//! Barra de título própria, fundida na barra de ferramentas: área livre (arrastar, duplo clique e
//! título) e botões da janela. No macOS a moldura do sistema continua.
use crate::fullscreen;
use crate::i18n::tr;
use crate::svgicons::{self, Icon};
use crate::theme::Theme;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, PointerButton, Pos2, Rect, Sense, Ui, Vec2, ViewportCommand};

pub const NATIVE_FRAME: bool = cfg!(target_os = "macos");
/// Menor largura em que o título ainda vale a pena.
const MIN_TITLE: f32 = 60.0;

pub fn window_title(root: Option<&str>) -> String {
    match root { Some(r) => format!("ced — {}", crate::platform::file_name(r)), None => "ced".to_string() }
}

fn maximized(ctx: &egui::Context) -> bool { ctx.input(|i| i.viewport().maximized.unwrap_or(false)) }

/// Faz de `rect` um pedaço da barra de título: arrastar move a janela e duplo clique maximiza.
/// Em tela cheia não se arrasta, e o duplo clique sai dela.
pub fn drag_region(ui: &Ui, rect: Rect, id: &str) {
    if NATIVE_FRAME { return; }
    let resp = ui.interact(rect, Id::new(id), Sense::click_and_drag());
    let ctx = ui.ctx();
    let full = fullscreen::is_on(ctx);
    if resp.double_clicked() {
        if full { fullscreen::set(ctx, false); } else { ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized(ctx))); }
    } else if !full && resp.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        // o gerenciador de janelas fica com o ponteiro: o egui não vê o botão soltar
        ctx.stop_dragging();
    }
}

/// O que sobra da barra entre os botões: arrasta a janela e mostra o título no meio.
pub fn free_area(ui: &Ui, t: &Theme, title: &str, margin_y: f32) {
    if NATIVE_FRAME { return; }
    let free = ui.available_rect_before_wrap();
    if free.width() <= 0.0 { return; }
    let y = ui.min_rect().y_range().expand(margin_y);
    let rect = Rect::from_x_y_ranges(free.x_range(), y);
    drag_region(ui, rect, "titlebar-free");
    let width = rect.width() - 16.0;
    if width < MIN_TITLE { return; }
    let color = if ui.input(|i| i.viewport().focused.unwrap_or(true)) { t.c_fg() } else { t.c_dim() };
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), egui::FontId::proportional(12.5), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.fonts(|f| f.layout_job(job));
    let pos: Pos2 = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size()).min;
    ui.painter().galley(pos, galley, color);
}

/// Minimizar, maximizar/restaurar (ou sair da tela cheia) e fechar. Chamar num layout da direita para a esquerda.
pub fn window_buttons(ui: &mut Ui, t: &Theme) {
    if NATIVE_FRAME { return; }
    let (max, full) = (maximized(ui.ctx()), fullscreen::is_on(ui.ctx()));
    let spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    if button(ui, t, Icon::WinClose, "window-close", tr("Close"), t.c_err(), t.c_bg()) { ui.ctx().send_viewport_cmd(ViewportCommand::Close); }
    let (icon, tip) = if full { (Icon::WinRestore, tr("Exit full screen")) } else if max { (Icon::WinRestore, tr("Restore")) } else { (Icon::WinMaximize, tr("Maximize")) };
    if button(ui, t, icon, "window-maximize", tip, t.c_hover(), t.c_fg()) {
        if full { fullscreen::set(ui.ctx(), false); } else { ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max)); }
    }
    if button(ui, t, Icon::WinMinimize, "window-minimize", tr("Minimize"), t.c_hover(), t.c_fg()) { ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)); }
    ui.spacing_mut().item_spacing.x = spacing;
    ui.add_space(spacing);
}

/// `back` e `ink` são as cores com o ponteiro em cima.
fn button(ui: &mut Ui, t: &Theme, icon: Icon, id: &str, tip: &str, back: Color32, ink: Color32) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 28.0), Sense::hover());
    let resp = ui.interact(rect, Id::new(id), Sense::click()).on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() { ui.painter().rect_filled(rect, 5.0, back); }
    svgicons::paint(ui, rect, icon, if resp.hovered() { ink } else { t.c_dim() }, 16.0);
    resp.clicked()
}
