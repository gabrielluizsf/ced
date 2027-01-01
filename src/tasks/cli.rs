//! `ced --task …`: o mesmo que as ferramentas MCP, para scripts que rodam em segundo plano.

use super::door;
use super::store::Store;
use std::path::Path;

pub const USAGE: &str = "usage: ced --task begin ID PROJECT TITLE STEP... | step ID N running|done|failed [NOTE] | image ID FILE | reject ID | restore ID | finish AGENT | unfinish AGENT | open";

pub fn here() -> String { std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default() }

fn show() -> Result<(), String> { door::send("agents", serde_json::Value::Null, &here(), false).map(|_| ()).map_err(|e| e.to_string()) }

/// Os agentes desta máquina, como o painel os lê.
pub fn agents() -> Vec<crate::agents::Agent> { crate::agents::scan::World::local().refresh(crate::agents::files::now_ms()).agents }

pub fn run(args: &[String]) -> Result<(), String> {
    let store = Store::local();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["begin", id, project, title, steps @ ..] if !steps.is_empty() => {
            store.begin(id, project, &here(), title, &args[4..])?;
            show()
        }
        ["step", id, n, state, note @ ..] => store.set(id, n.parse().map_err(|_| USAGE.to_string())?, state, &note.join(" ")).map(|_| ()),
        ["image", id, path] => store.set_image(id, Path::new(path)),
        ["reject", id] => store.reject(id, true),
        ["restore", id] => store.reject(id, false),
        ["finish", who] => super::finish::finish(&store, &agents(), &|| door::agents_panel(&here()), who).map(|id| println!("{id}")),
        ["unfinish", who] => super::finish::bring_back(&store, who).map(|id| println!("{id}")),
        ["open"] => show(),
        _ => Err(USAGE.into()),
    }
}
