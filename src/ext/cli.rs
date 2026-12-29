//! `ced --extension …`: para quem escreve extensões.
use super::check::check;
use crate::tasks::door::{send, Sent};
use std::path::Path;

const USAGE: &str = "usage: ced --extension check FOLDER | install FOLDER";

pub fn run(args: &[String]) -> Result<String, String> {
    let [op, dir] = args else { return Err(USAGE.into()) };
    let dir = std::fs::canonicalize(Path::new(dir)).map_err(|e| format!("{dir}: {e}"))?;
    let report = check(&dir)?;
    match op.as_str() {
        "check" => Ok(format!("{report}\nOK: ready to install")),
        "install" => {
            let path = crate::settings::canonical(&dir.to_string_lossy());
            match send("extension", serde_json::json!({ "path": path }), "", true).map_err(|e| e.to_string())? {
                Sent::Answer(Ok(v)) => Ok(v.as_str().unwrap_or("sent to Ced").to_string()),
                Sent::Answer(Err(e)) => Err(e),
                Sent::Opening => Ok("Ced is opening".into()),
                Sent::NoScreen => Err("Ced is closed and there is no screen to open it on".into()),
            }
        }
        _ => Err(USAGE.into()),
    }
}
