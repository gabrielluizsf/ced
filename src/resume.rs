//! Continuar uma conversa fechada: abre o programa dela num terminal livre, na pasta do projeto.
use crate::app::{App, Focus};
use crate::i18n::{tr, tr_args};
use std::path::Path;

/// O comando é sempre um destes; da conversa só entra o identificador, já conferido.
pub fn command(provider: &str, id: &str) -> Option<String> {
    if !crate::agents::files::valid_id(id) || id.starts_with('-') { return None; }
    match provider {
        "claude" => Some(format!("claude --resume {id}")),
        "codex" => Some(format!("codex resume {id}")),
        "opencode" => Some(format!("opencode --session {id}")),
        _ => None,
    }
}

impl App {
    pub fn resume_agent(&mut self, provider: &str, id: &str, dir: &str) {
        if let Err(e) = self.try_resume(provider, id, dir) { self.error_box(tr_args("Could not continue: {e}", &[("e", &e)])); }
    }

    fn try_resume(&mut self, provider: &str, id: &str, dir: &str) -> Result<(), String> {
        let cmd = command(provider, id).ok_or_else(|| tr("this conversation cannot be continued").to_string())?;
        if !Path::new(dir).is_dir() { return Err(tr("The folder no longer exists").into()); }
        let pane = self.free_pane()?;
        let wake = self.wake.clone();
        self.panes.get_mut(&pane).ok_or_else(|| tr("all terminals are busy").to_string())?.exec(&cmd, dir, wake)?;
        self.term_visible = true;
        self.active_term = pane;
        self.focus = Focus::Term;
        Ok(())
    }
}
