//! Tira do painel o que já acabou: conversas fechadas em que não há o que continuar e subagentes dispensados.
use super::Snapshot;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Acabou se todas as tarefas da conversa terminaram (ou foram reprovadas), ou se o usuário disse que sim e
/// ela não andou depois disso. Uma conversa aberta agora sempre aparece.
/// Um subagente só sai se o usuário disse, com os que ele criou, e nunca enquanto um deles trabalha.
pub fn hide(s: &mut Snapshot, marked: &HashMap<String, i64>) {
    let mut open: HashMap<&str, bool> = HashMap::new();
    for t in &s.tasks {
        let Some(id) = t.get("session").and_then(Value::as_str).filter(|x| !x.is_empty()) else { continue };
        let done = t["steps"].as_array().is_some_and(|v| v.iter().all(|x| x["state"] == "done"));
        *open.entry(id).or_default() |= !done && t["rejected"] != true;
    }
    let over: HashSet<String> = s.agents.iter().filter(|a| a.parent.is_none() && !a.live)
        .filter(|a| marked.get(&a.id).is_some_and(|at| *at >= a.updated) || open.get(a.id.as_str()) == Some(&false)).map(|a| a.id.clone()).collect();
    let subs: HashSet<String> = s.agents.iter().filter(|a| a.parent.is_some() && marked.get(&a.id).is_some_and(|at| *at >= a.updated))
        .map(|a| family(s, &a.id)).filter(|f| !s.agents.iter().any(|a| f.contains(&a.id) && a.state == "working")).flatten().collect();
    if over.is_empty() && subs.is_empty() { return; }
    s.agents.retain(|a| !over.contains(&a.session) && !over.contains(&a.id) && !subs.contains(&a.id));
    let left: HashSet<&str> = s.agents.iter().map(|a| a.id.as_str()).collect();
    s.links.retain(|l| left.contains(l.from.as_str()) && left.contains(l.to.as_str()));
}

/// O agente e todos os que vieram dele.
fn family(s: &Snapshot, id: &str) -> HashSet<String> {
    let mut all = HashSet::from([id.to_string()]);
    loop {
        let more: Vec<String> = s.agents.iter().filter(|a| !all.contains(&a.id) && a.parent.as_ref().is_some_and(|p| all.contains(p))).map(|a| a.id.clone()).collect();
        if more.is_empty() { return all; }
        all.extend(more);
    }
}
