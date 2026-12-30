//! Painéis das extensões comandados por agentes: abrir, ler e acionar **o que está na tela**.
//! O que pede confirmação continua pedindo, e quem responde é o usuário.

use crate::app::*;
use crate::ext::render::UiEvent;
use crate::i18n::{tr, tr_args};
use crate::remote::arg;
use serde_json::{json, Value};

/// Procura na tela algo que dispare `action` com `payload`; devolve a pergunta de confirmação, se houver.
fn on_screen(v: &Value, action: &str, payload: &Value) -> Option<Option<String>> {
    let has = |k: &str| v.get(k).and_then(Value::as_str) == Some(action);
    let list = |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten();
    let hit = match v.get("t").and_then(Value::as_str) {
        Some("tabs") => has("action") && list("items").any(|i| *payload == json!({ "tab": i["id"] })),
        Some("graph") => (has("action") && list("nodes").any(|n| *payload == json!({ "id": n["id"] }))) || (has("edgeAction") && list("edges").any(|e| *payload == json!({ "from": e["from"], "to": e["to"] }))),
        _ => has("action") && v.get("enabled") != Some(&Value::Bool(false)) && v.get("payload").unwrap_or(&Value::Null) == payload,
    };
    if hit { return Some(v.get("confirm").and_then(Value::as_str).map(str::to_string)); }
    // `payload` é dado da extensão, e não parte da tela
    match v {
        Value::Object(o) => o.iter().filter(|(k, _)| *k != "payload").find_map(|(_, x)| on_screen(x, action, payload)),
        Value::Array(a) => a.iter().find_map(|x| on_screen(x, action, payload)),
        _ => None,
    }
}

impl App {
    fn panel_open(&self, key: &str) -> bool { self.ext.host.is_docked(key) || self.ext.host.open_key() == Some(key) }

    pub(crate) fn remote_panels(&self) -> Value {
        self.ext.host.panels().into_iter().map(|p| json!({ "key": p.key, "title": p.title, "open": self.panel_open(&p.key) })).collect()
    }

    pub(crate) fn remote_panel(&mut self, op: &str, a: &Value) -> Result<Value, String> {
        let key = arg(a, "key")?.to_string();
        if !self.ext.host.panels().iter().any(|p| p.key == key) { return Err(tr_args("there is no panel «{key}»", &[("key", &key)])); }
        if op == "panel" {
            if a.get("open").and_then(Value::as_bool) == Some(false) {
                if self.ext.host.is_docked(&key) { self.ext_undock(&key); }
                if self.ext.host.open_key() == Some(key.as_str()) { self.ext.host.close_panel(); self.modal = None; self.ext.confirm = None; self.ext_pump(); }
                return Ok(Value::String(format!("closed: {key}")));
            }
            if self.modal.as_ref().is_some_and(|m| !matches!(m, Modal::Ext(_))) || self.ext.confirm.is_some() { return Err(tr("the user has a dialog open").into()); }
            self.ext_open(&key);
            if !self.panel_open(&key) { return Err(self.status.clone()); }
            return Ok(Value::String(format!("open: {key}")));
        }
        if !self.panel_open(&key) { return Err(tr("this panel is closed: open it first").into()); }
        let mut inputs = self.ext.inputs.get(&key).cloned().unwrap_or_default();
        if op == "panel_read" {
            let tree = self.ext.host.render(&key, &inputs).ok_or_else(|| tr("This extension has not drawn anything yet.").to_string())?;
            return Ok(json!({ "screen": *tree, "inputs": inputs }));
        }
        if self.ext.confirm.is_some() { return Err(tr("the user has a dialog open").into()); }
        if let Some(o) = a.get("inputs").and_then(Value::as_object) {
            for (k, v) in o { inputs.insert(k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string)); }
        }
        let (action, payload) = (arg(a, "action")?, a.get("payload").cloned().unwrap_or(Value::Null));
        // os campos mudam o que está ligado na tela (o botão de commit, por exemplo)
        let tree = self.ext.host.render(&key, &inputs).ok_or_else(|| tr("This extension has not drawn anything yet.").to_string())?;
        let confirm = on_screen(&tree, action, &payload).ok_or_else(|| tr("there is nothing on that panel with this action and payload: read it again").to_string())?;
        self.ext.inputs.insert(key.clone(), inputs);
        let asks = confirm.is_some();
        self.ext_dispatch(&key, vec![UiEvent { action: action.to_string(), payload, confirm }]);
        Ok(Value::String(if asks { "Ced is asking the user to confirm" } else { "done: read the panel to see the result" }.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_on_the_screen_can_be_triggered() {
        let t = json!({"t": "col", "children": [
            {"t": "item", "action": "sel", "payload": {"id": 1, "x": {"action": "secreta"}}, "actions": [{"icon": "x", "action": "del", "payload": "a", "confirm": "Certeza?"}, {"action": "off", "enabled": false}]},
            {"t": "tabs", "action": "tab", "items": [{"id": "um"}]}, {"t": "graph", "action": "node", "edgeAction": "edge", "nodes": [{"id": "n"}], "edges": [{"from": "n", "to": "m", "label": "x"}]}]});
        let at = |a: &str, p: Value| on_screen(&t, a, &p);
        assert_eq!(at("sel", json!({"id": 1, "x": {"action": "secreta"}})), Some(None));
        assert_eq!(at("del", json!("a")), Some(Some("Certeza?".into())), "a confirmação não se perde");
        assert_eq!((at("tab", json!({"tab": "um"})), at("node", json!({"id": "n"})), at("edge", json!({"from": "n", "to": "m"}))), (Some(None), Some(None), Some(None)));
        for (a, p) in [("del", json!("b")), ("off", Value::Null), ("secreta", Value::Null), ("tab", json!({"tab": "dois"})), ("nada", Value::Null)] { assert_eq!(at(a, p.clone()), None, "{a} {p}"); }
    }
}
