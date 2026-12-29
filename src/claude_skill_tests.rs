use crate::claude_skill::{install_in, uninstall_in};
use crate::ext::check::check;
use std::path::{Path, PathBuf};

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-skill-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("skills/outra")).unwrap();
    d
}

#[test]
fn installs_updates_and_leaves_with_the_editor() {
    let d = tmp("ok");
    let s = d.join("skills/ced-extension-creator");
    assert!(install_in(&d).unwrap().contains("ask for a Ced extension"));
    assert!(s.join("ced.d.ts").is_file() && s.join("examples/panel/index.ts").is_file());
    install_in(&d).unwrap();
    std::fs::write(s.join("minhas-notas.md"), "x").unwrap();
    assert!(uninstall_in(&d).unwrap().contains("removed"));
    assert!(!s.join("SKILL.md").exists() && s.join("minhas-notas.md").is_file(), "o que não é do Ced fica");
    assert!(d.join("skills/outra").is_dir());
}

#[test]
fn what_the_user_wrote_is_never_replaced() {
    let d = tmp("edited");
    let s = d.join("skills/ced-extension-creator");
    install_in(&d).unwrap();
    std::fs::write(s.join("SKILL.md"), "minha versão").unwrap();
    assert!(install_in(&d).unwrap().contains("changed by you") && uninstall_in(&d).unwrap().contains("kept"));
    assert_eq!(std::fs::read_to_string(s.join("SKILL.md")).unwrap(), "minha versão");
    let d = tmp("own");
    std::fs::create_dir_all(d.join("skills/ced-extension-creator")).unwrap();
    assert!(install_in(&d).unwrap().contains("changed by you"), "uma skill com o mesmo nome, de outra origem");
}

#[test]
#[cfg(unix)]
fn a_linked_skill_is_left_alone() {
    let d = tmp("link");
    let real = d.join("real");
    std::fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, d.join("skills/ced-extension-creator")).unwrap();
    assert!(install_in(&d).unwrap().contains("changed by you") && std::fs::read_dir(&real).unwrap().next().is_none());
}

/// O que a skill ensina tem que funcionar.
#[test]
fn the_examples_pass_the_check() {
    let ex = Path::new(env!("CARGO_MANIFEST_DIR")).join("skills/ced-extension-creator/examples");
    let r = check(&ex.join("panel")).unwrap();
    assert!(r.contains("panel:  TODOs (tab)") && r.contains("Run «git»"), "{r}");
    assert!(check(&ex.join("theme")).unwrap().contains("theme:  Sunset"));
}

#[test]
fn the_check_says_what_is_wrong() {
    let d = tmp("bad");
    let put = |code: &str| { std::fs::write(d.join("extension.json"), r#"{"id":"x","name":"X","permissions":{"ui":["panel"]},"modifies":["a"]}"#).unwrap(); std::fs::write(d.join("index.ts"), code).unwrap(); check(&d).unwrap_err() };
    let panel = |body: &str| format!("ced.ui.registerPanel({{ id: 'p', title: 'P', render: () => {body} }});");
    assert!(put(&panel("ced.col([ced.ibtn('rocket', 'a')])")).contains("unknown icon «rocket»"));
    assert!(put(&panel("{ throw new Error('quebrou'); }")).contains("quebrou"));
    assert!(put(&panel("null as any")).contains("must return a component"));
    assert!(put("ced.status('oi')").contains("ui:\"status\""), "usou o que não pediu");
    assert!(put("const = 1").len() > 5);
    std::fs::remove_file(d.join("index.ts")).unwrap();
    assert!(check(&d).unwrap_err().contains("main file"));
}
