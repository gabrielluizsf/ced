use super::finished::hide;
use super::*;
use crate::ext::agents_panel_tests::agent;
use crate::tasks::{owner, store::Store};
use std::collections::HashMap;

fn world(tasks: Vec<Value>) -> Snapshot {
    let mut sub = agent("claude", "sub", Some("a"), "/p", "done");
    sub.session = "a".into();
    let own = |id: &str, state| { let mut a = agent("claude", id, None, "/p", state); a.session = id.into(); a };
    Snapshot { agents: vec![own("a", "done"), sub, own("b", "done"), own("c", "working")], links: vec![], tasks, ..Snapshot::default() }
}
fn task(session: &str, states: &[&str], rejected: bool) -> Value { json!({ "session": session, "rejected": rejected, "steps": states.iter().map(|s| json!({ "state": s })).collect::<Vec<_>>() }) }
fn left(mut s: Snapshot, marks: &[(&str, i64)]) -> Vec<String> { hide(&mut s, &marks.iter().map(|m| (m.0.to_string(), m.1)).collect::<HashMap<_, _>>()); s.agents.into_iter().map(|a| a.id).collect() }

#[test]
fn finished_work_leaves_the_history() {
    assert_eq!(left(world(vec![]), &[]), ["a", "sub", "b", "c"], "sem tarefa não se sabe: fica");
    assert_eq!(left(world(vec![task("a", &["done", "done"], false)]), &[]), ["b", "c"], "sai com os subagentes");
    assert_eq!(left(world(vec![task("a", &["done"], false), task("a", &["done", "running"], false)]), &[]), ["a", "sub", "b", "c"], "ainda tem uma pela metade");
    assert_eq!(left(world(vec![task("b", &["running"], true)]), &[]), ["a", "sub", "c"], "reprovada não se continua");
    assert_eq!(left(world(vec![task("c", &["done"], false), task("", &["done"], false)]), &[]), ["a", "sub", "b", "c"], "aberta agora sempre aparece");
}

#[test]
fn the_user_can_say_it_is_over_until_it_moves_again() {
    let at = world(vec![]).agents[0].updated;
    assert_eq!(left(world(vec![]), &[("a", at + 1)]), ["b", "c"]);
    assert_eq!(left(world(vec![]), &[("a", at - 1)]).len(), 4, "voltou a trabalhar depois da marca");
    let d = std::env::temp_dir().join(format!("ced-finish-{}", std::process::id()));
    let s = Store::new(d.clone());
    assert!(s.finish_session("../x").is_err());
    s.finish_session("a").unwrap();
    assert!(s.finished_sessions()["a"] > at);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_task_remembers_its_conversation() {
    let d = std::env::temp_dir().join(format!("ced-owner-{}", std::process::id()));
    std::fs::create_dir_all(d.join("sessions")).unwrap();
    std::fs::write(d.join("sessions/7.json"), r#"{"sessionId":"abc-1"}"#).unwrap();
    std::fs::write(d.join("sessions/8.json"), r#"{"sessionId":"../x"}"#).unwrap();
    assert_eq!((owner::recorded(&d, 7).as_deref(), owner::recorded(&d, 8), owner::recorded(&d, 9)), (Some("abc-1"), None, None));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_subagent_leaves_when_the_user_says_so_even_with_the_conversation_open() {
    let crew = |state| {
        let mut s = world(vec![]);
        s.agents[0].live = true;
        let mut grand = agent("claude", "grand", Some("sub"), "/p", state);
        grand.session = "a".into();
        s.agents.push(grand);
        s
    };
    let at = world(vec![]).agents[1].updated;
    assert_eq!(left(crew("done"), &[("sub", at)]), ["a", "b", "c"], "sai com os que criou");
    assert_eq!(left(crew("done"), &[("sub", at - 1)]).len(), 5, "trabalhou depois da marca: volta");
    assert_eq!(left(crew("working"), &[("sub", at)]).len(), 5, "um dos seus ainda trabalha");
}
