//! Arquivos vindos de fora (gerenciador de arquivos): na árvore são movidos para o projeto; no resto da janela só abrem.
//! O sistema não diz onde foram soltos, mas a posição do mouse chega logo depois: o Ced espera por ela.
use crate::app::App;
use eframe::egui;
use std::path::PathBuf;
use std::time::Duration;

/// Sem saber onde foi solto, vale o que não mexe em nada: abrir.
const WAIT: f64 = 1.0;

pub struct Dropped { paths: Vec<PathBuf>, since: f64 }

impl App {
    pub fn take_dropped(&mut self) {
        let (paths, now) = self.ctx.input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), i.time));
        if paths.is_empty() { return; }
        if self.root.is_none() || self.modal.is_some() { self.open_dropped(paths); } else { self.dropped = Some(Dropped { paths, since: now }); }
    }

    /// Caiu na árvore.
    pub fn import_dropped(&mut self, dir: String) {
        let Some(d) = self.dropped.take() else { return };
        self.ask_move(d.paths.iter().map(|p| crate::settings::canonical(&p.to_string_lossy())).collect(), dir, true);
    }

    /// Depois da árvore: se o mouse está em outro lugar, ou não disse onde está, só abre.
    pub fn drop_elsewhere(&mut self, ctx: &egui::Context) {
        let Some(d) = &self.dropped else { return };
        if ctx.pointer_latest_pos().is_none() && ctx.input(|i| i.time) - d.since < WAIT { ctx.request_repaint_after(Duration::from_millis(50)); return; }
        if let Some(d) = self.dropped.take() { self.open_dropped(d.paths); }
    }

    fn open_dropped(&mut self, paths: Vec<PathBuf>) {
        for p in paths.iter().filter(|p| p.is_file()) { self.open_doc(&crate::settings::canonical(&p.to_string_lossy())); }
    }
}
