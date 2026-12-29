//! Codex: um arquivo por conversa em `sessions/AAAA/MM/DD/rollout-<data>-<id>.jsonl`.

use super::files::{dirs, open_files, processes, regular, valid_id, Found};
use super::parse::{describe, millis, result_text, s, Log};
use super::tail::{Tail, LAST, OLD};
use super::{clean, Agent, Event};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const MONTH: i64 = 30 * 24 * 3600 * 1000;
const MAX_LOGS: usize = 40;

#[derive(Default)]
pub struct Chat {
    pub log: Log,
    pub parent: Option<String>,
    pub role: String,
    pub busy: bool,
    known: bool,
    /// Versões novas descrevem cada passo num item próprio; as antigas, só na chamada.
    items: bool,
    calls: HashMap<String, Event>,
}

struct Open { tail: Tail, chat: Chat }

pub struct Codex { base: PathBuf, open: HashMap<PathBuf, Open>, titles: HashMap<String, String>, titles_at: i64 }

impl Chat {
    pub fn line(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let Some(p) = v.get("payload") else { return };
        let at = millis(s(&v, "timestamp")).unwrap_or(self.log.updated);
        if self.log.started == 0 { self.log.started = at; }
        self.log.updated = self.log.updated.max(at);
        match (s(&v, "type"), s(p, "type")) {
            ("session_meta", _) => self.meta(p),
            ("turn_context", _) => {
                self.log.model = clean::one_line(s(p, "model"), 60);
                self.log.effort = clean::one_line(s(p, "effort"), 20);
            }
            ("event_msg", "task_started" | "turn_started") => self.busy = true,
            ("event_msg", "task_complete" | "turn_complete" | "turn_aborted") => { self.busy = false; self.calls.clear(); }
            ("event_msg", "token_count") => if let Some(n) = p.pointer("/info/last_token_usage/input_tokens").and_then(Value::as_u64) { self.log.context = n; },
            ("event_msg", "item_completed") => if let Some(i) = p.get("item") { self.items = true; self.item(p, i, at); },
            ("event_msg", "user_message") if !self.items => self.log.asked(s(p, "message"), at),
            ("event_msg", "agent_message") if !self.items => self.say(s(p, "message"), at),
            ("response_item", "function_call" | "custom_tool_call" | "local_shell_call") => self.call(p, at),
            ("response_item", "function_call_output" | "custom_tool_call_output") => self.output(p, at),
            _ => {}
        }
    }

    /// Só o primeiro conta: a conversa de um subagente pode trazer uma cópia do começo da do pai.
    fn meta(&mut self, p: &Value) {
        if self.known { return; }
        self.known = true;
        self.log.cwd = clean::one_line(s(p, "cwd"), 400);
        let spawn = p.pointer("/source/subagent/thread_spawn").unwrap_or(&Value::Null);
        let first = |k: &str| [s(p, k), s(spawn, k)].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string();
        self.parent = Some(first("parent_thread_id")).filter(|x| valid_id(x));
        self.log.sub = self.parent.is_some();
        if self.log.sub {
            self.log.title = clean::one_line(&first("agent_nickname"), 120);
            let path = first("agent_path");
            self.role = clean::one_line(path.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(&first("agent_role")), 60);
        }
    }

    fn say(&mut self, text: &str, at: i64) { if !text.trim().is_empty() { self.log.add(Event { at, kind: "say", text: text.into(), ..Event::default() }); } }

    fn item(&mut self, p: &Value, i: &Value, at: i64) {
        let kind = s(i, "type");
        let text = || i.get("content").and_then(Value::as_array).into_iter().flatten().map(|b| s(b, "text")).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        let begun = p.get("started_at_ms").and_then(Value::as_i64).filter(|x| *x > 0 && *x <= at).unwrap_or(at);
        let mut e = Event { at: begun, kind: "tool", tool: kind.into(), ok: Some(s(i, "status") != "failed"), ms: Some(at - begun), ..Event::default() };
        match kind {
            "UserMessage" => return self.log.asked(&text(), at),
            "AgentMessage" => return self.say(&text(), at),
            "Reasoning" | "ContextCompaction" | "Plan" | "HookPrompt" => return,
            "CommandExecution" => {
                e.tool = "shell".into();
                e.text = shell_command(i.get("command"));
                e.title = e.text.clone();
                e.result = Some(clean::text(s(i, "aggregated_output"), super::parse::MAX_TEXT));
                e.ok = Some(i.get("exit_code").and_then(Value::as_i64).unwrap_or(0) == 0 && s(i, "status") != "failed");
            }
            "FileChange" => {
                let files = i.get("changes").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
                e.tool = "edit".into();
                e.title = files.join(", ");
                e.text = serde_json::to_string_pretty(i.get("changes").unwrap_or(&Value::Null)).unwrap_or_default();
            }
            "CollabAgentToolCall" if !s(i, "tool").to_lowercase().contains("spawn") => {
                let to = i.pointer("/receiver_thread_ids/0").and_then(Value::as_str).unwrap_or("");
                if s(i, "prompt").is_empty() { return; }
                e = Event { at, kind: "message", tool: s(i, "tool").into(), text: s(i, "prompt").into(), peer: Some(to.into()), ..Event::default() };
            }
            _ => {
                if !s(i, "tool").is_empty() { e.tool = s(i, "tool").into(); }
                let input = i.get("arguments").unwrap_or(i);
                (e.title, e.text) = describe(kind, input);
            }
        }
        self.log.tools += 1;
        self.log.add(e);
    }

    fn call(&mut self, p: &Value, at: i64) {
        let name = [s(p, "name"), "shell"].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
        let raw = [s(p, "arguments"), s(p, "input")].into_iter().find(|x| !x.is_empty()).unwrap_or("");
        let args: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        if matches!(name, "send_message" | "send_input" | "followup_task" | "assign_task") {
            let to = ["target", "id", "agent_id", "task_name"].iter().map(|k| s(&args, k)).find(|x| !x.is_empty()).unwrap_or("");
            let text = ["message", "input"].iter().map(|k| s(&args, k)).find(|x| !x.is_empty()).unwrap_or("");
            self.log.add(Event { at, kind: "message", tool: name.into(), text: text.into(), peer: Some(to.into()), ..Event::default() });
            return;
        }
        let script = script_command(raw);
        let command = if script.is_empty() { [shell_command(args.get("command")), s(&args, "cmd").to_string(), shell_command(p.pointer("/action/command"))].into_iter().find(|x| !x.is_empty()).unwrap_or_default() } else { script };
        let (tool, title, text) = if !command.is_empty() { ("shell".into(), command.clone(), command) }
            else if args.is_object() { let (a, b) = describe(name, &args); (name.to_string(), a, b) }
            else { (name.to_string(), clean::one_line(raw, 200), raw.to_string()) };
        if self.calls.len() > 64 { self.calls.clear(); }
        self.calls.insert(s(p, "call_id").into(), Event { at, kind: "tool", tool: clean::one_line(&tool, 80), title: clean::text(&title, 400), text: clean::text(&text, super::parse::MAX_TEXT), ..Event::default() });
    }

    fn output(&mut self, p: &Value, at: i64) {
        let Some(mut e) = self.calls.remove(s(p, "call_id")) else { return };
        if self.items { return; }
        e.ok = Some(true);
        e.ms = Some((at - e.at).max(0));
        let out = p.get("output");
        e.result = Some(clean::text(&result_text(out.map(|o| if o.is_object() { o.get("content").unwrap_or(o) } else { o })), super::parse::MAX_TEXT));
        self.log.tools += 1;
        self.log.add(e);
    }

    pub fn running(&self) -> Option<Event> { self.calls.values().max_by_key(|e| e.at).cloned() }
}

/// ["/bin/zsh", "-lc", "ls"] ou "ls".
fn shell_command(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Array(a)) => {
            let w: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
            if w.len() == 3 && w[1].starts_with('-') && w[1].ends_with('c') { w[2].to_string() } else { w.join(" ") }
        }
        _ => String::new(),
    }
}

/// O comando dentro de `tools.exec_command({cmd:"…"})`.
fn script_command(code: &str) -> String {
    let Some(i) = code.find("exec_command(") else { return String::new() };
    let rest = &code[i..];
    let Some(k) = rest.find("cmd") else { return String::new() };
    let Some(q) = rest[k..].find('"') else { return String::new() };
    serde_json::Deserializer::from_str(&rest[k + q..]).into_iter::<String>().next().and_then(Result::ok).unwrap_or_default()
}

/// rollout-2026-11-27T08-37-32-<id>
fn id_of(name: &str) -> Option<String> {
    let id = name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?.get(20..)?;
    valid_id(id).then(|| id.to_string())
}

impl Codex {
    pub fn new(base: PathBuf) -> Codex { Codex { base, open: HashMap::new(), titles: HashMap::new(), titles_at: 0 } }

    /// Conversas dos últimos dias, da mais recente para a mais antiga.
    fn found(&self, now: i64) -> Vec<Found> {
        let sub = |v: Vec<PathBuf>| v.iter().flat_map(|d| dirs(d)).collect::<Vec<_>>();
        let days = sub(sub(dirs(&self.base.join("sessions"))));
        let mut v: Vec<Found> = days.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).filter_map(|e| {
            let (path, id) = (e.path(), id_of(&e.file_name().to_string_lossy())?);
            let (_, modified) = regular(&path)?;
            (now - modified < 3 * MONTH).then_some(Found { id, path, modified })
        }).collect();
        v.sort_by_key(|f| std::cmp::Reverse(f.modified));
        v.truncate(MAX_LOGS);
        v
    }

    fn read_titles(&mut self) {
        let p = self.base.join("session_index.jsonl");
        let Some((len, at)) = regular(&p) else { return };
        if at == self.titles_at || len > 4 * 1024 * 1024 { return; }
        self.titles_at = at;
        for l in std::fs::read_to_string(&p).unwrap_or_default().lines() {
            if let Ok(v) = serde_json::from_str::<Value>(l) { self.titles.insert(s(&v, "id").into(), clean::one_line(s(&v, "thread_name"), 120)); }
        }
    }

    pub fn refresh(&mut self, now: i64) -> Vec<Agent> {
        let found = self.found(now);
        if found.is_empty() { return Vec::new(); }
        self.read_titles();
        // o Codex mantém aberto o arquivo da conversa em uso
        let used: Option<HashSet<PathBuf>> = processes("codex").map(|v| v.iter().flat_map(|p| open_files(p)).collect());
        let running = |f: &Found| now - f.modified < 2 * 60_000 || used.as_ref().is_some_and(|u| u.contains(&f.path));
        let mut out: Vec<Agent> = Vec::new();
        for f in &found {
            let live = running(f);
            let fresh = || Open { tail: Tail::new(f.path.clone(), if live { LAST } else { OLD }), chat: Chat::default() };
            let o = self.open.entry(f.path.clone()).or_insert_with(fresh);
            if o.tail.shrunk() { *o = fresh(); }
            let chat = &mut o.chat;
            let _ = o.tail.poll(&mut |l| chat.line(l));
            let (c, log) = (&o.chat, &o.chat.log);
            let title = [if log.sub { &log.title } else { self.titles.get(&f.id).unwrap_or(&log.title) }, &log.first_prompt, &c.role].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_else(|| "Codex".into());
            let state = if live && c.busy { "working" } else if live && !log.sub { "waiting" } else if c.busy { "stopped" } else { "done" };
            out.push(Agent {
                provider: "codex", id: f.id.clone(), parent: c.parent.clone(), session: f.id.clone(), title, role: c.role.clone(), model: log.model.clone(), effort: log.effort.clone(),
                state, live, cwd: log.cwd.clone(), project: log.cwd.clone(), started: log.started, updated: log.updated, context: log.context, tools: log.tools,
                events: log.finished_events(state == "done"), now: if state == "working" { c.running().map(std::sync::Arc::new) } else { None },
            });
        }
        self.open.retain(|p, _| found.iter().any(|f| f.path == *p));
        super::adopt(&mut out);
        out
    }
}
