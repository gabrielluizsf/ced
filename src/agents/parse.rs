//! Entende as linhas de um registro (uma conversa: a sessão principal ou um subagente).

use super::{clean, Event, PARENT};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

pub const MAX_EVENTS: usize = 400;
pub const MAX_TEXT: usize = 12_000;
const MAX_SPAWNS: usize = 4096;

#[derive(Default)]
pub struct Log {
    /// Conversa de um subagente: o primeiro pedido vem de quem o criou, não do usuário.
    pub sub: bool,
    pub title: String,
    pub first_prompt: String,
    pub model: String,
    pub effort: String,
    pub cwd: String,
    pub started: i64,
    pub updated: i64,
    pub context: u64,
    pub tools: u64,
    pub events: VecDeque<Arc<Event>>,
    /// Chamadas que criaram outros agentes.
    pub spawns: HashSet<String>,
    pending: HashMap<String, u64>,
    next: u64,
}

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }

/// "2026-12-28T15:57:47.838Z" em milissegundos desde 1970.
pub fn millis(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    if b.len() < 19 || !t.is_ascii() { return None; }
    let n = |a: usize, z: usize| t[a..z].parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let frac = if b.get(19) == Some(&b'.') && b.len() >= 23 { n(20, 23).unwrap_or(0) } else { 0 };
    Some((days * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?) * 1000 + frac)
}

/// Título e texto de uma chamada de ferramenta.
pub fn describe(name: &str, input: &Value) -> (String, String) {
    let first = |keys: &[&str]| keys.iter().map(|k| s(input, k)).find(|x| !x.is_empty()).unwrap_or("").to_string();
    let title = match name {
        "Bash" | "shell" => first(&["description", "command", "cmd"]),
        "Agent" | "Task" | "subagent" | "task" => first(&["description", "prompt"]),
        _ => first(&["file_path", "path", "filePath", "url", "query", "pattern", "skill", "description", "title", "command", "prompt", "code", "id"]),
    };
    let text = match first(&["command", "code"]) { c if !c.is_empty() => c, _ => serde_json::to_string_pretty(input).unwrap_or_default() };
    (if title.is_empty() { name.to_string() } else { title }, text)
}

pub fn result_text(c: Option<&Value>) -> String {
    match c {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Array(a)) => a.iter().map(|b| match s(b, "type") { "text" => s(b, "text").to_string(), other => format!("[{other}]") }).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn between<'a>(t: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let a = t.find(open)? + open.len();
    Some(&t[a..a + t[a..].find(close)?])
}

impl Log {
    pub fn new(sub: bool) -> Log { Log { sub, ..Log::default() } }

    pub fn add(&mut self, mut e: Event) -> u64 {
        e.seq = self.next;
        self.next += 1;
        e.title = clean::text(&e.title, 400);
        e.text = clean::text(&e.text, MAX_TEXT);
        if self.events.len() == MAX_EVENTS { self.events.pop_front(); }
        self.events.push_back(Arc::new(e));
        self.next - 1
    }

    pub fn line(&mut self, line: &str) {
        // a maior parte do arquivo são registros internos enormes: nem precisam ser interpretados
        if let Some(rest) = line.strip_prefix("{\"type\":\"") {
            if !["ai-title\"", "user\"", "assistant\""].iter().any(|k| rest.starts_with(k)) { return; }
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let kind = s(&v, "type");
        if kind == "ai-title" { self.title = clean::one_line(s(&v, "aiTitle"), 120); return; }
        if kind != "user" && kind != "assistant" { return; }
        // cópia de um subagente dentro do registro da sessão
        if !self.sub && v.get("isSidechain").and_then(Value::as_bool) == Some(true) { return; }
        let at = millis(s(&v, "timestamp")).unwrap_or(self.updated);
        if self.started == 0 { self.started = at; }
        self.updated = self.updated.max(at);
        // a pasta onde a conversa começou identifica o projeto
        if self.cwd.is_empty() { self.cwd = clean::one_line(s(&v, "cwd"), 400); }
        let Some(m) = v.get("message") else { return };
        if kind == "assistant" { self.assistant(&v, m, at) } else { self.user(&v, m, at) }
    }

    fn assistant(&mut self, v: &Value, m: &Value, at: i64) {
        if !s(m, "model").is_empty() && s(m, "model") != "<synthetic>" { self.model = clean::one_line(s(m, "model"), 60); }
        if !s(v, "effort").is_empty() { self.effort = clean::one_line(s(v, "effort"), 20); }
        if let Some(u) = m.get("usage") {
            let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
            let total = n("input_tokens").saturating_add(n("cache_creation_input_tokens")).saturating_add(n("cache_read_input_tokens"));
            if total > 0 { self.context = total; }
        }
        for b in m.get("content").and_then(Value::as_array).into_iter().flatten() {
            match s(b, "type") {
                "text" if !s(b, "text").trim().is_empty() => { self.add(Event { at, kind: "say", text: s(b, "text").into(), ..Event::default() }); }
                "tool_use" => self.tool(b, at),
                _ => {}
            }
        }
    }

    fn tool(&mut self, b: &Value, at: i64) {
        let (name, id) = (clean::one_line(s(b, "name"), 80), s(b, "id").to_string());
        let input = b.get("input").cloned().unwrap_or(Value::Null);
        self.tools += 1;
        let message = |kind, peer: &str, title: &str, text: &str| Event { at, kind, tool: name.clone(), title: title.into(), text: text.into(), peer: Some(peer.into()), ..Event::default() };
        let e = match name.as_str() {
            "SendMessage" => {
                let body = match input.get("message") { Some(Value::String(x)) => x.clone(), Some(x) => x.to_string(), None => s(&input, "content").to_string() };
                message("message", s(&input, "to"), s(&input, "summary"), &body)
            }
            "SubagentHandback" => message("report", PARENT, "", s(&input, "message")),
            _ => {
                if matches!(name.as_str(), "Agent" | "Task") && self.spawns.len() < MAX_SPAWNS { self.spawns.insert(id.clone()); }
                let (title, text) = describe(&name, &input);
                Event { at, kind: "tool", tool: name, title, text, ..Event::default() }
            }
        };
        let seq = self.add(e);
        if self.pending.len() > MAX_EVENTS { self.pending.clear(); }
        self.pending.insert(id, seq);
    }

    fn user(&mut self, v: &Value, m: &Value, at: i64) {
        let meta = v.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
        match m.get("content") {
            Some(Value::String(t)) => self.said(t, meta, at),
            Some(Value::Array(a)) => for b in a {
                match s(b, "type") {
                    "text" => self.said(s(b, "text"), meta, at),
                    "tool_result" => self.result(b, at),
                    _ => {}
                }
            },
            _ => {}
        }
    }

    fn said(&mut self, t: &str, meta: bool, at: i64) {
        if t.contains("<task-notification>") {
            let text = between(t, "<summary>", "</summary>").unwrap_or("").to_string();
            self.add(Event { at, kind: "notice", text, ..Event::default() });
            return;
        }
        if let Some(c) = t.trim_start().strip_prefix("<command-name>").and_then(|r| r.split("</command-name>").next()) {
            self.add(Event { at, kind: "user", text: c.into(), incoming: true, ..Event::default() });
            return;
        }
        if t.trim_start().starts_with("<local-command") { return; }
        if meta || t.trim_start().starts_with("<system-reminder>") { return; }
        self.asked(t, at);
    }

    /// Um pedido: do usuário ou, no começo de um subagente, de quem o criou.
    pub fn asked(&mut self, t: &str, at: i64) {
        if t.trim().is_empty() { return; }
        let first = self.first_prompt.is_empty();
        if first { self.first_prompt = clean::one_line(t, 120); }
        let e = if self.sub && first { Event { at, kind: "message", text: t.into(), peer: Some(PARENT.into()), incoming: true, ..Event::default() } }
                else { Event { at, kind: "user", text: t.into(), incoming: true, ..Event::default() } };
        self.add(e);
    }

    fn result(&mut self, b: &Value, at: i64) {
        let Some(seq) = self.pending.remove(s(b, "tool_use_id")) else { return };
        let Some(front) = self.events.front().map(|e| e.seq) else { return };
        let Some(e) = seq.checked_sub(front).and_then(|i| self.events.get_mut(i as usize)) else { return };
        let e = Arc::make_mut(e);
        e.ok = Some(b.get("is_error").and_then(Value::as_bool) != Some(true));
        e.ms = Some((at - e.at).max(0));
        e.result = Some(clean::text(&result_text(b.get("content")), MAX_TEXT));
    }

    /// Ferramenta mais recente ainda sem resposta.
    pub fn running(&self) -> Option<Arc<Event>> {
        let seq = *self.pending.values().max()?;
        self.events.iter().rev().find(|e| e.seq == seq).cloned()
    }

    /// Acontecimentos; num agente encerrado que não enviou relatório, a última fala é o relatório dele.
    pub fn finished_events(&self, done: bool) -> Vec<Arc<Event>> {
        let mut v: Vec<Arc<Event>> = self.events.iter().cloned().collect();
        if self.sub && done && !v.iter().any(|e| e.kind == "report") {
            if let Some(e) = v.iter_mut().rev().find(|e| e.kind == "say") { let e = Arc::make_mut(e); e.kind = "report"; e.peer = Some(PARENT.into()); }
        }
        v
    }
}
