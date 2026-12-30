//! `ced --extension check PASTA`: confere uma extensão sem instalar nem abrir janela, para quem a escreve
//! (pessoa ou agente) ver o erro na hora. Nenhum programa é executado: `ced.exec` fica sem resposta.
use super::install::package_from_dir;
use super::{icons, ExtHost, Out, State};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// O que a extensão pede e mostra, ou a lista de problemas.
pub fn check(dir: &Path) -> Result<String, String> {
    let pkg = package_from_dir(dir)?;
    let m = pkg.manifest.clone();
    if super::bundled::EXTENSIONS.iter().any(|b| b.id == m.id) { return Err(format!("the id «{}» belongs to a built-in extension; choose another", m.id)); }
    let file = |n: &str| pkg.files.iter().find(|f| f.0 == n).map(|f| f.1.clone());
    let mut problems = Vec::new();
    if let Some(i) = &m.icon { if file(i).is_none() { problems.push(format!("the icon «{i}» is not in the folder")); } }
    let code = file(&m.main).unwrap_or_default();
    let mut lines = vec![format!("{} v{} ({})", m.name, m.version, m.id)];
    lines.extend(m.permissions.lines().into_iter().map(|l| format!("asks:   {}", l.original)));
    lines.extend(m.themes.iter().map(|t| format!("theme:  {}", t.name)));
    if !m.icons.is_empty() { lines.push(format!("icons:  {}", m.icons.keys().cloned().collect::<Vec<_>>().join(", "))); }
    for i in m.icons.values() {
        match file(i).map(|s| super::file_icons::safe(&s)) { None => problems.push(format!("the icon «{i}» is not in the folder")), Some(Err(e)) => problems.push(format!("the icon «{i}»: {e}")), Some(Ok(())) => {} }
    }
    let mut host = ExtHost::new();
    host.add(m, &code, HashMap::new(), true, None, None);
    host.set_root(Some(dir.to_string_lossy().into_owned()));
    if let State::Failed(e) = &host.infos()[0].state { problems.push(e.clone()); }
    for p in host.panels() {
        host.open_panel(&p.key);
        let tree = host.render(&p.key, &HashMap::new()).unwrap_or_default();
        if !tree.get("t").is_some_and(Value::is_string) { problems.push(format!("panel «{}»: render() must return a component such as ced.col([...])", p.id)); }
        inspect(&tree, &mut problems);
        lines.push(format!("panel:  {} ({})", p.title, if p.tab { "tab" } else { "popup" }));
    }
    for o in host.take_outs() { if let Out::Error(_, e) = o { problems.push(e); } }
    problems.sort();
    problems.dedup();
    if problems.is_empty() { Ok(lines.join("\n")) } else { Err(problems.join("\n")) }
}

fn inspect(v: &Value, problems: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| inspect(x, problems)),
        Value::Object(o) => {
            if let Some(i) = o.get("icon").and_then(Value::as_str) {
                if !i.is_empty() && icons::svg(i).is_none() { problems.push(format!("unknown icon «{i}» (available: {})", icons::ICONS.iter().map(|x| x.0).collect::<Vec<_>>().join(", "))); }
            }
            if o.get("t").and_then(Value::as_str) == Some("text") && o.get("style").and_then(Value::as_str) == Some("err") {
                if let Some(t) = o.get("text").and_then(Value::as_str).filter(|t| t.starts_with("Error while drawing")) { problems.push(t.into()); }
            }
            o.values().for_each(|x| inspect(x, problems));
        }
        _ => {}
    }
}
