//! Dar por acabado o trabalho de um agente, pelo nome do cartão ou pelo identificador: ele sai do painel.
//! O registro do agente não é apagado, e ele volta sozinho se trabalhar de novo.
use super::store::Store;
use crate::agents::Agent;
use crate::agents::{clean, files::valid_id};
use crate::i18n::tr_args;
use serde_json::Value;

/// Os cartões do painel aberto: só ele sabe os nomes automáticos. `null` se não há painel.
pub type Panel<'a> = &'a dyn Fn() -> Value;

/// Quem é `who`: um identificador, um nome dado pelo usuário ou o nome de um cartão.
fn find(store: &Store, agents: &[Agent], panel: Panel, who: &str) -> Result<String, String> {
    if agents.iter().any(|a| a.id == who) { return Ok(who.into()); }
    let mut ids: Vec<String> = store.agent_names().into_iter().filter(|(id, n)| n == who && agents.iter().any(|a| a.id == *id)).map(|x| x.0).collect();
    if ids.is_empty() { cards(&panel(), who, &mut ids); }
    ids.sort();
    ids.dedup();
    let shown = clean::one_line(who, 60);
    match ids.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(tr_args("there is no agent «{name}» in the Agents panel", &[("name", &shown)])),
        _ => Err(tr_args("more than one agent is called «{name}»: use the id ({ids})", &[("name", &shown), ("ids", &ids.join(", "))])),
    }
}

/// O título de um cartão é "nome · o que faz".
fn cards(v: &Value, who: &str, out: &mut Vec<String>) {
    match v {
        Value::Array(l) => l.iter().for_each(|x| cards(x, who, out)),
        Value::Object(o) => {
            if v["t"] == "graph" {
                let of = |n: &Value| n["title"].as_str().and_then(|t| t.split(" · ").next()) == Some(who);
                out.extend(v["nodes"].as_array().into_iter().flatten().filter(|n| of(n)).filter_map(|n| n["id"].as_str()).map(str::to_string));
            }
            o.values().for_each(|x| cards(x, who, out));
        }
        _ => {}
    }
}

/// Tira do painel e devolve o identificador, que serve para trazer de volta.
pub fn finish(store: &Store, agents: &[Agent], panel: Panel, who: &str) -> Result<String, String> {
    let id = find(store, agents, panel, who)?;
    let Some(a) = agents.iter().find(|a| a.id == id) else { return Err(tr_args("there is no agent «{name}» in the Agents panel", &[("name", &id)])) };
    if a.state == "working" || (a.parent.is_none() && a.live) { return Err(tr_args("«{name}» is still open: only finished work leaves the panel", &[("name", &clean::one_line(who, 60))])); }
    store.finish_session(&id).map(|_| id)
}

/// Traz de volta. Fora do painel o nome automático já não existe: vale o identificador ou o nome dado pelo usuário.
pub fn bring_back(store: &Store, who: &str) -> Result<String, String> {
    let marked = store.finished_sessions();
    let id = if marked.contains_key(who) { Some(who.to_string()) } else { store.agent_names().into_iter().find(|(id, n)| n == who && marked.contains_key(id)).map(|x| x.0) };
    let id = id.filter(|i| valid_id(i)).ok_or_else(|| tr_args("«{name}» was not taken out of the panel", &[("name", &clean::one_line(who, 60))]))?;
    store.unfinish_session(&id).map(|_| id)
}

#[cfg(test)]
#[path = "finish_tests.rs"]
mod tests;
