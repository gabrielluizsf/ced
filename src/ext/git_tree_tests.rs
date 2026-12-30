//! Extensão Git: árvore de pastas nas alterações e árvore de ramos no histórico, com repositórios de verdade.

use super::host_tests::{git, repo, Driver};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Todos os `item` da tela, de cima para baixo.
fn items(v: &Value) -> Vec<Value> {
    let mut out = vec![];
    if v["t"] == "item" { out.push(v.clone()); }
    if let Some(c) = v["children"].as_array() { for k in c { out.extend(items(k)); } }
    out
}

fn write(d: &Path, rel: &str, text: &str) {
    let p = d.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn rows(g: &mut Driver) -> Vec<String> {
    items(&g.tree()).iter().map(|i| format!("{}{}", "  ".repeat(i["depth"].as_u64().unwrap_or(0) as usize), i["title"].as_str().unwrap())).collect()
}

fn find(g: &mut Driver, title: &str) -> Value {
    items(&g.tree()).into_iter().find(|i| i["title"] == title).unwrap_or_else(|| panic!("sem «{title}»"))
}

/// Repositório com arquivos já guardados em pastas, todos alterados depois.
fn changed(n: &str) -> (PathBuf, Driver) {
    let d = repo(n);
    let files = ["src/ext/deep/z.rs", "src/app.rs", "docs/guia/um.md", "docs/guia/dois.md"];
    for f in files { write(&d, f, "1\n"); }
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "pastas"]);
    for f in files { write(&d, f, "2\n"); }
    write(&d, "a.txt", "2\n");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    (d, g)
}

#[test]
fn changes_are_a_tree_of_folders_that_open_and_close() {
    let (d, mut g) = changed("tree-folders");
    let all = ["docs/guia", "  dois.md", "  um.md", "src", "  ext/deep", "    z.rs", "  app.rs", "a.txt"];
    assert_eq!(rows(&mut g), all);
    let src = find(&mut g, "src");
    assert_eq!((src["fold"].as_str(), src["detail"].as_str()), (Some("open"), Some("2")));

    g.act("fold", src["payload"].clone());
    assert_eq!(rows(&mut g), ["docs/guia", "  dois.md", "  um.md", "src", "a.txt"]);
    assert_eq!(find(&mut g, "src")["fold"], "closed");
    g.tick();
    assert_eq!(find(&mut g, "src")["fold"], "closed", "a atualização automática não reabre a pasta");
    g.act("fold", src["payload"].clone());
    assert_eq!(rows(&mut g), all);

    g.act("layout", Value::Null);
    let list = rows(&mut g);
    assert!(list.len() == 5 && list.iter().all(|r| !r.starts_with(' ')), "{list:?}");
    assert_eq!(find(&mut g, "z.rs")["detail"], "src/ext/deep");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_whole_folder_can_be_staged_and_unstaged() {
    let (d, mut g) = changed("tree-stage");
    let add = find(&mut g, "src")["actions"][0].clone();
    g.act(add["action"].as_str().unwrap(), add["payload"].clone());
    assert_eq!(git(&d, &["diff", "--cached", "--name-only"]), "src/app.rs\nsrc/ext/deep/z.rs");
    g.act("unstage", json!("src/ext/deep"));
    assert_eq!(git(&d, &["diff", "--cached", "--name-only"]), "src/app.rs");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn folder_with_a_conflict_inside_has_no_folder_actions() {
    let d = repo("tree-conflict");
    for f in ["src/x.txt", "src/y.txt"] { write(&d, f, "0\n"); }
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "base"]);
    git(&d, &["switch", "-qc", "feat"]);
    write(&d, "src/x.txt", "feat\n");
    git(&d, &["commit", "-qam", "feat"]);
    git(&d, &["switch", "-q", "main"]);
    write(&d, "src/x.txt", "main\n");
    git(&d, &["commit", "-qam", "main"]);
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    g.act("merge", json!("feat"));
    write(&d, "src/y.txt", "mudou\n");
    g.tick();
    let folders: Vec<Value> = items(&g.tree()).into_iter().filter(|i| i["title"] == "src").collect();
    assert_eq!(folders.len(), 2, "uma em Conflitos e outra em Alterações");
    assert!(folders.iter().all(|f| f["actions"].as_array().unwrap().is_empty()));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn names_with_accents_renames_and_new_folders_stay_whole() {
    let d = repo("tree-names");
    git(&d, &["mv", "a.txt", "b.txt"]);
    write(&d, "nova/um.txt", "1\n");
    write(&d, "ação é.txt", "1\n");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    assert_eq!(rows(&mut g), ["b.txt", "ação é.txt", "nova/"]);
    g.act("stage", json!("ação é.txt"));
    assert!(git(&d, &["-c", "core.quotePath=false", "diff", "--cached", "--name-only"]).contains("ação é.txt"));
    std::fs::remove_dir_all(d).unwrap();
}

/// Um arquivo chamado «*» não pode levar os outros junto ao ser descartado.
#[cfg(unix)]
#[test]
fn a_star_in_a_file_name_is_not_a_pattern() {
    let d = repo("tree-star");
    write(&d, "*", "1\n");
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "estrela"]);
    write(&d, "*", "2\n");
    write(&d, "a.txt", "não perder\n");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    g.act("discard", json!({"path": "*", "untracked": false}));
    assert_eq!(std::fs::read_to_string(d.join("*")).unwrap(), "1\n");
    assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "não perder\n");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn history_draws_branches_side_by_side_and_joins_them_at_the_merge() {
    let d = repo("tree-graph");
    // datas fixas: a ordem do histórico não pode depender da pressa do teste
    let commit = |msg: &str, day: u32| {
        let date = format!("2020-01-{day:02}T00:00:00Z");
        let o = std::process::Command::new("git").args(["commit", "-q", "--allow-empty", "-m", msg]).env("GIT_COMMITTER_DATE", &date).env("GIT_AUTHOR_DATE", &date).current_dir(&d).output().unwrap();
        assert!(o.status.success());
    };
    git(&d, &["switch", "-q", "--orphan", "base"]);
    git(&d, &["branch", "-D", "main"]);
    commit("raiz", 1);
    git(&d, &["switch", "-qc", "feat"]);
    commit("na feat", 2);
    git(&d, &["switch", "-q", "base"]);
    commit("na base", 3);
    git(&d, &["merge", "-q", "--no-ff", "--no-commit", "-s", "ours", "feat"]);
    commit("junta", 4);
    git(&d, &["switch", "-q", "feat"]);
    commit("depois", 5);
    git(&d, &["switch", "-q", "base"]);

    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    g.act("tab", json!({"tab": "history"}));
    assert_eq!(rows(&mut g), ["depois", "junta", "na base", "na feat", "raiz"]);
    let lead = |g: &mut Driver, t: &str| find(g, t)["lead"].clone();
    let col = |g: &mut Driver, t: &str| lead(g, t)["lane"].as_u64().unwrap();
    assert_eq!(["depois", "junta", "na base", "na feat", "raiz"].map(|t| col(&mut g, t)), [0, 1, 1, 0, 1]);
    let junta = lead(&mut g, "junta");
    assert_eq!((&junta["hollow"], &junta["ring"], &junta["lanes"]), (&json!(true), &json!(true), &json!(2)));
    let parts = |v: &Value, p: &str| v["lines"].as_array().unwrap().iter().filter(|l| l["part"] == p).count();
    assert_eq!((parts(&junta, "in"), parts(&junta, "out")), (0, 2), "sai uma linha para cada pai");
    let raiz = lead(&mut g, "raiz");
    assert_eq!(parts(&raiz, "out"), 0);
    assert!(parts(&raiz, "in") >= 1);

    // de outro ramo: apagado, e sem oferecer desfazer nem voltar
    let other = find(&mut g, "depois");
    assert!(other["dim"] == true && other["actions"].as_array().unwrap().is_empty());
    let acts = |g: &mut Driver, t: &str| find(g, t)["actions"].as_array().unwrap().iter().map(|a| a["action"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(acts(&mut g, "junta"), ["undoCommit", "revert"]);
    assert_eq!(acts(&mut g, "na feat"), ["revert", "resetHard"]);

    g.act("scope", Value::Null);
    assert_eq!(rows(&mut g), ["junta", "na base", "na feat", "raiz"]);
    std::fs::remove_dir_all(d).unwrap();
}

/// Relógio errado: o pai tem data depois do filho. Nenhuma linha pode ficar esperando para sempre.
#[test]
fn history_with_a_wrong_clock_still_closes_every_lane() {
    let d = repo("tree-clock");
    for (msg, year) in [("dois", 2035), ("três", 2001), ("quatro", 2030)] {
        let date = format!("{year}-01-01T00:00:00Z");
        let o = std::process::Command::new("git").args(["commit", "-q", "--allow-empty", "-m", msg]).env("GIT_COMMITTER_DATE", &date).current_dir(&d).output().unwrap();
        assert!(o.status.success());
    }
    git(&d, &["branch", "velho", "HEAD~2"]);
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    g.act("tab", json!({"tab": "history"}));
    let last = items(&g.tree()).pop().unwrap();
    assert!(last["lead"]["lines"].as_array().unwrap().iter().all(|l| l["part"] == "in"), "{last}");
    std::fs::remove_dir_all(d).unwrap();
}
