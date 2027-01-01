//! Ícones SVG (assets/icons/*.svg, embutidos no binário). Os arquivos são brancos e recebem a cor do tema via `tint`.
//! Renderização em Rust puro (resvg), sem bibliotecas de sistema.
use crate::theme::Theme;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon { FolderOpen, FolderPlus, FilePlus, Play, Flask, Palette, Sliders, X, SplitH, SplitV, Code, Eye, Paint1, Paint2, Paint3, Paint4, WinMinimize, WinMaximize, WinRestore, WinClose, ArrowLeft, ArrowRight, ArrowUp, Home, FileOpen, Search }

#[cfg(test)]
pub const ALL: [Icon; 26] = [Icon::FolderOpen, Icon::FolderPlus, Icon::FilePlus, Icon::Play, Icon::Flask, Icon::Palette,
    Icon::Sliders, Icon::X, Icon::SplitH, Icon::SplitV, Icon::Code, Icon::Eye,
    Icon::Paint1, Icon::Paint2, Icon::Paint3, Icon::Paint4,
    Icon::WinMinimize, Icon::WinMaximize, Icon::WinRestore, Icon::WinClose,
    Icon::ArrowLeft, Icon::ArrowRight, Icon::ArrowUp, Icon::Home, Icon::FileOpen, Icon::Search];

impl Icon {
    pub fn svg_text(self) -> &'static str {
        match self {
            Icon::FolderOpen => include_str!("../assets/icons/folder-open.svg"),
            Icon::FolderPlus => include_str!("../assets/icons/folder-plus.svg"),
            Icon::FilePlus => include_str!("../assets/icons/file-plus.svg"),
            Icon::Play => include_str!("../assets/icons/play.svg"),
            Icon::Flask => include_str!("../assets/icons/flask.svg"),
            Icon::Palette => include_str!("../assets/icons/palette.svg"),
            Icon::Sliders => include_str!("../assets/icons/sliders.svg"),
            Icon::X => include_str!("../assets/icons/x.svg"),
            Icon::SplitH => include_str!("../assets/icons/split-h.svg"),
            Icon::SplitV => include_str!("../assets/icons/split-v.svg"),
            Icon::Code => include_str!("../assets/icons/code.svg"),
            Icon::Eye => include_str!("../assets/icons/eye.svg"),
            Icon::Paint1 => include_str!("../assets/icons/paint-1.svg"),
            Icon::Paint2 => include_str!("../assets/icons/paint-2.svg"),
            Icon::Paint3 => include_str!("../assets/icons/paint-3.svg"),
            Icon::Paint4 => include_str!("../assets/icons/paint-4.svg"),
            Icon::WinMinimize => include_str!("../assets/icons/win-minimize.svg"),
            Icon::WinMaximize => include_str!("../assets/icons/win-maximize.svg"),
            Icon::WinRestore => include_str!("../assets/icons/win-restore.svg"),
            Icon::WinClose => include_str!("../assets/icons/win-close.svg"),
            Icon::ArrowLeft => include_str!("../assets/icons/arrow-left.svg"),
            Icon::ArrowRight => include_str!("../assets/icons/arrow-right.svg"),
            Icon::ArrowUp => include_str!("../assets/icons/arrow-up.svg"),
            Icon::Home => include_str!("../assets/icons/home.svg"),
            Icon::FileOpen => include_str!("../assets/icons/file-open.svg"),
            Icon::Search => include_str!("../assets/icons/search.svg"),
        }
    }
}

/// Desenha o ícone centrado em `rect`, com lado `size`.
pub fn paint(ui: &Ui, rect: Rect, icon: Icon, tint: Color32, size: f32) {
    crate::crisp::icon(ui, &format!("ced-icon/{icon:?}"), icon.svg_text().as_bytes(), tint, rect.center(), size);
}

/// Botão quadrado só com ícone (o texto vira tooltip). `selected` mantém o fundo de "ligado".
pub fn button(ui: &mut Ui, icon: Icon, tip: &str, t: &Theme, selected: bool) -> Response {
    sized_button(ui, icon, tip, t, selected, 28.0, 16.0)
}

pub fn drag_button(ui: &mut Ui, icon: Icon, tip: &str, t: &Theme) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click_and_drag());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() { ui.painter().rect_filled(rect, 5.0, t.c_hover()); }
    paint(ui, rect, icon, if resp.hovered() { t.c_fg() } else { t.c_dim() }, 16.0);
    resp
}

pub fn sized_button(ui: &mut Ui, icon: Icon, tip: &str, t: &Theme, selected: bool, side: f32, glyph: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected { ui.painter().rect_filled(rect, 5.0, t.c_select()); }
    else if resp.hovered() { ui.painter().rect_filled(rect, 5.0, t.c_hover()); }
    let tint = if selected || resp.hovered() { t.c_fg() } else { t.c_dim() };
    paint(ui, rect, icon, tint, glyph);
    resp
}

/// Botão do tema: paleta de pintor (contorno SVG) com quatro manchas de tinta, cada uma na cor de um papel do tema atual.
pub fn theme_button(ui: &mut Ui, tip: &str, t: &Theme) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() { ui.painter().rect_filled(rect, 5.0, t.c_hover()); }
    let outline = if resp.hovered() { t.c_fg() } else { t.c_dim() };
    paint(ui, rect, Icon::Palette, outline, 20.0);
    let inks = [t.c_accent(), t.c_accent2(), crate::theme::col(t.kw), crate::theme::col(t.str_)];
    for (icon, c) in [Icon::Paint1, Icon::Paint2, Icon::Paint3, Icon::Paint4].into_iter().zip(inks) { paint(ui, rect, icon, c, 20.0); }
    resp
}

/// Botão de destaque (preenchido com a cor de acento), só com ícone.
pub fn primary(ui: &mut Ui, icon: Icon, tip: &str, t: &Theme) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 28.0), Sense::click());
    let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if resp.hovered() { crate::theme::mixc(t.accent, t.fg, 0.2) } else { t.c_accent() };
    ui.painter().rect_filled(rect, 5.0, fill);
    paint(ui, rect, icon, t.c_bg(), 15.0);
    resp
}

/// Botão com ícone dentro de um retângulo já definido (cabeçalho do terminal, aba etc.).
pub fn at(ui: &mut Ui, rect: Rect, id: egui::Id, icon: Icon, tip: &str, t: &Theme, hover_color: Option<Color32>, glyph: f32) -> bool {
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() { ui.painter().rect_filled(rect, 4.0, t.c_hover()); }
    let tint = if resp.hovered() { hover_color.unwrap_or(t.c_fg()) } else { t.c_dim() };
    paint(ui, rect, icon, tint, glyph);
    resp.clicked()
}

#[allow(dead_code)]
fn _p(_: Pos2) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_wellformed_white_svg() {
        for i in ALL {
            let s = i.svg_text();
            assert!(s.starts_with("<svg") && s.trim_end().ends_with("</svg>"), "{i:?}");
            assert!(s.contains("viewBox=\"0 0 24 24\""), "{i:?}");
            assert!(s.contains("#ffffff"), "{i:?}: ícones são brancos (a cor vem do tint)");
            let opens = s.matches('<').count();
            let closes = s.matches('>').count();
            assert_eq!(opens, closes, "{i:?}: tags desbalanceadas");
        }
        assert_eq!(ALL.len(), 26);
    }

    #[test]
    fn every_svg_parses_and_draws_pixels_with_resvg() {
        for i in ALL {
            use resvg::usvg::TreeParsing;
            let tree = resvg::usvg::Tree::from_data(i.svg_text().as_bytes(), &resvg::usvg::Options::default()).unwrap_or_else(|e| panic!("{i:?}: {e}"));
            let rt = resvg::Tree::from_usvg(&tree);
            let mut pm = resvg::tiny_skia::Pixmap::new(48, 48).unwrap();
            rt.render(resvg::tiny_skia::Transform::from_scale(2.0, 2.0), &mut pm.as_mut());
            let drawn = pm.data().chunks(4).filter(|p| p[3] > 0).count();
            assert!(drawn > 20, "{i:?}: só {drawn} pixels desenhados");
            // brancos: sem cor própria (o tema pinta via tint)
            assert!(pm.data().chunks(4).filter(|p| p[3] > 200).all(|p| p[0] > 200 && p[1] > 200 && p[2] > 200), "{i:?} não é branco");
        }
    }
}
