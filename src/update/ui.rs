//! O botão na barra de cima, a janela de reiniciar e a opção nos Ajustes.
use super::{version, Step};
use crate::app::App;
use crate::dialogs::After;
use crate::i18n::{tr, tr_args};
use eframe::egui::{self, Align2, Button, RichText, Ui, Vec2};

impl App {
    /// Só aparece quando há o que fazer.
    pub fn update_button(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (text, tip) = match &self.update {
            Step::Idle => return,
            Step::Found(r) => (tr("Update"), format!("Ced {}\n\n{}", r.tag, r.notes)),
            Step::Working(r) => (tr("Updating…"), format!("Ced {}", r.tag)),
            Step::Ready(tag) => (tr("Restart"), tr_args("Ced {version} is installed. Restart to use it.", &[("version", tag)])),
        };
        let working = matches!(self.update, Step::Working(_));
        let b = Button::new(RichText::new(text).size(12.5).strong().color(if working { t.c_dim() } else { t.c_bg() })).fill(if working { t.c_hover() } else { t.c_accent() }).min_size(Vec2::new(0.0, 24.0));
        if !ui.add_enabled(!working, b).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() { return; }
        if matches!(self.update, Step::Found(_)) { self.update_now(); } else if self.modal.is_none() { self.modal = Some(crate::app::Modal::Restart); }
    }

    pub fn restart_window(&mut self, ctx: &egui::Context, esc: bool, after: &mut After) {
        let t = self.theme;
        let jobs = self.all_jobs();
        egui::Window::new(tr("Ced was updated")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([440.0, 0.0]).show(ctx, |ui| {
            ui.label(tr("Do you want to restart Ced now to use the new version? Your files are saved first."));
            if !jobs.is_empty() { ui.add_space(6.0); ui.label(RichText::new(App::jobs_msg(&jobs, tr("Restart"))).color(t.c_warn())); }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new(tr("Restart now")).color(t.c_bg()).strong()).fill(t.c_accent())).clicked() { *after = After::Run(Box::new(|a: &mut App| a.restart_now())); }
                if ui.button(tr("Later")).clicked() || esc { *after = After::Close; }
            });
        });
    }

    pub fn updates_section(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.add_space(10.0);
        ui.label(RichText::new(tr("UPDATES")).size(11.0).color(t.c_dim()));
        let mut on = !self.s.no_updates;
        if ui.checkbox(&mut on, tr("Look for new versions on GitHub")).changed() { self.set_updates(on); }
        ui.label(RichText::new(tr_args("This is Ced {version}. Nothing about you or your files is sent.", &[("version", &version::current())])).size(11.0).color(t.c_dim()));
    }
}
