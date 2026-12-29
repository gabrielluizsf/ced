//! Extensões em Ajustes: o campo de instalar e a lista. O resto (permissões, origem) aparece ao clicar numa delas.
use crate::app::App;
use crate::ext::install;
use crate::ext::manifest::Risk;
use crate::ext::registry;
use crate::ext::render::paint_icon;
use crate::ext::translator::both;
use crate::ext::{ExtInfo, State};
use crate::i18n::{tr, tr_args};
use crate::theme::{col, mixc, with_alpha, Theme};
use eframe::egui::{self, text::LayoutJob, text::TextWrapping, Color32, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::PathBuf;

const BAR: f32 = 38.0;
const ROW: f32 = 48.0;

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

fn risk_color(r: Risk, t: &Theme) -> Color32 { match r { Risk::Danger => t.c_err(), Risk::Warn => t.c_warn(), Risk::Info => t.c_dim() } }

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

impl App {
    pub fn ext_settings_section(&mut self, ui: &mut Ui) {
        ui.add_space(10.0);
        self.ext_settings_head(ui);
        ui.add_space(4.0);
        self.ext_install_bar(ui);
        ui.add_space(8.0);
        let mut remove = None;
        for i in self.ext.host.infos() {
            if self.ext_row(ui, &i) { remove = Some(i.manifest.id.clone()); }
            ui.add_space(4.0);
        }
        if let Some(id) = remove { self.ext_uninstall(&id); }
    }

    fn ext_settings_head(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        line(ui, rect.left_center(), tr("EXTENSIONS"), 11.0, t.c_dim(), rect.width() - 60.0);
        let at = |n: f32| Rect::from_center_size(Pos2::new(rect.right() - 12.0 - n * 28.0, rect.center().y), Vec2::splat(24.0));
        if tool(ui, at(0.0), Id::new("ext-folder"), "folder", tr("Open folder"), t.c_dim(), t.c_fg(), t) {
            let d = registry::extensions_dir();
            let _ = crate::fsops::ensure_dir(&d);
            crate::platform::open_external(&d.to_string_lossy());
        }
        if tool(ui, at(1.0), Id::new("ext-reload"), "rotate-cw", tr("Reload"), t.c_dim(), t.c_fg(), t) { self.load_extensions(); }
    }

    /// Um campo só: o ícone e o nome à direita mostram o que foi reconhecido, sem instruções na tela.
    fn ext_install_bar(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR), Sense::hover());
        let id = Id::new("ext-link");
        let focus = ui.memory(|m| m.has_focus(id));
        let kind = typed(&self.ext.link);
        let edge = if self.ext.bad { t.c_err() } else if focus { t.c_accent() } else { t.c_line() };
        ui.painter().rect(rect, 9.0, mixc(t.bg, t.fg, 0.05), Stroke::new(if focus { 1.5_f32 } else { 1.0 }, edge), StrokeKind::Inside);
        let (icon, tint) = match &kind { Typed::Folder => ("folder", t.c_accent()), Typed::Repo(_) => ("git-branch", t.c_accent()), _ => ("link", t.c_dim()) };
        paint_icon(ui, Pos2::new(rect.left() + 20.0, rect.center().y), icon, tint, 16.0);

        let mut right = rect.right() - 6.0;
        let mut go = false;
        if self.ext.fetching {
            ui.put(Rect::from_center_size(Pos2::new(right - 14.0, rect.center().y), Vec2::splat(18.0)), egui::Spinner::new().size(16.0).color(t.c_accent()));
            right -= 32.0;
        } else if kind != Typed::Empty {
            let g = ui.painter().layout_no_wrap(tr("Install").into(), FontId::proportional(13.0), t.c_bg());
            let b = Rect::from_min_max(Pos2::new(right - g.size().x - 24.0, rect.top() + 6.0), Pos2::new(right, rect.bottom() - 6.0));
            let r = ui.interact(b, Id::new("ext-install"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().rect_filled(b, 6.0, if r.hovered() { mixc(t.accent, t.fg, 0.2) } else { t.c_accent() });
            ui.painter().galley(b.center() - g.size() / 2.0, g, t.c_bg());
            go = r.clicked();
            right = b.left() - 10.0;
        }
        // com o endereço comprido, o que importa é "dono/projeto"
        if let Typed::Repo(name) = &kind {
            let w = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(12.5), t.c_accent()).size().x.min(rect.width() * 0.35);
            line(ui, Pos2::new(right - w, rect.center().y), name, 12.5, t.c_accent(), w + 1.0);
            right -= w + 12.0;
        }
        let field = Rect::from_min_max(Pos2::new(rect.left() + 36.0, rect.top() + 4.0), Pos2::new(right, rect.bottom() - 4.0));
        let r = ui.put(field, egui::TextEdit::singleline(&mut self.ext.link).id(id).frame(false).hint_text(RichText::new(tr("Paste a link or a folder")).color(with_alpha(t.c_dim(), 0.8))).font(FontId::proportional(13.5)).vertical_align(egui::Align::Center).desired_width(field.width()));
        if r.changed() { self.ext.note(false, String::new()); }
        if go || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) { self.ext_fetch(); }

        if !self.ext.msg.is_empty() {
            let (icon, c) = if self.ext.bad { ("alert", t.c_err()) } else if self.ext.fetching { ("download", t.c_dim()) } else { ("check", col(t.str_)) };
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(24.0, 20.0), Sense::hover());
                paint_icon(ui, r.center(), icon, c, 14.0);
                ui.label(RichText::new(&self.ext.msg).size(12.0).color(c));
            });
        }
    }

    /// Uma extensão; clicar mostra as permissões. `true` = o usuário confirmou que quer remover.
    fn ext_row(&mut self, ui: &mut Ui, i: &ExtInfo) -> bool {
        let t = self.theme;
        let m = &i.manifest;
        let shown = |text: &str| if i.bundled { tr(text).to_string() } else { self.ext.host.translator.borrow_mut().shown(&m.id, text) };
        let (name, about) = (shown(&m.name), shown(&m.description));
        let problem = match &i.state {
            State::Active => None,
            State::Failed(e) => Some((tr_args("error: {e}", &[("e", e)]), t.c_err())),
            State::Blocked(e) => Some((tr_args("blocked: {e}", &[("e", &tr(e))]), t.c_warn())),
        };
        let id = Id::new(("ext-row", &m.id, i.bundled));
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(problem.is_some());
        let sure_id = id.with("sure");
        let sure = ui.data(|d| d.get_temp::<bool>(sure_id)).unwrap_or(false);
        let mut remove = false;

        egui::Frame::new().fill(mixc(t.bg, t.fg, 0.035)).corner_radius(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            if row.hovered() { ui.painter().rect_filled(rect, 8.0, t.c_hover()); }
            let tile = Rect::from_center_size(Pos2::new(rect.left() + 26.0, rect.center().y), Vec2::splat(32.0));
            ui.painter().rect_filled(tile, 7.0, mixc(t.bg, t.accent, 0.13));
            match m.icon.as_ref().and_then(|n| self.ext.host.asset(&m.id, n)) {
                Some(svg) => crate::crisp::icon(ui, &format!("ext-list-{}", m.id), svg.into_bytes(), t.c_accent(), tile.center(), 18.0),
                None => paint_icon(ui, tile.center(), "package", t.c_accent(), 18.0),
            }

            // da direita para a esquerda: abrir, remover, permissões
            let mut x = rect.right() - 18.0;
            paint_icon(ui, Pos2::new(x, rect.center().y), if open { "chevron-down" } else { "chevron-right" }, t.c_dim(), 12.0);
            x -= 26.0;
            if !i.bundled {
                if sure {
                    let g = ui.painter().layout_no_wrap(tr("Remove").into(), FontId::proportional(12.0), t.c_err());
                    let b = Rect::from_min_max(Pos2::new(x + 12.0 - g.size().x - 16.0, rect.center().y - 12.0), Pos2::new(x + 12.0, rect.center().y + 12.0));
                    let r = ui.interact(b, id.with("yes"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.painter().rect(b, 6.0, with_alpha(t.c_err(), if r.hovered() { 0.25 } else { 0.1 }), Stroke::new(1.0_f32, t.c_err()), StrokeKind::Inside);
                    ui.painter().galley(b.center() - g.size() / 2.0, g, t.c_err());
                    remove = r.clicked();
                    if remove || r.clicked_elsewhere() { ui.data_mut(|d| d.insert_temp(sure_id, false)); }
                    x = b.left() - 16.0;
                } else {
                    if tool(ui, Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::splat(24.0)), id.with("trash"), "trash", tr("Remove"), t.c_dim(), t.c_err(), t) { ui.data_mut(|d| d.insert_temp(sure_id, true)); }
                    x -= 26.0;
                }
            }
            let shield = Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::splat(24.0));
            paint_icon(ui, shield.center(), "shield", risk_color(m.permissions.max_risk(), t), 14.0);
            ui.interact(shield, id.with("shield"), Sense::hover()).on_hover_ui(|ui| permissions(ui, i, t));

            let (left, max) = (rect.left() + 54.0, shield.left() - 8.0);
            let top = if about.is_empty() { rect.center().y } else { rect.top() + 16.0 };
            let w = line(ui, Pos2::new(left, top), &name, 13.5, t.c_fg(), max - left);
            let extra = if i.bundled { tr("built-in").to_string() } else { format!("v{}", m.version) };
            line(ui, Pos2::new(left + w + 8.0, top), &extra, 11.0, t.c_dim(), max - left - w - 8.0);
            line(ui, Pos2::new(left, rect.top() + 33.0), &about, 11.5, t.c_dim(), max - left);
            if row.clicked() { open = !open; ui.data_mut(|d| d.insert_temp(id, open)); }

            if open {
                egui::Frame::new().inner_margin(egui::Margin { left: 54, right: 12, top: 0, bottom: 10 }).show(ui, |ui| {
                    if let Some((text, c)) = &problem { ui.label(RichText::new(text).size(12.0).color(*c)); }
                    permissions(ui, i, t);
                    if let Some(g) = self.ext.reg.get(&m.id) { ui.label(RichText::new(&g.source).size(11.0).color(with_alpha(t.c_dim(), 0.9))); }
                });
            }
        });
        remove
    }
}

fn permissions(ui: &mut Ui, i: &ExtInfo, t: &Theme) {
    for l in i.manifest.permissions.lines() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.0, risk_color(l.risk, t));
            ui.label(RichText::new(both(&l.text, &l.original)).size(11.5).color(t.c_dim()));
        });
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
}
