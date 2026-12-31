//! A opção nos Ajustes.
use super::choose::{self, Past};
use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{RichText, Ui};

impl App {
    /// Vale na próxima abertura. Voltar para a placa esquece a falha anterior e tenta de novo.
    pub fn set_software(&mut self, on: bool) {
        self.s.software = on;
        if !on { choose::remember(&Past::Fine); }
        self.save_settings();
    }

    pub fn screen_section(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.add_space(10.0);
        ui.label(RichText::new(tr("SCREEN")).size(11.0).color(t.c_dim()));
        let failed = matches!(choose::past(), Past::Bad(_));
        let mut on = self.s.software || failed;
        if ui.checkbox(&mut on, tr("Draw without the graphics card")).changed() { self.set_software(on); }
        let note = if failed { tr("The graphics card did not work here, so Ced draws with the processor.") } else { tr("For a black or broken screen. Changes the next time Ced opens.") };
        ui.label(RichText::new(note).size(11.0).color(t.c_dim()));
    }
}
