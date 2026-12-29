//! Claude Code: um arquivo por sessão e um por subagente; liga cada um a quem o criou.

use super::parse::Log;
use super::files::{alive, dirs, logs_in, small_json, valid_id, Found};
use super::tail::{Tail, LAST, OLD};
use super::{clean, Agent};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const MONTH: i64 = 30 * 24 * 3600 * 1000;
const MAX_SESSIONS: usize = 24;
/// Subagentes por sessão, os mais recentes.
const MAX_SUBS: usize = 40;

struct Open { tail: Tail, log: Log }

struct Live { name: String, busy: bool }

pub struct Claude { base: PathBuf, open: HashMap<PathBuf, Open> }

fn live_sessions(base: &Path) -> HashMap<String, Live> {
    let mut out = HashMap::new();
    for e in std::fs::read_dir(base.join("sessions")).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "json") { continue; }
        let Some(v) = small_json(&p) else { continue };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        if !valid_id(s("sessionId")) || !v.get("pid").and_then(Value::as_u64).is_some_and(alive) { continue; }
        out.insert(s("sessionId").to_string(), Live { name: clean::one_line(s("name"), 120), busy: s("status") == "busy" });
    }
    out
}

impl Claude {
    pub fn new(base: PathBuf) -> Claude { Claude { base, open: HashMap::new() } }

    /// Lê o que há de novo em `f`.
    fn follow(&mut self, f: &Found, sub: bool, live: bool) -> &Log {
        let fresh = || Open { tail: Tail::new(f.path.clone(), if live { LAST } else { OLD }), log: Log::new(sub) };
        let o = self.open.entry(f.path.clone()).or_insert_with(fresh);
        // o arquivo foi trocado: o que já foi lido não vale mais
        if o.tail.shrunk() { *o = fresh(); }
        let log = &mut o.log;
        // sem acesso agora: fica o que já se sabia
        let _ = o.tail.poll(&mut |l| log.line(l));
        &o.log
    }

    pub fn refresh(&mut self, now: i64) -> Vec<Agent> {
        let live = live_sessions(&self.base);
        let mut sessions: Vec<Found> = dirs(&self.base.join("projects")).iter().flat_map(|d| logs_in(d, "")).collect();
        sessions.sort_by_key(|f| (!live.contains_key(&f.id), std::cmp::Reverse(f.modified)));
        sessions.retain(|f| live.contains_key(&f.id) || now - f.modified < MONTH);
        sessions.truncate(MAX_SESSIONS);

        let mut out: Vec<Agent> = Vec::new();
        let mut seen = HashSet::new();
        for f in &sessions {
            let status = live.get(&f.id);
            let subs_dir = f.path.with_extension("").join("subagents");
            seen.insert(f.path.clone());
            let log = self.follow(f, false, status.is_some());
            let title = [status.map(|l| l.name.as_str()).unwrap_or(""), &log.title, &log.first_prompt, "Claude Code"].into_iter().find(|t| !t.is_empty()).unwrap_or_default().to_string();
            let state = match status { Some(l) if l.busy => "working", Some(_) => "waiting", None => "done" };
            let main = agent(f, log, title, None, &f.id, state, status.is_some());
            let mut spawned: Vec<(String, HashSet<String>)> = vec![(f.id.clone(), log.spawns.clone())];
            let project = main.cwd.clone();
            out.push(main);

            let mut calls: Vec<(usize, String)> = Vec::new();
            for sub in logs_in(&subs_dir, "agent-").into_iter().take(MAX_SUBS) {
                let meta = small_json(&sub.path.with_extension("meta.json")).unwrap_or(Value::Null);
                let m = |k: &str| clean::one_line(meta.get(k).and_then(Value::as_str).unwrap_or(""), 120);
                let finished = meta.get("finished").and_then(Value::as_bool).unwrap_or(false);
                seen.insert(sub.path.clone());
                let log = self.follow(&sub, true, status.is_some());
                let idle = now - sub.modified;
                let state = if finished { "done" } else if status.is_none() { "stopped" }
                    else if idle < 10 * 60_000 || (log.running().is_some() && idle < 60 * 60_000) { "working" } else { "stopped" };
                let title = [m("description"), log.first_prompt.clone(), m("agentType")].into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| sub.id.clone());
                let mut a = agent(&sub, log, title, Some(f.id.clone()), &f.id, state, status.is_some());
                a.role = m("agentType");
                if a.effort.is_empty() { a.effort = m("effort"); }
                spawned.push((sub.id.clone(), log.spawns.clone()));
                a.project = project.clone();
                calls.push((out.len(), m("toolUseId")));
                out.push(a);
            }
            // quem fez a chamada que criou o agente é o pai dele; sem achar, a sessão
            for (i, call) in calls {
                if let Some((owner, _)) = spawned.iter().find(|(_, c)| c.contains(&call)) { if *owner != out[i].id { out[i].parent = Some(owner.clone()); } }
            }
        }
        self.open.retain(|p, _| seen.contains(p));
        out
    }
}

fn agent(f: &Found, log: &Log, title: String, parent: Option<String>, session: &str, state: &'static str, live: bool) -> Agent {
    Agent {
        provider: "claude", id: f.id.clone(), parent, session: session.to_string(), title, role: String::new(), model: log.model.clone(), effort: log.effort.clone(), state, live,
        cwd: log.cwd.clone(), project: log.cwd.clone(), started: log.started, updated: log.updated, context: log.context, tools: log.tools,
        events: log.finished_events(state == "done"), now: if state == "working" { log.running() } else { None },
    }
}
