//! Ícones da árvore e das abas, desenhados no egui nas cores do tema (sem arquivos de imagem).
use crate::lang::{self, LangId};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, epaint::StrokeKind, Align2, Color32, FontId, Rect, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Folder, FolderOpen, File, Binary, Markdown, Lang(LangId) }

pub fn kind_for(path: &str, is_dir: bool, expanded: bool) -> Kind {
    if is_dir { return if expanded { Kind::FolderOpen } else { Kind::Folder }; }
    if let Some(l) = lang::detect(path) { return Kind::Lang(l.id); }
    let low = path.to_ascii_lowercase();
    if low.ends_with(".md") || low.ends_with(".markdown") { return Kind::Markdown; }
    if crate::binfile::is_binary(std::path::Path::new(path)) { return Kind::Binary; }
    Kind::File
}

fn badge(id: LangId) -> &'static str {
    match id {
        LangId::C => "C", LangId::Cpp => "C+", LangId::Rust => "Rs", LangId::Zig => "Z", LangId::Py => "Py",
        LangId::Java => "J", LangId::Go => "Go", LangId::Ts => "TS", LangId::Js => "JS", LangId::Jsx => "JX",
        LangId::Html => "<>", LangId::Css => "#",
    }
}

fn badge_color(id: LangId, t: &Theme) -> Color32 {
    use crate::theme::col;
    match id {
        LangId::C | LangId::Cpp | LangId::Zig => col(t.type_),
        LangId::Rust | LangId::Java => col(t.num),
        LangId::Py | LangId::Go => col(t.fn_),
        LangId::Ts | LangId::Js | LangId::Jsx => col(t.str_),
        LangId::Html => col(t.kw),
        LangId::Css => col(t.accent2),
    }
}

/// Desenha o ícone de 16x16 centrado em `rect`.
pub fn paint(p: &egui::Painter, rect: Rect, kind: Kind, t: &Theme, phase: f32) {
    let r = Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
    match kind {
        Kind::Folder | Kind::FolderOpen => {
            let c = t.c_accent2();
            let tab = Rect::from_min_size(r.min + egui::vec2(0.5, 2.0), egui::vec2(6.5, 3.0));
            p.rect_filled(tab, 1.5, with_alpha(c, 0.8));
            let body = Rect::from_min_max(r.min + egui::vec2(0.5, 4.0), r.max - egui::vec2(0.5, 2.0));
            if kind == Kind::FolderOpen {
                p.rect_stroke(body, 2.0, Stroke::new(1.3_f32, c), StrokeKind::Inside);
                p.rect_filled(Rect::from_min_max(body.min + egui::vec2(2.0, 3.0), body.max), 2.0, with_alpha(c, 0.35));
            } else {
                p.rect_filled(body, 2.0, with_alpha(c, 0.55));
                p.rect_stroke(body, 2.0, Stroke::new(1.0_f32, c), StrokeKind::Inside);
            }
        }
        Kind::Binary => crate::orb::paint(p, r, phase, t, 1.0),
        Kind::File | Kind::Markdown => {
            let c = t.c_dim();
            let page = Rect::from_min_max(r.min + egui::vec2(3.0, 1.0), r.max - egui::vec2(3.0, 1.0));
            p.rect_stroke(page, 1.5, Stroke::new(1.2_f32, c), StrokeKind::Inside);
            for i in 0..3 {
                let y = page.top() + 4.0 + i as f32 * 3.0;
                p.hline(page.left() + 2.0..=page.right() - 2.0, y, Stroke::new(1.0_f32, with_alpha(c, 0.7)));
            }
            if kind == Kind::Markdown {
                p.text(r.right_bottom(), Align2::RIGHT_BOTTOM, "M", FontId::proportional(8.0), t.c_accent());
            }
        }
        Kind::Lang(id) => {
            let c = badge_color(id, t);
            p.rect_filled(r.shrink(0.5), 3.5, with_alpha(c, 0.22));
            p.rect_stroke(r.shrink(0.5), 3.5, Stroke::new(1.0_f32, with_alpha(c, 0.8)), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, badge(id), FontId::monospace(8.5), c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind_for("/x", true, false), Kind::Folder);
        assert_eq!(kind_for("/x", true, true), Kind::FolderOpen);
        assert_eq!(kind_for("/x/a.rs", false, false), Kind::Lang(LangId::Rust));
        assert_eq!(kind_for("/x/README.md", false, false), Kind::Markdown);
        assert_eq!(kind_for("/x/notas.txt", false, false), Kind::File);
        assert_eq!(kind_for("/nao/existe/prog", false, false), Kind::File);
    }

    #[test]
    fn every_language_has_a_badge() {
        for l in lang::LANGS { assert!(!badge(l.id).is_empty()); }
    }
}
