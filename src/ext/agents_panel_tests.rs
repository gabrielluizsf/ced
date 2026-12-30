//! A extensão Agents com agentes de mentira: abas, grafo e inspeção.

use super::*;
use crate::agents::{Agent, Event, Link, Snapshot};
use serde_json::json;

const KEY: &str = "agents/main";

fn event(seq: u64, kind: &'static str, tool: &str, text: &str, ok: Option<bool>) -> Arc<Event> {
    Arc::new(Event { seq, at: 1_798_473_467_838 + seq as i64, kind, tool: tool.into(), title: format!("título {text}"), text: text.into(), result: ok.map(|_| format!("saída de {text}")), ok, ms: ok.map(|_| 1500), ..Event::default() })
}

pub fn agent(provider: &'static str, id: &str, parent: Option<&str>, project: &str, state: &'static str) -> Agent {
    Agent { provider, id: id.into(), parent: parent.map(str::to_string), session: "s".into(), title: format!("agente {id}"), role: "geral".into(), model: "claude-opus-5-6".into(), effort: "medium".into(), state, live: state == "working",
        cwd: project.into(), project: project.into(), started: 1_798_473_400_000, updated: 1_798_473_467_838, context: 42_000, tools: 2, events: vec![], now: None }
}

pub fn sample() -> Snapshot {
    let mut a = agent("claude", "a", None, "/p/loja", "working");
    a.events = vec![event(0, "user", "", "faz a loja", None), event(1, "tool", "Bash", "cargo test", Some(false)), event(2, "tool", "Bash", "cargo build", None)];
    a.now = a.events.last().cloned();
    let mut b = agent("claude", "b", Some("a"), "/p/loja", "done");
    b.events = vec![event(0, "message", "", "crie o site", None), event(1, "report", "", "site pronto", None)];
    let links = vec![Link { from: "a".into(), to: "b".into(), owner: "b".into(), event: b.events[0].clone() }, Link { from: "b".into(), to: "a".into(), owner: "b".into(), event: b.events[1].clone() }];
    Snapshot { agents: vec![a, b, agent("claude", "c", None, "/p/jogo", "done"), agent("codex", "d", None, "/x/loja", "done"), agent("codex", "e", None, "/y/loja", "done")], links, tasks: vec![json!({"id": "site", "project": "loja", "path": "", "title": "Montar o site", "begun": 1_798_473_400_000i64, "updated": 1, "image": 0, "source": "", "steps": [
        {"name": "Desenhar", "state": "done", "note": "", "start": 1000, "end": 63000, "you": false, "expect": 60},
        {"name": "Compilar", "state": "running", "note": "na fila", "start": 1000, "end": 0, "you": false, "expect": 60},
        {"name": "Testar", "state": "todo", "note": "", "start": 0, "end": 0, "you": false, "expect": 300}]})], names: [("a", "Orion"), ("b", "Luna")].map(|(id, n)| (id.to_string(), n.to_string())).into() }
}

struct Panel(ExtHost);

impl Panel {
    fn new() -> Panel {
        let mut h = ExtHost::new();
        h.agents.set(sample());
        let b = bundled::EXTENSIONS.iter().find(|b| b.id == "agents").unwrap();
        h.add(manifest::parse(b.manifest).unwrap(), b.code, HashMap::new(), true, None, None);
        // só `dock` liga a leitura do computador; aqui os dados são os de mentira
        Panel(h)
    }
    fn tree(&mut self) -> String { let v = self.0.render(KEY, &HashMap::new()).expect("desenhou"); assert!(!v.to_string().contains("Error while"), "{v}"); v.to_string() }
    fn act(&mut self, action: &str, payload: Value) -> String {
        self.0.event(KEY, action, &payload, &HashMap::new());
        let errors: Vec<Out> = self.0.take_outs();
        assert!(errors.is_empty(), "{errors:?}");
        self.tree()
    }
}

fn node<'a>(v: &'a Value, kind: &str) -> Option<&'a Value> {
    if v.get("t").and_then(Value::as_str) == Some(kind) { return Some(v); }
    match v { Value::Object(o) => o.values().find_map(|x| node(x, kind)), Value::Array(a) => a.iter().find_map(|x| node(x, kind)), _ => None }
}

#[test]
fn one_tab_per_provider_and_per_project() {
    let mut p = Panel::new();
    let t = p.tree();
    for want in ["Claude  • 1", "\"Codex\"", "\"OpenCode\"", "loja  • 1", "\"jogo\"", "$ cargo build", "✉ 2"] { assert!(t.contains(want), "{want} em {t}"); }
    let v: Value = serde_json::from_str(&t).unwrap();
    let g = node(&v, "graph").unwrap();
    assert_eq!((g["nodes"].as_array().unwrap().len(), g["edges"].as_array().unwrap().len()), (2, 1), "só o projeto escolhido");
    assert!(p.act("project", json!({"tab": "/p/jogo"})).contains("agente c"));
    let codex = p.act("provider", json!({"tab": "codex"}));
    assert!(codex.contains("x/loja") && codex.contains("y/loja"), "pastas de mesmo nome se distinguem");
    assert!(p.act("provider", json!({"tab": "opencode"})).contains("No agents here. Open OpenCode"));
    assert!(p.act("provider", json!({"tab": "claude"})).contains("agente c"), "lembra o projeto de cada provedor");
}

#[test]
fn inspects_an_agent_its_commands_and_the_messages() {
    let mut p = Panel::new();
    let t = p.act("select", json!({"id": "a"}));
    for want in ["RUNNING NOW · Bash", "42k tokens in context", "opus-5-6", "Commands 2", "Messages 2", "failed"] { assert!(t.contains(want), "{want} em {t}"); }
    assert!(!t.contains("saída de cargo test"));
    let open = p.act("open", json!({"key": "a:1"}));
    assert!(open.contains("saída de cargo test") && open.contains("OUTPUT"));
    assert!(p.act("tab", json!({"tab": "messages"})).contains("Luna  »  Orion"));
    let talk = p.act("link", json!({"from": "a", "to": "b"}));
    assert!(talk.contains("Conversation") && talk.contains("crie o site"));
    assert!(p.act("clear", json!({})).contains("Overview"));
}

#[test]
fn shows_the_steps_of_the_project_tasks() {
    let mut p = Panel::new();
    let t = p.tree();
    for want in ["Montar o site", "1/3", "1m 2s", "late (expected ~1m 0s)", "na fila", "~5m 0s"] { assert!(t.contains(want), "{want} em {t}"); }
    assert!(!p.act("task", json!({"id": "site", "open": false})).contains("na fila"));
    let rejected = p.act("shelf", json!({"tab": "rejected"}));
    assert!(rejected.contains("Nothing here.") && !rejected.contains("Montar o site"));
    let mut s = sample();
    s.tasks[0]["rejected"] = true.into();
    p.0.agents.set(s);
    let rejected = p.act("shelf", json!({"tab": "rejected"}));
    assert!(rejected.contains("Rejected 1") && rejected.contains("Take out of Rejected") && rejected.contains("Montar o site"));
    assert!(!p.act("project", json!({"tab": "/p/jogo"})).contains("Montar o site"), "só as do projeto");
}

#[test]
fn the_machine_stays_in_the_status_bar_and_in_the_tab() {
    let mut p = Panel::new();
    assert_eq!(p.0.status_items(), [("agents".to_string(), json!({"t": "machine"}))]);
    assert!(p.tree().contains(r#"{"t":"machine"}"#));
    let mut h = ExtHost::new();
    let m = manifest::parse(r#"{"id":"x","name":"X","permissions":{"ui":["panel"]},"modifies":["a"]}"#).unwrap();
    h.add(m, "ced.ui.setStatusItem(ced.machine());", HashMap::new(), true, None, None);
    assert!(h.status_items().is_empty(), "sem a permissão não entra na barra");
}

#[test]
fn an_extension_without_the_permission_reads_nothing() {
    let mut h = ExtHost::new();
    h.agents.set(sample());
    let m = manifest::parse(r#"{"id":"x","name":"X","permissions":{"ui":["panel"]},"modifies":["a"]}"#).unwrap();
    h.add(m, "ced.ui.registerPanel({ id: 'p', title: 'P', render() { return ced.text(JSON.stringify(ced.agents.list('claude', '/p/loja'))); } });", HashMap::new(), true, None, None);
    let t = h.render("x/p", &HashMap::new()).unwrap().to_string();
    assert!(t.contains("permission denied") && !t.contains("agente"), "{t}");
}

#[test]
fn a_docked_panel_stays_open_next_to_a_popup() {
    let mut h = ExtHost::new();
    let m = |id: &str| manifest::parse(&format!(r#"{{"id":"{id}","name":"X","permissions":{{"ui":["panel"]}},"modifies":["a"]}}"#)).unwrap();
    let code = |place: &str| format!("let n = 0; ced.ui.registerPanel({{ id: 'p', title: 'P', place: '{place}', render() {{ return ced.text('fechou ' + n); }}, onClose() {{ n++; }} }});");
    h.add(m("x"), &code("tab"), HashMap::new(), true, None, None);
    h.add(m("y"), &code("popup"), HashMap::new(), true, None, None);
    assert_eq!(h.panels().iter().map(|p| p.tab).collect::<Vec<_>>(), [true, false]);
    h.dock("x/p");
    h.open_panel("y/p");
    h.close_panel();
    assert!(h.is_docked("x/p") && h.render("x/p", &HashMap::new()).unwrap().to_string().contains("fechou 0"));
    h.undock("x/p");
    assert!(!h.is_docked("x/p") && h.render("x/p", &HashMap::new()).unwrap().to_string().contains("fechou 1"));
}

#[test]
fn clicking_a_card_selects_it_and_strange_graphs_do_not_break() {
    use eframe::egui::{self, Event as E, Modifiers, PointerButton, Pos2, Rect};
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut out = Vec::new();
    let mut draw = |tree: &Value, events: Vec<E>| {
        out.clear();
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), ..Default::default() };
        let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| render::render(ui, tree, &mut HashMap::new(), crate::theme::theme_at(0), &mut out)); });
        out.clone()
    };
    for bad in [json!({"t": "graph"}), json!({"t": "graph", "nodes": [{}, {"id": "a", "parent": "a"}, 7], "edges": [{}, {"from": "a", "to": "a", "pulse": true, "dashed": true}]}), json!({"t": "split"}), json!({"t": "split", "children": [{}, {}]})] { draw(&bad, vec![]); }
    let one = json!({"t": "graph", "id": "g", "action": "select", "nodes": [{"id": "a", "title": "A", "pulse": true}]});
    draw(&one, vec![]);
    let p = Pos2::new(400.0, 250.0);
    let press = |pressed| E::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    draw(&one, vec![E::PointerMoved(p)]);
    draw(&one, vec![press(true)]);
    assert_eq!(draw(&one, vec![press(false)]), [render::UiEvent { action: "select".into(), payload: json!({"id": "a"}), confirm: None }]);
}

#[test]
fn closed_work_can_be_continued_from_the_card_and_from_the_task() {
    let mut p = Panel::new();
    let mut s = sample();
    for a in &mut s.agents { a.session = if a.id == "b" { "a".into() } else { a.id.clone() }; }
    s.tasks[0]["session"] = "a".into();
    p.0.agents.set(s.clone());
    assert!(!p.act("select", json!({"id": "a"})).contains("Continue"), "a conversa já está aberta");
    for a in &mut s.agents { a.live = false; a.state = "done"; a.now = None; }
    p.0.agents.set(s.clone());
    p.0.dirty = true;
    assert!(p.act("select", json!({"id": "a"})).contains("\"resume\""), "no cartão");
    assert!(p.act("select", json!({"id": "b"})).contains("\"id\":\"a\""), "um subagente continua pela conversa dele");
    p.act("clear", Value::Null);
    assert!(p.act("task", json!({"id": "site", "open": true})).contains("\"resume\""), "na tarefa");
    p.0.event(KEY, "resume", &json!({"id": "a"}), &HashMap::new());
    assert_eq!(p.0.take_outs(), [Out::Resume { provider: "claude".into(), id: "a".into(), dir: "/p/loja".into() }]);
    assert!(p.tree().contains("Opening in the terminal") && !p.tree().contains("\"resume\""), "não abre duas vezes");
    for x in s.tasks[0]["steps"].as_array_mut().unwrap() { x["state"] = "done".into(); }
    p.0.agents.set(s);
    p.0.dirty = true;
    assert!(!p.act("shelf", json!({"tab": "done"})).contains("\"resume\""), "tarefa terminada não continua");
}

#[test]
fn reading_the_agents_does_not_allow_continuing_them() {
    let mut h = ExtHost::new();
    h.agents.set(sample());
    let m = manifest::parse(r#"{"id":"x","name":"x","permissions":{"ui":["panel"],"agents":"read"},"modifies":["a"]}"#).unwrap();
    h.add(m, "ced.ui.registerPanel({ id: 'p', title: 'P', render: () => ced.text('a'), actions: { go: () => ced.agents.resume('c'), name: () => ced.agents.rename('c', 'x') } });", HashMap::new(), true, None, None);
    for action in ["go", "name"] {
        h.event("x/p", action, &Value::Null, &HashMap::new());
        let outs = h.take_outs();
        assert!(matches!(&outs[..], [Out::Error(_, e)] if e.contains("manage")), "{outs:?}");
    }
}

#[test]
fn a_robot_can_be_renamed_and_the_name_shows_everywhere() {
    let mut p = Panel::new();
    p.act("select", json!({"id": "a"}));
    p.0.event(KEY, "rename", &json!({"id": "a"}), &HashMap::new());
    assert!(p.0.take_outs().iter().any(|o| matches!(o, Out::SetInput { id, value, .. } if id == "robot" && value == "Orion")), "o campo começa com o nome atual");
    assert!(p.tree().contains("\"saveName\""));
    let t = p.act("cancelName", Value::Null);
    assert!(!t.contains("\"saveName\""));
    assert!(t.contains("Orion · agente a") && t.contains("Luna · agente b"), "no cartão, o nome e o título: {t}");
    assert!(t.contains("Created by Orion · geral"), "no cartão de quem ele criou: {t}");
}

/// Nome de cada agente do grafo, na ordem.
fn graph_names(p: &mut Panel) -> Vec<String> {
    let v: Value = serde_json::from_str(&p.tree()).unwrap();
    node(&v, "graph").unwrap()["nodes"].as_array().unwrap().iter().map(|n| n["title"].as_str().unwrap().split(" · ").next().unwrap().to_string()).collect()
}

#[test]
fn every_robot_gets_its_own_name_that_does_not_change() {
    let mut p = Panel::new();
    let many = |n: usize| Snapshot { agents: (0..n).map(|i| { let mut a = agent("claude", &format!("r{i}"), None, "/p", "done"); a.started += i as i64; a }).collect(), ..Snapshot::default() };
    p.0.agents.set(many(20));
    let first = graph_names(&mut p);
    p.0.agents.set(many(70));
    p.0.dirty = true;
    let all = graph_names(&mut p);
    assert_eq!(all[..20], first[..], "quem chega depois não muda o nome dos outros");
    assert!(all.iter().all(|n| !n.is_empty() && !n.starts_with("agente")));
    assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 70, "sem repetir: {all:?}");
}
