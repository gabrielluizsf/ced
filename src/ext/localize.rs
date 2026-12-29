//! Troca, na árvore de interface de uma extensão, só os campos que aparecem como texto. Ações, ids,
//! dados de evento, valores de campos e blocos de código (saída de programa) nunca são tocados.

use super::translator::both;
use crate::translate::Answer;
use serde_json::Value;

const TEXT_KEYS: &[&str] = &["text", "label", "title", "detail", "subtitle", "hint", "tip", "confirm"];
const SKIP: &[&str] = &["payload", "lead", "value"];

pub fn localize(v: &mut Value, look: &mut dyn FnMut(&str) -> Option<Answer>) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(|c| localize(c, look)),
        Value::Object(o) => {
            let code = o.get("t").and_then(Value::as_str) == Some("code");
            let mut partial = None;
            for key in TEXT_KEYS {
                if code && *key == "text" { continue; }
                let Some(Value::String(s)) = o.get_mut(*key) else { continue };
                match look(s) {
                    // confirmação de ação destrutiva: sempre com o original
                    Some(Answer::Full(t)) => *s = if *key == "confirm" { both(&t, s) } else { t },
                    Some(Answer::Partial(t)) if *key == "confirm" => *s = format!("{s}\n(≈ {t})"),
                    Some(Answer::Partial(t)) => partial = Some(t),
                    None => {}
                }
            }
            if let Some(p) = partial { o.insert("partial".into(), Value::String(p)); }
            for (k, c) in o.iter_mut() { if !SKIP.contains(&k.as_str()) { localize(c, look); } }
        }
        _ => {}
    }
}
