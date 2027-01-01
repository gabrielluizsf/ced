use super::*;
use crate::ext::agents_panel_tests::agent;
use serde_json::json;

fn store(name: &str) -> Store {
    let d = std::env::temp_dir().join(format!("ced-finish-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    Store::new(d)
}
fn crew() -> Vec<Agent> {
    let mut main = agent("claude", "main-1", None, "/p", "working");
    main.live = true;
    vec![main, agent("claude", "sub-1", Some("main-1"), "/p", "done"), agent("claude", "sub-2", Some("main-1"), "/p", "working")]
}
fn panel() -> Value {
    json!({ "screen": { "children": [{ "t": "graph", "nodes": [{ "id": "main-1", "title": "Atlas · Loja" }, { "id": "sub-1", "title": "Maia · Testar · tudo" }, { "id": "sub-2", "title": "Luna · Ler" }] }] } })
}

#[test]
fn a_finished_agent_leaves_by_name_or_id_and_can_come_back() {
    let s = store("names");
    assert_eq!(finish(&s, &crew(), &panel, "Maia").unwrap(), "sub-1");
    assert!(s.finished_sessions().contains_key("sub-1"));
    assert_eq!(bring_back(&s, "sub-1").unwrap(), "sub-1");
    assert!(s.finished_sessions().is_empty());
    assert_eq!(finish(&s, &crew(), &|| panic!("o identificador não precisa do painel"), "sub-1").unwrap(), "sub-1");
    s.name_agent("sub-1", "Zé").unwrap();
    assert_eq!(bring_back(&s, "Zé").unwrap(), "sub-1");
    assert_eq!(finish(&s, &crew(), &|| Value::Null, "Zé").unwrap(), "sub-1");
}

#[test]
fn who_is_working_or_unknown_stays() {
    let s = store("stay");
    for who in ["Atlas", "main-1", "Luna", "sub-2", "Testar", "Ninguém", "", "../x"] { assert!(finish(&s, &crew(), &panel, who).is_err(), "{who:?}"); }
    for who in ["Maia", "sub-1", "../x", ""] { assert!(bring_back(&s, who).is_err(), "{who:?}"); }
    let twins = || json!({ "t": "graph", "nodes": [{ "id": "sub-1", "title": "Maia · a" }, { "id": "sub-2", "title": "Maia · b" }] });
    assert!(finish(&s, &crew(), &twins, "Maia").unwrap_err().contains("sub-1, sub-2"));
    assert!(s.finished_sessions().is_empty());
}
