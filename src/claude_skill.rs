//! A skill `ced-extension-creator` do Claude Code: vai junto com `ced --install` e sai com `ced --uninstall`.
//! Só mexe no que o próprio Ced gravou: uma skill que o usuário editou fica como está.
use std::path::{Path, PathBuf};

const NAME: &str = "ced-extension-creator";
/// Guarda o resumo do que foi gravado, para saber se alguém editou depois.
const MARK: &str = ".installed-by-ced";
const FILES: [(&str, &str); 6] = [
    ("SKILL.md", include_str!("../skills/ced-extension-creator/SKILL.md")),
    ("ced.d.ts", crate::ext::bundled::TYPES),
    ("examples/panel/extension.json", include_str!("../skills/ced-extension-creator/examples/panel/extension.json")),
    ("examples/panel/index.ts", include_str!("../skills/ced-extension-creator/examples/panel/index.ts")),
    ("examples/panel/icon.svg", include_str!("../skills/ced-extension-creator/examples/panel/icon.svg")),
    ("examples/theme/extension.json", include_str!("../skills/ced-extension-creator/examples/theme/extension.json")),
];

/// Pasta do Claude Code, se ele existe nesta máquina.
fn claude_dir() -> Option<PathBuf> {
    let d = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::platform::home_dir().join(".claude"));
    d.is_dir().then_some(d)
}

pub fn install() -> String {
    match claude_dir() {
        Some(d) => install_in(&d).unwrap_or_else(|e| format!("skill      not installed: {e}")),
        None => "skill      Claude Code not found; run \"ced --install\" again after installing it to get the ced-extension-creator skill".into(),
    }
}

pub fn uninstall() -> Option<String> { claude_dir().and_then(|d| uninstall_in(&d)) }

#[derive(PartialEq)]
enum Found { Nothing, Ours, Edited }

fn sum<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    let all: String = texts.map(|t| format!("{}:{t}", t.len())).collect();
    format!("{:016x}", crate::doc::fnv(&all))
}

fn found(dir: &Path) -> Found {
    // um atalho para outra pasta é do usuário
    if std::fs::symlink_metadata(dir).is_err() { return Found::Nothing; }
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
    let mark = read(MARK);
    let mut lines = mark.lines();
    let saved = lines.next().unwrap_or("");
    let now: Vec<String> = lines.map(read).collect();
    let real = std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    if real && !saved.is_empty() && sum(now.iter().map(String::as_str)) == saved { Found::Ours } else { Found::Edited }
}

pub fn install_in(claude: &Path) -> Result<String, String> {
    let dir = claude.join("skills").join(NAME);
    let old = found(&dir);
    if old == Found::Edited { return Ok(format!("skill      {} was changed by you, so it was kept as it is", dir.display())); }
    if old == Found::Ours { remove(&dir); }
    for (name, text) in FILES {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap_or(&dir)).and_then(|_| std::fs::write(&p, text)).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let names: Vec<&str> = FILES.iter().map(|f| f.0).collect();
    std::fs::write(dir.join(MARK), format!("{}\n{}\n", sum(FILES.iter().map(|f| f.1)), names.join("\n"))).map_err(|e| e.to_string())?;
    Ok(format!("skill      {} (Claude Code: ask for a Ced extension)", dir.display()))
}

/// Apaga só os arquivos anotados e as pastas que ficarem vazias.
fn remove(dir: &Path) {
    let mark = std::fs::read_to_string(dir.join(MARK)).unwrap_or_default();
    for n in mark.lines().skip(1).filter(|n| !n.contains("..") && Path::new(n).is_relative()) { let _ = std::fs::remove_file(dir.join(n)); }
    let _ = std::fs::remove_file(dir.join(MARK));
    for d in ["examples/panel", "examples/theme", "examples", ""] { let _ = std::fs::remove_dir(dir.join(d)); }
}

pub fn uninstall_in(claude: &Path) -> Option<String> {
    let dir = claude.join("skills").join(NAME);
    match found(&dir) {
        Found::Nothing => None,
        Found::Edited => Some(format!("kept       {} (changed by you)", dir.display())),
        Found::Ours => { remove(&dir); Some(format!("removed    {}", dir.display())) }
    }
}
