//! Painéis de extensão abertos como aba, na mesma faixa dos arquivos.

use crate::app::*;
use crate::svgicons::{self, Icon};
use eframe::egui::{self, FontId, Pos2, Rect, Sense, Stroke, Vec2};

pub enum TabAct { Show(String), Close(String) }

/// Uma aba de extensão: chave, título e ícone.
pub struct ExtTab { key: String, title: String, svg: Option<String> }

/// O painel `front` já mostra o item que a extensão `id` põe na barra? A aba Agents traz os números do computador no topo.
fn shows_itself(front: &str, id: &str) -> bool {
    let ext = front.split('/').next().unwrap_or(front);
    ext == id || (ext == "agents" && id == "machine")
}

impl App {
    /// O painel de extensão que ocupa a área dos arquivos agora.
    pub fn ext_front(&self) -> Option<String> { self.ext.front.clone().filter(|k| self.ext.host.is_docked(k)) }

    /// Itens fixos das extensões na barra de status; a que está aberta em tela cheia já mostra os seus.
    pub fn ext_status_items(&self, ui: &mut egui::Ui) {
        let front = self.ext_front();
        for (id, node) in self.ext.host.status_items() {
            if front.as_deref().is_some_and(|k| shows_itself(k, &id)) { continue; }
            // só mostra: cliques e campos não fazem parte da barra
            crate::ext::render::render(ui, &node, &mut Default::default(), self.theme, &mut Vec::new());
        }
    }

    pub fn ext_dock(&mut self, key: &str) {
        self.ext.host.dock(key);
        self.ext.front = Some(key.to_string());
        self.popup = None;
        self.comp = None;
        self.focus = Focus::Other;
        self.ext_pump();
    }

    pub fn ext_undock(&mut self, key: &str) {
        self.ext.host.undock(key);
        if self.ext.front.as_deref() == Some(key) {
            self.ext.front = self.ext.host.docked().last().filter(|_| self.docs.is_empty()).cloned();
            if self.ext.front.is_none() { if let Some(d) = self.cur_doc() { d.focus_editor = true; } }
        }
        self.ext_pump();
    }

    pub fn ext_tab_list(&self) -> Vec<ExtTab> {
        if self.ext.host.docked().is_empty() { return Vec::new(); }
        let panels = self.ext.host.panels();
        self.ext.host.docked().iter().filter_map(|k| panels.iter().find(|p| p.key == *k))
            .map(|p| ExtTab { key: p.key.clone(), title: p.title.clone(), svg: self.ext.host.asset(&p.ext, &p.icon) }).collect()
    }

    pub fn ext_tab_act(&mut self, act: Option<TabAct>) {
        match act {
            Some(TabAct::Show(k)) => self.ext_dock(&k),
            Some(TabAct::Close(k)) => self.ext_undock(&k),
            None => {}
        }
    }

    /// Conteúdo da aba.
    pub fn ext_tab_body(&mut self, ui: &mut egui::Ui, key: &str) {
        if key.split('/').next() == Some(crate::ext::bundled::MANAGER) { self.ext_manager(ui); return; }
        let events = self.ext_draw(ui, key);
        self.ext_dispatch(key, events);
        if self.modal.is_none() { let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)); self.ext_confirm(ui.ctx(), esc); }
        if self.ext.host.needs_repaint() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); }
    }
}

/// Desenha as abas de extensão com a mesma aparência das de arquivo.
pub fn strip(ui: &mut egui::Ui, tabs: &[ExtTab], front: Option<&str>, t: &crate::theme::Theme, act: &mut Option<TabAct>) {
    for tab in tabs {
        let active = front == Some(tab.key.as_str());
        let fg = if active { t.c_fg() } else { t.c_dim() };
        let galley = ui.painter().layout_no_wrap(tab.title.clone(), FontId::proportional(13.0), fg);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 44.0, 30.0), Sense::click());
        if active { ui.painter().rect_filled(rect, 0.0, t.c_bg()); ui.painter().hline(rect.x_range(), rect.top() + 1.0, Stroke::new(2.0_f32, t.c_accent())); }
        else if resp.hovered() { ui.painter().rect_filled(rect, 0.0, t.c_hover()); }
        if let Some(svg) = &tab.svg {
            crate::crisp::icon(ui, &format!("ext-btn-{}", tab.key.replace('/', "-")), svg.clone().into_bytes(), if active { t.c_accent() } else { t.c_dim() }, Pos2::new(rect.left() + 14.0, rect.center().y), 16.0);
        }
        ui.painter().galley(Pos2::new(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley, fg);
        let xr = Rect::from_center_size(Pos2::new(rect.right() - 11.0, rect.center().y), Vec2::splat(16.0));
        let over_x = resp.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| xr.contains(p));
        if over_x { ui.painter().rect_filled(xr, 4.0, t.c_hover()); }
        svgicons::paint(ui, xr, Icon::X, if over_x { t.c_err() } else { t.c_dim() }, 10.0);
        if resp.middle_clicked() || (resp.clicked() && over_x) { *act = Some(TabAct::Close(tab.key.clone())); }
        else if resp.clicked() { *act = Some(TabAct::Show(tab.key.clone())); }
    }
}

#[cfg(test)]
mod tests {
    use super::shows_itself;

    #[test]
    fn the_machine_numbers_are_not_shown_twice() {
        assert!(shows_itself("agents/main", "machine") && shows_itself("x/main", "x"));
        assert!(!shows_itself("extensions/main", "machine") && !shows_itself("agents/main", "git"));
    }
}
