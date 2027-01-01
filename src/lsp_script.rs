//! O instalador de um servidor de linguagem, para ler antes de instalar: um popup com o mesmo texto que vai rodar.
use crate::app::App;
use crate::i18n::{tr, tr_args};
use crate::lang::{self, Lang};
use crate::ui::take_key;
use eframe::egui::{self, text::LayoutJob, FontId, Key, RichText, Vec2};

pub struct Script { title: String, text: String, job: LayoutJob }

impl App {
    pub fn show_lsp_script(&mut self, l: &'static Lang) {
        let Some(script) = lang::lsp_install_script(l) else { return };
        // a marca invisível do começo é só para o PowerShell
        let text = script.trim_start_matches('\u{feff}').to_string();
        let colors = if cfg!(windows) { crate::ps_colors::colors(&text, self.theme) } else { self.hl.colors(&text, "x.sh", self.theme) };
        let job = crate::highlight::build_job(&text, &colors, &[], &FontId::monospace(12.5), f32::INFINITY);
        self.lsp_script = Some(Script { title: tr_args("{lang} server installer", &[("lang", &l.name)]), text, job });
    }

    /// Por cima da pergunta de instalar, que continua aberta embaixo.
    pub fn ui_lsp_script(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.lsp_script else { return };
        let t = self.theme;
        let mut close = take_key(ctx, Key::Escape, false, false, false);
        let screen = ctx.screen_rect();
        egui::Area::new("lsp-script-back".into()).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(110));
            close |= ui.allocate_rect(screen, egui::Sense::click_and_drag()).clicked();
        });
        let size = Vec2::new((screen.width() - 64.0).min(820.0), (screen.height() - 120.0).min(560.0));
        let w = egui::Window::new(s.title.as_str()).id("lsp-script".into()).order(egui::Order::Tooltip).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size(size).show(ctx, |ui| {
            egui::Frame::new().fill(t.c_bg()).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
                egui::ScrollArea::both().auto_shrink([false, false]).max_height(size.y - 56.0).show(ui, |ui| {
                    ui.add(egui::Label::new(s.job.clone()).extend().selectable(true));
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                close |= ui.add(egui::Button::new(RichText::new(tr("Close")).color(t.c_bg()).strong()).fill(t.c_accent())).clicked();
                if ui.button(tr("Copy")).clicked() { ui.ctx().copy_text(s.text.clone()); }
            });
        });
        // um clique no fundo o traria para a frente do código
        if let Some(w) = w { ctx.move_to_top(w.response.layer_id); }
        if close { self.lsp_script = None; }
    }
}

#[cfg(test)]
#[path = "lsp_script_tests.rs"]
mod tests;
