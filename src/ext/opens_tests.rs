//! `"opens"`: qual painel fica com o arquivo e o que chega ao `onFile`.

use super::*;

fn add(h: &mut ExtHost, id: &str, opens: &str, bundled: bool, blocked: Option<String>) {
    let m = manifest::parse(&format!(r#"{{"id":"{id}","name":"X","opens":{opens},"permissions":{{"ui":["panel"]}},"modifies":["a"]}}"#)).unwrap();
    let code = "let got = ''; ced.ui.registerPanel({ id: 'p', title: 'P', place: 'tab', onFile(path) { got = path; }, render() { return ced.text('got ' + got); } });";
    h.add(m, code, HashMap::new(), bundled, None, blocked.map(super::State::Blocked));
}

#[test]
fn only_an_active_installed_extension_takes_its_files() {
    let mut h = ExtHost::new();
    add(&mut h, "a", r#"["zzz"]"#, true, None);
    add(&mut h, "b", r#"["yyy"]"#, false, Some("blocked".into()));
    assert_eq!((h.opener("/p/a.zzz"), h.opener("/p/a.yyy")), (None, None), "embutida ou bloqueada não toma arquivo");
    add(&mut h, "c", r#"["db","png","rs"]"#, false, None);
    assert_eq!(h.opener("/p/Loja.DB").as_deref(), Some("c/p"));
    for no in ["/p/a.png", "/p/a.rs", "/p/db", "/p/.db", "/p/a.txt"] { assert_eq!(h.opener(no), None, "{no}"); }
}

#[test]
fn the_panel_receives_the_full_path() {
    let mut h = ExtHost::new();
    add(&mut h, "c", r#"["db"]"#, false, None);
    let path = "/p/it's \"odd\"\n\\.db";
    h.dock("c/p");
    h.open_file("c/p", path);
    assert_eq!(h.render("c/p", &HashMap::new()).unwrap()["text"], format!("got {path}"));
}
