//! Terminais comandados por agentes: abrir, rodar, ler e fechar.
//! Um terminal ocupado nunca recebe texto: pode haver ali outro agente ou um programa seu esperando resposta.

use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::remote::arg;
use crate::term_layout::SplitDir;
use crate::terminal::Pane;
use serde_json::{json, Value};
use std::path::Path;

const MAX_LINES: u64 = 2000;
const MAX_COMMAND: usize = 20_000;

// no macOS não dá para saber se um terminal está ocupado
pub(crate) fn free(p: &Pane) -> bool { !p.started() || (cfg!(any(target_os = "linux", windows)) && p.jobs().is_empty() && !p.has_pending()) }

impl App {
    pub(crate) fn remote_terminals(&self) -> Value {
        let v: Vec<Value> = self.layout.leaves().iter().filter_map(|id| self.panes.get(id)).map(|p| json!({
            "id": p.id, "name": if p.label.is_empty() { &p.title } else { &p.label }, "started": p.started(), "folder": p.cwd(), "running": p.jobs(), "free": free(p), "active": p.id == self.active_term })).collect();
        json!({ "visible": self.term_visible, "list": v })
    }

    fn remote_pane(&self, a: &Value) -> Result<i32, String> {
        let id = a.get("id").and_then(Value::as_i64).ok_or_else(|| tr_args("missing: {name}", &[("name", &"id")]))?;
        i32::try_from(id).ok().filter(|id| self.layout.has(*id) && self.panes.contains_key(id)).ok_or_else(|| tr_args("there is no terminal {id}", &[("id", &id)]))
    }

    fn needs_folder(&self) -> Result<(), String> { if self.root.is_none() { Err(tr("Open a folder first").into()) } else { Ok(()) } }

    pub(crate) fn remote_term(&mut self, op: &str, a: &Value) -> Result<Value, String> {
        match op {
            "term_open" => {
                self.needs_folder()?;
                self.ensure_panes();
                let dir = if a.get("direction").and_then(Value::as_str) == Some("down") { SplitDir::Down } else { SplitDir::Right };
                let leaves = self.layout.leaves();
                // o primeiro ainda nem começou: é ele
                let id = match leaves.iter().find(|id| self.panes.get(id).is_some_and(|p| !p.started())) {
                    Some(id) => *id,
                    None if leaves.len() >= crate::remote::MAX_PANES => return Err(tr("too many terminals open").into()),
                    None => leaves.last().and_then(|l| self.layout.split(*l, dir)).ok_or_else(|| tr("too many terminals open").to_string())?,
                };
                self.term_visible = true;
                self.term_start(id);
                Ok(json!({ "id": id }))
            }
            "term_run" => {
                self.needs_folder()?;
                let cmd = arg(a, "command")?.trim_end().to_string();
                if cmd.len() > MAX_COMMAND || cmd.chars().any(|c| c.is_control() && c != '\n' && c != '\t') { return Err(tr("the command is too long or has control characters").into()); }
                let dir = match a.get("folder").and_then(Value::as_str) { Some(p) => Some(self.full_path(p)), None => None };
                if dir.as_deref().is_some_and(|d| !Path::new(d).is_dir()) { return Err(tr("The folder no longer exists").into()); }
                let id = if a.get("id").is_some() { self.remote_pane(a)? } else { self.free_pane()? };
                let (cwd, wake) = (dir.clone().unwrap_or_else(|| self.term_cwd()), self.wake.clone());
                let p = self.panes.get_mut(&id).ok_or_else(|| tr("all terminals are busy").to_string())?;
                if !free(p) { return Err(tr("this terminal is busy: nothing was typed in it").into()); }
                // um shell já aberto pode estar em outra pasta
                let line = match &dir { Some(d) if p.started() && p.cwd().as_ref() != Some(d) => format!("{}\n{cmd}", quote_path_for_cd(d)), _ => cmd };
                p.exec(&line, &cwd, wake)?;
                self.term_visible = true;
                Ok(json!({ "id": id, "note": "Started. Read the output with editor_terminal_read." }))
            }
            "term_read" => {
                let id = self.remote_pane(a)?;
                let n = a.get("lines").and_then(Value::as_u64).unwrap_or(100).clamp(1, MAX_LINES) as usize;
                let p = &self.panes[&id];
                Ok(json!({ "id": id, "running": p.jobs(), "free": free(p), "text": p.text(n) }))
            }
            "term_close" => {
                let id = self.remote_pane(a)?;
                if free(&self.panes[&id]) { self.term_close(id); return Ok(Value::String(format!("terminal {id} closed"))); }
                if self.modal.is_some() { return Err(tr("the user has a dialog open").into()); }
                let jobs = self.panes[&id].jobs();
                self.modal = Some(Modal::Confirm { msg: App::jobs_msg(&jobs, tr("Close this terminal")), ok: tr("Close anyway").into(), danger: true, action: ConfirmAction::CloseTerm(id) });
                Ok(Value::String("something is running there: Ced is asking the user".into()))
            }
            _ => Err(tr_args("unknown operation: {name}", &[("name", &op)])),
        }
    }
}
