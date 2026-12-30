//! Agentes do Claude Code, do Codex e do OpenCode nesta máquina: lê (só lê) o que cada um grava.
//! `claude`, `codex` e `opencode` entendem cada formato, `scan` junta tudo e `feed` atualiza em segundo plano.

pub mod claude;
pub mod clean;
pub mod codex;
pub mod feed;
pub mod finished;
#[cfg(test)]
mod finished_tests;
pub mod files;
pub mod opencode;
pub mod parse;
pub mod scan;
pub mod tail;
#[cfg(test)]
mod tests;

use serde_json::{json, Value};
use std::sync::Arc;

/// Algo que um agente fez, disse ou recebeu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Event {
    pub seq: u64,
    pub at: i64,
    /// "user", "say", "tool", "message", "report" ou "notice"
    pub kind: &'static str,
    pub tool: String,
    pub title: String,
    pub text: String,
    pub result: Option<String>,
    pub ok: Option<bool>,
    pub ms: Option<i64>,
    /// Mensagens: o outro lado, como está no registro (`PARENT` = quem criou o agente).
    pub peer: Option<String>,
    pub incoming: bool,
}

pub const PARENT: &str = "@parent";

#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    /// "claude", "codex" ou "opencode"
    pub provider: &'static str,
    pub id: String,
    pub parent: Option<String>,
    pub session: String,
    pub title: String,
    pub role: String,
    pub model: String,
    pub effort: String,
    /// "working", "waiting", "done" ou "stopped"
    pub state: &'static str,
    /// A sessão está aberta agora.
    pub live: bool,
    pub cwd: String,
    /// Pasta em que a conversa principal começou.
    pub project: String,
    pub started: i64,
    pub updated: i64,
    /// Tokens na última chamada ao modelo.
    pub context: u64,
    pub tools: u64,
    pub events: Vec<Arc<Event>>,
    /// O que está executando agora.
    pub now: Option<Arc<Event>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link { pub from: String, pub to: String, pub owner: String, pub event: Arc<Event> }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub agents: Vec<Agent>,
    pub links: Vec<Link>,
    /// Tarefas anunciadas pelos agentes (ver `tasks`).
    pub tasks: Vec<Value>,
    /// Nomes que o usuário deu, por agente (ver `tasks::names`).
    pub names: std::collections::HashMap<String, String>,
}

const LINE: usize = 240;

impl Snapshot {
    /// Um item por provedor e projeto, os abertos agora primeiro e depois os mais recentes.
    pub fn projects(&self) -> Value {
        struct Project<'a> { provider: &'a str, path: &'a str, agents: usize, working: usize, live: bool, updated: i64 }
        let mut v: Vec<Project> = Vec::new();
        for a in &self.agents {
            let i = v.iter().position(|p| p.provider == a.provider && p.path == a.project).unwrap_or_else(|| { v.push(Project { provider: a.provider, path: &a.project, agents: 0, working: 0, live: false, updated: 0 }); v.len() - 1 });
            let p = &mut v[i];
            p.agents += 1;
            p.working += (a.state == "working") as usize;
            p.live |= a.live;
            p.updated = p.updated.max(a.updated);
        }
        v.sort_by_key(|p| (!p.live, std::cmp::Reverse(p.updated)));
        Value::Array(v.iter().map(|p| json!({ "provider": p.provider, "path": p.path, "agents": p.agents, "working": p.working, "live": p.live, "updated": p.updated })).collect())
    }

    /// Resumo dos agentes de um projeto e das mensagens entre eles.
    pub fn list(&self, provider: &str, project: &str) -> Value {
        let here: std::collections::HashSet<&str> = self.agents.iter().filter(|a| a.provider == provider && a.project == project).map(|a| a.id.as_str()).collect();
        let agents: Vec<Value> = self.agents.iter().filter(|a| here.contains(a.id.as_str())).map(|a| json!({
            "provider": a.provider, "project": a.project, "id": a.id, "parent": a.parent, "session": a.session, "title": a.title, "name": self.names.get(&a.id).map_or("", String::as_str), "role": a.role, "model": a.model, "effort": a.effort,
            "state": a.state, "live": a.live, "cwd": a.cwd, "started": a.started, "updated": a.updated, "context": a.context, "tools": a.tools,
            "now": a.now.as_ref().map(|e| brief(e)),
        })).collect();
        let links: Vec<Value> = self.links.iter().filter(|l| here.contains(l.from.as_str()) && here.contains(l.to.as_str())).map(|l| {
            let mut v = brief(&l.event);
            v["from"] = json!(l.from);
            v["to"] = json!(l.to);
            v["owner"] = json!(l.owner);
            v
        }).collect();
        json!({ "agents": agents, "links": links })
    }

    pub fn events(&self, id: &str, limit: usize) -> Value {
        Value::Array(self.agents.iter().find(|a| a.id == id).map(|a| a.events[a.events.len().saturating_sub(limit)..].iter().map(|e| brief(e)).collect()).unwrap_or_default())
    }

    /// Um acontecimento com o texto e a saída inteiros (até o limite guardado).
    pub fn event(&self, id: &str, seq: u64) -> Value {
        let Some(e) = self.agents.iter().find(|a| a.id == id).and_then(|a| a.events.iter().find(|e| e.seq == seq)) else { return Value::Null };
        let mut v = brief(e);
        v["text"] = json!(e.text);
        v["result"] = json!(e.result);
        v
    }
}

/// Subagentes ficam na sessão e no projeto de quem os criou; pai que não está na lista não conta.
fn adopt(agents: &mut [Agent]) {
    let index: std::collections::HashMap<String, usize> = agents.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
    for i in 0..agents.len() {
        let mut top = i;
        // limite de passos: os dados podem ter um círculo
        for _ in 0..64 { match agents[top].parent.as_ref().and_then(|p| index.get(p)) { Some(p) if *p != i => top = *p, _ => break } }
        if agents[i].parent.as_ref().is_some_and(|p| !index.contains_key(p)) { agents[i].parent = None; }
        if top != i {
            let (session, project, live) = (agents[top].id.clone(), agents[top].project.clone(), agents[top].live);
            let a = &mut agents[i];
            a.session = session;
            a.project = project;
            a.live |= live;
        }
    }
}

fn brief(e: &Event) -> Value {
    json!({ "seq": e.seq, "at": e.at, "kind": e.kind, "tool": e.tool, "title": clean::one_line(&e.title, LINE), "text": clean::one_line(&e.text, LINE),
        "ok": e.ok, "ms": e.ms, "incoming": e.incoming, "running": e.kind == "tool" && e.ok.is_none() })
}
