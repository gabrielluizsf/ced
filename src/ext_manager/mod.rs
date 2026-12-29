//! A tela da extensão "Extensions": instalar, ligar, desligar, ver o que cada uma pode fazer e remover.
mod detail;
mod install_bar;
mod list;
mod switch;
#[cfg(test)]
mod screen_tests;

use crate::app::App;
use crate::ext::install;
use crate::ext::registry;
use crate::ext::render::paint_icon;
use crate::ext::ExtInfo;
use crate::i18n::tr;
use crate::theme::Theme;
use eframe::egui::{self, text::LayoutJob, text::TextWrapping, Color32, FontId, Id, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use std::path::PathBuf;

/// Abaixo disto a lista e os detalhes se revezam em vez de ficarem lado a lado.
const TWO_COLUMNS: f32 = 700.0;
const WIDEST: f32 = 1080.0;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Only { #[default] All, Added, BuiltIn }

/// O que está escolhido na tela. A chave de uma extensão é `(id, embutida)`.
#[derive(Default)]
pub struct View { pub picked: Option<(String, bool)>, pub find: String, pub only: Only }

/// O que o usuário pediu neste quadro.
enum Act { Pick(Option<(String, bool)>), Turn(String, bool), Remove(String) }

/// O que o texto colado parece ser.
#[derive(Debug, PartialEq)]
pub enum Typed { Empty, Folder, Repo(String), Unknown }

/// Pasta deste computador, com `~` valendo a do usuário.
pub fn local_folder(link: &str) -> Option<PathBuf> {
    let p = match link.strip_prefix("~/") { Some(r) => crate::platform::home_dir().join(r), None => PathBuf::from(link) };
    p.is_absolute().then_some(p)
}

pub fn typed(link: &str) -> Typed {
    let link = link.trim();
    if link.is_empty() { return Typed::Empty; }
    if local_folder(link).is_some() { return Typed::Folder; }
    match install::parse_link(link) {
        Ok(s) => Typed::Repo(s.repo.trim_start_matches("https://").split_once('/').map_or("", |r| r.1).to_string()),
        Err(_) => Typed::Unknown,
    }
}

/// Botão só com ícone em `rect`; a explicação aparece ao passar o mouse.
fn tool(ui: &Ui, rect: Rect, id: Id, icon: &str, tip: &str, base: Color32, over: Color32, t: &Theme) -> bool {
    let r = ui.interact(rect, id, Sense::click()).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() { ui.painter().rect_filled(rect, 5.0, t.c_hover()); }
    paint_icon(ui, rect.center(), icon, if r.hovered() { over } else { base }, 14.0);
    r.clicked()
}

/// Uma linha só, com reticências se não couber. Devolve a largura usada.
fn line(ui: &Ui, at: Pos2, text: &str, size: f32, color: Color32, max: f32) -> f32 {
    let mut job = LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap = TextWrapping::truncate_at_width(max.max(0.0));
    let g = ui.fonts(|f| f.layout_job(job));
    let w = g.size().x;
    ui.painter().galley(Pos2::new(at.x, at.y - g.size().y / 2.0), g, color);
    w
}

fn key_of(i: &ExtInfo) -> (String, bool) { (i.manifest.id.clone(), i.bundled) }

/// Entra na lista? `texts` já no idioma da tela.
fn listed(only: Only, find: &str, bundled: bool, texts: [&str; 3]) -> bool {
    let kind = match only { Only::All => true, Only::Added => !bundled, Only::BuiltIn => bundled };
    let find = find.trim().to_lowercase();
    kind && (find.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&find)))
}

impl App {
    pub fn ext_manager(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, self.theme.c_bg());
        let w = (full.width() - 40.0).min(WIDEST).max(280.0);
        let area = Rect::from_min_size(Pos2::new((full.center().x - w / 2.0).max(full.left() + 12.0), full.top() + 16.0), Vec2::new(w, (full.height() - 28.0).max(0.0)));
        ui.allocate_rect(full, Sense::hover());
        let infos = self.ext.host.infos();
        let mut act = None;
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
        let ui = &mut ui;
        self.ext_manager_head(ui, infos.len());
        ui.add_space(10.0);
        self.ext_install_bar(ui);
        ui.add_space(12.0);

        let wide = w >= TWO_COLUMNS;
        let picked = self.ext.view.picked.clone().and_then(|k| infos.iter().find(|i| key_of(i) == k));
        // lado a lado sempre há uma aberta: a primeira
        let shown = picked.or(infos.first().filter(|_| wide));
        let rest = ui.available_rect_before_wrap();
        if wide {
            let left = Rect::from_min_size(rest.min, Vec2::new((w * 0.4).min(400.0), rest.height()));
            let right = Rect::from_min_max(Pos2::new(left.right() + 18.0, rest.top()), rest.max);
            self.ext_list(&mut ui.new_child(UiBuilder::new().max_rect(left)), &infos, shown, &mut act);
            if let Some(i) = shown { Self::scroll(ui, right, "ext-detail", |ui| self.ext_detail(ui, i, false, &mut act)); }
        } else if let Some(i) = shown {
            Self::scroll(ui, rest, "ext-detail", |ui| self.ext_detail(ui, i, true, &mut act));
        } else {
            self.ext_list(&mut ui.new_child(UiBuilder::new().max_rect(rest)), &infos, None, &mut act);
        }
        match act {
            Some(Act::Pick(k)) => self.ext.view.picked = k,
            Some(Act::Turn(id, on)) => self.ext_turn(&id, on),
            Some(Act::Remove(id)) => { self.ext.view.picked = None; self.ext_uninstall(&id); }
            None => {}
        }
    }

    fn scroll(ui: &mut Ui, rect: Rect, id: &str, body: impl FnOnce(&mut Ui)) {
        ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut ui.new_child(UiBuilder::new().max_rect(rect)), body);
    }

    fn ext_manager_head(&mut self, ui: &mut Ui, count: usize) {
        let t = self.theme;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
        let w = line(ui, rect.left_center(), tr("Extensions"), 21.0, t.c_fg(), rect.width() - 100.0);
        line(ui, Pos2::new(rect.left() + w + 10.0, rect.center().y + 3.0), &count.to_string(), 13.0, t.c_dim(), 40.0);
        let at = |n: f32| Rect::from_center_size(Pos2::new(rect.right() - 13.0 - n * 30.0, rect.center().y), Vec2::splat(26.0));
        if tool(ui, at(0.0), Id::new("ext-folder"), "folder", tr("Open folder"), t.c_dim(), t.c_fg(), t) {
            let d = registry::extensions_dir();
            let _ = crate::fsops::ensure_dir(&d);
            crate::platform::open_external(&d.to_string_lossy());
        }
        if tool(ui, at(1.0), Id::new("ext-reload"), "rotate-cw", tr("Reload"), t.c_dim(), t.c_fg(), t) { self.load_extensions(); }
    }

    /// Texto da extensão no idioma da tela.
    fn ext_text(&self, i: &ExtInfo, text: &str) -> String {
        if i.bundled { tr(text).to_string() } else { self.ext.host.translator.borrow_mut().shown(&i.manifest.id, text) }
    }

    fn ext_tile(&self, ui: &Ui, i: &ExtInfo, rect: Rect, tint: Color32) {
        let t = self.theme;
        ui.painter().rect_filled(rect, rect.width() * 0.22, crate::theme::mixc(t.bg, t.accent, 0.13));
        let (at, size) = (rect.center(), (rect.width() * 0.56).round());
        match i.manifest.icon.as_ref().and_then(|n| self.ext.host.asset(&i.manifest.id, n)) {
            Some(svg) => crate::crisp::icon(ui, &format!("ext-list-{}", i.manifest.id), svg.into_bytes(), tint, at, size),
            None => paint_icon(ui, at, "package", tint, size),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_what_was_pasted() {
        assert_eq!(typed("  "), Typed::Empty);
        assert_eq!(typed(" https://github.com/ana/ced-git.git "), Typed::Repo("ana/ced-git".into()));
        assert_eq!(typed("https://gitlab.com/grupo/sub/repo"), Typed::Repo("grupo/sub/repo".into()));
        assert_eq!(typed("~/projects/x"), Typed::Folder);
        #[cfg(unix)]
        assert_eq!(typed("/home/ana/x"), Typed::Folder);
        for bad in ["ced-git", "http://github.com/a/b", "https://example.com/a/b"] { assert_eq!(typed(bad), Typed::Unknown, "{bad}"); }
    }

    #[test]
    fn filters_by_kind_and_by_what_was_written() {
        let texts = ["SQLite", "Tables and queries", "sqlite"];
        assert!(listed(Only::All, "", true, texts) && listed(Only::BuiltIn, "", true, texts) && !listed(Only::Added, "", true, texts));
        assert!(listed(Only::Added, " QUERIES ", false, texts));
        assert!(!listed(Only::All, "docker", false, texts));
    }
}
