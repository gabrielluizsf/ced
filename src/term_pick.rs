//! Em qual terminal os botões de executar e de testar rodam: nunca num em uso pelo dono.
use crate::app::App;
use crate::i18n::{tr, tr_args};
use crate::terminal::Pane;

/// Livre, ou ainda com o que um destes botões iniciou: aí o botão recomeça no mesmo lugar.
fn ours(p: &Pane) -> bool { p.ours || crate::remote_term::free(p) }

impl App {
    /// Roda `cmd` e devolve o terminal. `name`: o nome que ele recebe, e o primeiro a ser procurado. `taken`: já usados agora.
    fn run_in_own(&mut self, name: &str, cmd: &str, dir: &str, taken: &[i32]) -> Result<i32, String> {
        self.term_visible = true;
        self.ensure_panes();
        let mut ids = self.layout.leaves();
        ids.retain(|id| !taken.contains(id) && self.panes.get(id).is_some_and(ours));
        // no mesmo lugar da última vez; senão, o que está em uso na tela
        ids.sort_by_key(|id| (self.panes[id].label != name || !self.panes[id].ours, *id != self.active_term));
        let id = match ids.first() { Some(id) => *id, None => self.split_last()? };
        let wake = self.wake.clone();
        let p = self.panes.get_mut(&id).ok_or_else(|| tr("all terminals are busy").to_string())?;
        p.exec(cmd, dir, wake)?;
        p.label = name.to_string();
        p.ours = true;
        Ok(id)
    }

    pub fn term_exec(&mut self, cmd: &str) {
        let cwd = self.term_cwd();
        if let Err(e) = self.run_in_own("", cmd, &cwd, &[]) { self.status = format!("Terminal: {e}"); }
    }

    /// Cada suíte no seu terminal.
    pub fn run_suites(&mut self, root: &str, suites: &[crate::suites::Suite]) {
        let mut used = Vec::new();
        for s in suites {
            match self.run_in_own(&s.label(root), &s.cmd, &s.dir, &used) {
                Ok(id) => used.push(id),
                Err(e) => { self.status = format!("Terminal: {e}"); return; }
            }
        }
        self.status(tr_args("Testing: {suites}", &[("suites", &suites.iter().map(|s| s.label(root)).collect::<Vec<_>>().join(" + "))]));
    }
}

#[cfg(test)]
#[path = "term_pick_tests.rs"]
mod tests;
