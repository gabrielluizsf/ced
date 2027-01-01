//! Atualização do Ced: procura uma versão mais nova no GitHub, baixa, confere e troca o programa quando o usuário pede.
//! O endereço é fixo no código e só vale https: nenhuma configuração aponta para outro lugar.
pub mod check;
pub mod fetch;
pub mod restart;
pub mod swap;
#[cfg(test)]
mod tests;
pub mod ui;
pub mod version;

use crate::app::{App, Modal, Msg};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(30 * 60);

/// O caminho do programa ao abrir: depois da troca, o Linux passa a dizer "(deleted)".
static EXE: OnceLock<PathBuf> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(true);

#[derive(Debug, Clone, PartialEq)]
pub struct Release { pub tag: String, pub notes: String }

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Step { #[default] Idle, Found(Release), Working(Release), Ready(String) }

pub enum Event { Found(Release), Done(Release, Result<(), String>) }

/// Só há arquivos prontos para estes; e o programa de quem está desenvolvendo o Ced não é trocado.
fn updatable(exe: &Path) -> bool {
    cfg!(all(target_arch = "x86_64", any(target_os = "linux", windows))) && !cfg!(debug_assertions) && !exe.components().any(|c| c.as_os_str() == "target")
}

impl App {
    /// Procura agora e a cada meia hora, fora da interface. Sem internet, fica quieto e tenta na próxima.
    pub fn start_updates(&self) {
        let Ok(exe) = std::env::current_exe() else { return };
        swap::clean(&exe);
        #[cfg(windows)]
        {
            // avisar os outros programas pode demorar: fora da interface
            let exe = exe.clone();
            std::thread::spawn(move || crate::install::refresh_listing(&exe));
        }
        if !updatable(&exe) { return; }
        let _ = EXE.set(exe);
        ON.store(!self.s.no_updates, Ordering::Relaxed);
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || loop {
            if ON.load(Ordering::Relaxed) {
                if let Ok(Some(r)) = check::newer() { if tx.send(Msg::Update(Event::Found(r))).is_err() { return; } wake(); }
            }
            std::thread::sleep(EVERY);
        });
    }

    pub fn set_updates(&mut self, on: bool) {
        self.s.no_updates = !on;
        ON.store(on, Ordering::Relaxed);
        if !on && matches!(self.update, Step::Found(_)) { self.update = Step::Idle; }
        self.save_settings();
    }

    pub fn on_update(&mut self, e: Event) {
        match e {
            Event::Found(r) => {
                let known = match &self.update { Step::Idle => None, Step::Working(_) => return, Step::Found(k) => Some(k.tag.as_str()), Step::Ready(k) => Some(k.as_str()) };
                if self.s.no_updates || known.is_some_and(|k| !version::newer(&r.tag, k)) { return; }
                self.update = Step::Found(r);
            }
            Event::Done(r, Ok(())) => {
                self.update = Step::Ready(r.tag);
                // uma janela já aberta não é interrompida: o botão continua lá
                if self.modal.is_none() { self.modal = Some(Modal::Restart); }
            }
            Event::Done(r, Err(e)) => { self.update = Step::Found(r); if self.modal.is_none() { self.error_box(e); } else { self.status(e); } }
        }
    }

    pub fn update_now(&mut self) {
        let Step::Found(r) = self.update.clone() else { return };
        let Some(exe) = EXE.get().cloned() else { return };
        self.update = Step::Working(r.clone());
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let done = fetch::program(&r.tag).and_then(|data| swap::install(&exe, &data, |new| swap::runs(new, &r.tag)));
            let _ = tx.send(Msg::Update(Event::Done(r, done)));
            wake();
        });
    }

    /// Salva tudo, fecha e abre de novo na mesma pasta.
    pub fn restart_now(&mut self) {
        self.save_all();
        if self.modal.is_some() || self.docs.iter().any(|d| d.dirty) {
            if self.modal.is_none() { self.error_box(crate::i18n::tr("A file could not be saved. Save it and restart again.")); }
            return;
        }
        let Some(exe) = EXE.get() else { return };
        restart::ask(exe, self.root.iter().cloned().collect());
        self.allow_close = true;
        self.ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }
}
