//! Um passo de uma tarefa, como texto ("Pintar ~3m") e como JSON.

use crate::agents::clean;
use serde_json::{json, Value};

const DAY: i64 = 24 * 3600;
const MAX_NAME: usize = 200;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    pub name: String,
    /// "todo", "running", "done" ou "failed"
    pub state: String,
    pub note: String,
    /// Milissegundos desde 1970; 0 = ainda não.
    pub start: i64,
    pub end: i64,
    /// Espera o usuário: não tem tempo previsto.
    pub you: bool,
    /// Segundos que o agente estimou; 0 = não disse.
    pub guess: i64,
}

impl Step {
    /// "Nome ~30s", "Nome ~6m", "Nome ~1h" ou "Nome ~you" (também "~você").
    pub fn parse(text: &str) -> Step {
        let text = clean::one_line(text, MAX_NAME);
        let plain = Step { name: text.clone(), state: "todo".into(), ..Step::default() };
        let Some((name, time)) = text.rsplit_once(" ~").map(|(n, t)| (n.trim_end().to_string(), t)) else { return plain };
        if name.is_empty() { return plain; }
        if matches!(time, "you" | "voc\u{ea}" | "voce") { return Step { name, you: true, ..plain }; }
        let unit = match time.chars().last() { Some('s') => 1, Some('m') => 60, Some('h') => 3600, _ => return plain };
        match time[..time.len() - 1].parse::<i64>() { Ok(n) if (0..10_000).contains(&n) => Step { name, guess: (n * unit).min(DAY), ..plain }, _ => plain }
    }

    pub fn json(&self) -> Value { json!({ "name": self.name, "state": self.state, "note": self.note, "start": self.start, "end": self.end, "you": self.you, "guess": self.guess }) }

    pub fn from_json(v: &Value) -> Step {
        let text = |k: &str| clean::one_line(v.get(k).and_then(Value::as_str).unwrap_or(""), MAX_NAME);
        let int = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0).max(0);
        let state = Some(text("state")).filter(|s| matches!(s.as_str(), "running" | "done" | "failed")).unwrap_or_else(|| "todo".into());
        Step { name: text("name"), state, note: text("note"), start: int("start"), end: int("end"), you: v.get("you").and_then(Value::as_bool).unwrap_or(false), guess: int("guess") }
    }
}
