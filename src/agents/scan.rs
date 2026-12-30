//! Junta os três provedores num retrato só e liga as mensagens a quem enviou e recebeu.

use super::claude::Claude;
use super::codex::Codex;
use super::files::env_dir;
use super::opencode::OpenCode;
use super::{Agent, Event, Link, Snapshot, PARENT};
use crate::platform::home_dir;
use std::path::PathBuf;

pub struct World { claude: Claude, codex: Codex, opencode: OpenCode }

impl World {
    pub fn new(claude: PathBuf, codex: PathBuf, opencode: PathBuf) -> World { World { claude: Claude::new(claude), codex: Codex::new(codex), opencode: OpenCode::new(opencode) } }

    /// Onde cada programa grava nesta máquina.
    pub fn local() -> World {
        World::new(env_dir("CLAUDE_CONFIG_DIR", || home_dir().join(".claude")), env_dir("CODEX_HOME", || home_dir().join(".codex")),
            env_dir("XDG_DATA_HOME", || home_dir().join(".local/share")).join("opencode/opencode.db"))
    }

    pub fn refresh(&mut self, now: i64) -> Snapshot {
        let mut agents = self.claude.refresh(now);
        agents.extend(self.codex.refresh(now));
        agents.extend(self.opencode.refresh(now));
        let links = links(&agents);
        Snapshot { agents, links, ..Snapshot::default() }
    }
}

/// Mensagens entre agentes conhecidos, em ordem de tempo.
fn links(agents: &[Agent]) -> Vec<Link> {
    let mut out = Vec::new();
    for a in agents {
        for e in a.events.iter().filter(|e| matches!(e.kind, "message" | "report")) {
            let Some(other) = peer(agents, a, e) else { continue };
            let (from, to) = if e.incoming { (other, a.id.clone()) } else { (a.id.clone(), other) };
            if from != to { out.push(Link { from, to, owner: a.id.clone(), event: e.clone() }); }
        }
    }
    out.sort_by_key(|l| l.event.at);
    out
}

/// O destinatário pode ser o identificador, o nome ou "main" (a sessão).
fn peer(agents: &[Agent], a: &Agent, e: &Event) -> Option<String> {
    let name = e.peer.as_deref()?;
    if name == PARENT { return a.parent.clone(); }
    if name == "main" { return Some(a.session.clone()); }
    // o Codex usa um caminho: "/root/pesquisa"
    let short = name.rsplit('/').next().unwrap_or(name);
    let hit = |x: &&Agent| x.id == name || x.title == name || x.role == short || x.title == short;
    let known = || agents.iter().filter(|x| x.provider == a.provider);
    known().filter(|x| x.session == a.session).find(hit).or_else(|| known().find(hit)).map(|x| x.id.clone())
}
