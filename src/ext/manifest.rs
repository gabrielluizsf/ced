//! `extension.json`: identidade da extensão + **o que ela pede** e **o que ela altera no app**.
//! O Ced mostra isso ao usuário antes de instalar (ele pode recusar) e aplica em tempo de execução:
//! o que não foi declarado aqui a extensão simplesmente não consegue fazer.

use crate::i18n::{tr, tr_args, tr_mark};
use serde_json::Value;
use std::collections::BTreeSet;

/// Partes do app que uma extensão pode alterar (`permissions.ui`).
pub const UI_PARTS: &[&str] = &["panel", "status", "language", "theme", "icons"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Permissions {
    /// Programas que pode executar (só o nome, ex. "git"). `"*"` = qualquer um.
    pub exec: BTreeSet<String>,
    /// Pode saber qual é a pasta do projeto aberto (e os programas rodam nela).
    pub workspace: bool,
    /// Partes da interface que altera: "theme" (temas na lista de temas), "panel" (botão + popup), "status" (mensagens na barra de status),
    /// "language" (traduções dos textos do editor e troca de idioma).
    pub ui: BTreeSet<String>,
    /// Declara que acessa a internet (informativo: o app não consegue filtrar a rede de um programa externo).
    pub network: bool,
    /// Lê as conversas e os comandos dos agentes de IA nesta máquina.
    pub agents: bool,
    /// Também continua as conversas deles num terminal e organiza as tarefas.
    pub agents_manage: bool,
    /// Extensões de nome de arquivo (`opens`) que o painel abre no lugar do editor.
    pub opens: BTreeSet<String>,
}

const MAX_OPENS: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// Vazio: a extensão só traz temas ou ícones, sem código.
    pub main: String,
    pub icon: Option<String>,
    pub permissions: Permissions,
    /// Texto livre, escrito pelo autor: o que a extensão muda no app.
    pub modifies: Vec<String>,
    /// Temas que entram na lista de temas (pedem `ui: ["theme"]`).
    pub themes: Vec<super::themes::ThemeSpec>,
    /// Final do nome do arquivo -> desenho dele (pede `ui: ["icons"]`).
    pub icons: std::collections::BTreeMap<String, String>,
    /// Idioma em que a extensão foi escrita (opcional; vence a detecção automática).
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk { Info, Warn, Danger }

#[derive(Debug, Clone, PartialEq)]
pub struct PermLine {
    pub risk: Risk,
    pub text: String,
    /// Em português, para aparecer junto da tradução.
    pub original: String,
}

fn line(risk: Risk, key: &str, args: &[(&str, &dyn std::fmt::Display)]) -> PermLine {
    PermLine { risk, text: tr_args(key, args), original: crate::i18n::fill(key, args) }
}

impl Permissions {
    /// Quem declarou «git» roda o git do sistema: um caminho («./git») poderia ser outro programa com o mesmo nome.
    pub fn allows_exec(&self, program: &str) -> bool {
        self.exec.contains("*") || (simple_name(program) && !program.contains(':') && self.exec.contains(program.strip_suffix(".exe").unwrap_or(program)))
    }
    pub fn allows_ui(&self, part: &str) -> bool { self.ui.contains(part) }

    /// Forma canônica (estável) das permissões: guardada no momento do "aceitar" e comparada ao carregar.
    /// Se o arquivo for editado depois para pedir mais, a chave muda e a extensão deixa de carregar.
    pub fn key(&self) -> String {
        // `agents` só entra quando pedido: o consentimento já gravado das outras extensões continua valendo
        // o mesmo vale para `opens`
        let opens = if self.opens.is_empty() { String::new() } else { format!(";opens={}", self.opens.iter().cloned().collect::<Vec<_>>().join(",")) };
        format!("exec={};ws={};ui={};net={}{}{opens}",
            self.exec.iter().cloned().collect::<Vec<_>>().join(","), self.workspace as u8,
            self.ui.iter().cloned().collect::<Vec<_>>().join(","), self.network as u8, if self.agents_manage { ";agents=2" } else if self.agents { ";agents=1" } else { "" })
    }

    /// Linhas para a tela de consentimento, da mais perigosa para a mais branda.
    pub fn lines(&self) -> Vec<PermLine> {
        let mut v = Vec::new();
        if self.exec.contains("*") {
            v.push(line(Risk::Danger, tr_mark("Run ANY program on your computer, with your user permissions"), &[]));
        } else if !self.exec.is_empty() {
            let list = self.exec.iter().map(|p| format!("«{p}»")).collect::<Vec<_>>().join(", ");
            v.push(line(Risk::Warn, tr_mark("Run {list} on your computer, with your user permissions (no shell)"), &[("list", &list)]));
        }
        if self.network { v.push(line(Risk::Warn, tr_mark("Access the internet"), &[])); }
        if self.agents { v.push(line(Risk::Warn, tr_mark("Read the conversations and commands of the AI agents on this computer (Claude Code, Codex, OpenCode)"), &[])); }
        if self.agents_manage { v.push(line(Risk::Warn, tr_mark("Continue the conversations of those agents in a terminal and organize their tasks, when you click"), &[])); }
        if self.workspace { v.push(line(Risk::Info, tr_mark("Know which project folder is open (programs run in it)"), &[])); }
        if self.allows_ui("panel") { v.push(line(Risk::Info, tr_mark("Create a button on the top bar that opens a panel (popup)"), &[])); }
        if !self.opens.is_empty() {
            let list = self.opens.iter().map(|e| format!("«.{e}»")).collect::<Vec<_>>().join(", ");
            v.push(line(Risk::Info, tr_mark("Open {list} files in its panel instead of the editor"), &[("list", &list)]));
        }
        if self.allows_ui("status") { v.push(line(Risk::Info, tr_mark("Write messages in the status bar"), &[])); }
        if self.allows_ui("theme") { v.push(line(Risk::Info, tr_mark("Add color themes to the theme list (you choose when to use them)"), &[])); }
        if self.allows_ui("icons") { v.push(line(Risk::Info, tr_mark("Change the icons of the files in the tree, the tabs and the search"), &[])); }
        if self.allows_ui("language") { v.push(line(Risk::Warn, tr_mark("Add languages and words and switch the editor language: translated texts, including warnings and permission requests, may become the ones it provides"), &[])); }
        if v.is_empty() { v.push(line(Risk::Info, tr_mark("No permissions: it runs no programs and does not change the interface"), &[])); }
        v.sort_by(|a, b| b.risk.cmp(&a.risk));
        v
    }

    pub fn max_risk(&self) -> Risk { self.lines().iter().map(|l| l.risk).max().unwrap_or(Risk::Info) }

    /// O que `new` pede a mais do que `old` (para mostrar numa atualização).
    pub fn added_vs(&self, old: &Permissions) -> Vec<String> {
        let mut v = Vec::new();
        for p in self.exec.difference(&old.exec) { v.push(if p == "*" { tr("run any program").to_string() } else { tr_args("run «{program}»", &[("program", p)]) }); }
        for p in self.ui.difference(&old.ui) { v.push(tr_args("change the interface: {part}", &[("part", p)])); }
        if self.agents && !old.agents { v.push(tr("read the AI agents").into()); }
        if self.agents_manage && !old.agents_manage { v.push(tr("continue the AI agents' work").into()); }
        for e in self.opens.difference(&old.opens) { v.push(tr_args("open «.{ext}» files", &[("ext", e)])); }
        if self.workspace && !old.workspace { v.push(tr("see the project folder").into()); }
        if self.network && !old.network { v.push(tr("access the internet").into()); }
        v
    }
}

fn simple_name(s: &str) -> bool { !s.is_empty() && !s.contains(['/', '\\', '\0']) && s != "." && s != ".." }

pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-') && !id.ends_with('-')
}

fn str_field(v: &Value, k: &str) -> Result<String, String> {
    match v.get(k) {
        Some(Value::String(s)) => Ok(s.trim().to_string()),
        Some(_) => Err(tr_args("extension.json: \"{field}\" must be text", &[("field", &k)])),
        None => Ok(String::new()),
    }
}

pub fn parse(json: &str) -> Result<Manifest, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| tr_args("invalid extension.json: {e}", &[("e", &e)]))?;
    if !v.is_object() { return Err(tr("extension.json must be an object").into()); }
    let id = str_field(&v, "id")?;
    if !valid_id(&id) { return Err(tr_args("extension.json: invalid id «{id}» (use a-z, 0-9 and hyphen, up to 40 characters)", &[("id", &id)])); }
    let name = str_field(&v, "name")?;
    if name.is_empty() { return Err(tr("extension.json: \"name\" is missing").into()); }
    let themes = super::themes::parse(v.get("themes"))?;
    let icons = super::file_icons::parse(v.get("icons"))?;
    let main = { let m = str_field(&v, "main")?; if m.is_empty() && themes.is_empty() && icons.is_empty() { "index.ts".to_string() } else { m } };
    if main.is_empty() { /* só temas ou ícones */ } else if !simple_name(&main) || !(main.ends_with(".ts") || main.ends_with(".js")) {
        return Err(tr("extension.json: \"main\" must be a .ts/.js file at the extension root").into());
    }
    let icon = { let i = str_field(&v, "icon")?; if i.is_empty() { None } else { Some(i) } };
    if let Some(i) = &icon { if !simple_name(i) || !i.ends_with(".svg") { return Err(tr("extension.json: \"icon\" must be a .svg at the root").into()); } }

    let mut p = Permissions::default();
    let perms = v.get("permissions").ok_or_else(|| tr("extension.json: \"permissions\" is missing (declare what the extension needs; use {} if nothing)"))?;
    let po = perms.as_object().ok_or_else(|| tr("extension.json: \"permissions\" must be an object"))?;
    for (k, val) in po {
        match k.as_str() {
            "exec" => {
                for x in val.as_array().ok_or_else(|| tr("permissions.exec must be a list of program names"))? {
                    let s = x.as_str().ok_or_else(|| tr("permissions.exec: items must be text"))?.trim();
                    if s != "*" && !simple_name(s) { return Err(tr_args("permissions.exec: «{name}» is not a program name (no path)", &[("name", &s)])); }
                    p.exec.insert(s.to_string());
                }
            }
            "workspace" => p.workspace = match val.as_str() { Some("read") => true, Some("none") => false, _ => return Err(tr("permissions.workspace: use \"read\" or \"none\"").into()) },
            "agents" => (p.agents, p.agents_manage) = match val.as_str() { Some("read") => (true, false), Some("manage") => (true, true), Some("none") => (false, false), _ => return Err(tr("permissions.agents: use \"read\", \"manage\" or \"none\"").into()) },
            "network" => p.network = val.as_bool().ok_or_else(|| tr("permissions.network must be true/false"))?,
            "ui" => {
                for x in val.as_array().ok_or_else(|| tr("permissions.ui must be a list"))? {
                    let s = x.as_str().ok_or_else(|| tr("permissions.ui: items must be text"))?;
                    if !UI_PARTS.contains(&s) { return Err(tr_args("permissions.ui: unknown «{part}» (valid: {valid})", &[("part", &s), ("valid", &UI_PARTS.join(", "))])); }
                    p.ui.insert(s.to_string());
                }
            }
            other => return Err(tr_args("permissions: unknown «{name}» (this version of Ced does not understand it)", &[("name", &other)])),
        }
    }
    if let Some(o) = v.get("opens") {
        let bad = || tr("extension.json: \"opens\" must be a list of up to 10 file name endings (a-z and 0-9, without the dot)").to_string();
        let list = o.as_array().filter(|a| (1..=MAX_OPENS).contains(&a.len())).ok_or_else(bad)?;
        for x in list {
            let s = x.as_str().filter(|s| (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())).ok_or_else(bad)?;
            p.opens.insert(s.to_string());
        }
        if !p.allows_ui("panel") { return Err(tr("permissions: \"opens\" requires \"ui\": [\"panel\"]").into()); }
    }
    // quem executa programas precisa de uma pasta onde executar
    if !p.exec.is_empty() && !p.workspace { return Err(tr("permissions: \"exec\" requires \"workspace\": \"read\" (programs run in the project folder)").into()); }

    let modifies: Vec<String> = match v.get("modifies") {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => Vec::new(),
    };
    if modifies.is_empty() { return Err(tr("extension.json: \"modifies\" must list what the extension changes in the app (at least one line)").into()); }
    if !themes.is_empty() && !p.allows_ui("theme") { return Err(tr("permissions: \"themes\" requires \"ui\": [\"theme\"]").into()); }
    if !icons.is_empty() && !p.allows_ui("icons") { return Err(tr("permissions: \"icons\" requires \"ui\": [\"icons\"]").into()); }

    let language = Some(str_field(&v, "language")?).filter(|l| !l.is_empty());
    if language.as_ref().is_some_and(|l| l.len() > 12 || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        return Err(tr("extension.json: \"language\" must be a language code (e.g. \"zh\")").into());
    }

    Ok(Manifest { themes, icons, language, id, name, version: { let s = str_field(&v, "version")?; if s.is_empty() { "0.0.0".into() } else { s } },
        description: str_field(&v, "description")?, author: str_field(&v, "author")?, main, icon, permissions: p, modifies })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"{"id":"git","name":"Git","version":"1.0.0","author":"Ced","main":"index.ts","icon":"icon.svg",
        "permissions":{"exec":["git"],"workspace":"read","ui":["panel","status"]},"modifies":["Botão Git na barra"]}"#;

    #[test]
    fn parses_a_valid_manifest() {
        let m = parse(OK).unwrap();
        assert_eq!((m.id.as_str(), m.main.as_str()), ("git", "index.ts"));
        assert!(m.permissions.allows_exec("git") && m.permissions.allows_exec("git.exe"));
        for other in ["./git", "/tmp/git", "../git", "a\\git.exe", "C:git", ""] { assert!(!m.permissions.allows_exec(other), "{other:?} não é o git do sistema"); }
        assert!(!m.permissions.allows_exec("rm"));
        assert!(m.permissions.allows_ui("panel"));
        assert_eq!(m.permissions.max_risk(), Risk::Warn);
    }

    #[test]
    fn rejects_bad_manifests() {
        let bad = |s: &str| parse(s).unwrap_err();
        assert!(bad("{").contains("invalid"));
        assert!(bad(r#"{"id":"A b","name":"x","permissions":{},"modifies":["a"]}"#).contains("invalid id"));
        assert!(bad(r#"{"id":"x","name":"x","modifies":["a"]}"#).contains("\"permissions\" is missing"));
        assert!(bad(r#"{"id":"x","name":"x","permissions":{},"modifies":[]}"#).contains("modifies"));
        assert!(bad(r#"{"id":"x","name":"x","permissions":{"root":true},"modifies":["a"]}"#).contains("unknown «root»"));
        assert!(bad(r#"{"id":"x","name":"x","permissions":{"exec":["/bin/sh"],"workspace":"read"},"modifies":["a"]}"#).contains("program name"));
        assert!(bad(r#"{"id":"x","name":"x","permissions":{"exec":["git"]},"modifies":["a"]}"#).contains("workspace"));
        assert!(bad(r#"{"id":"x","name":"x","main":"../x.ts","permissions":{},"modifies":["a"]}"#).contains("main"));
        assert!(bad(r#"{"id":"x","name":"x","permissions":{"ui":["window"]},"modifies":["a"]}"#).contains("unknown «window»"));
    }

    #[test]
    fn wildcard_is_dangerous_and_sorted_first() {
        let m = parse(r#"{"id":"x","name":"x","permissions":{"exec":["*"],"workspace":"read","ui":["panel"]},"modifies":["a"]}"#).unwrap();
        assert!(m.permissions.allows_exec("qualquer"));
        assert_eq!(m.permissions.max_risk(), Risk::Danger);
        assert_eq!(m.permissions.lines()[0].risk, Risk::Danger);
    }

    #[test]
    fn key_changes_when_permissions_grow_and_diff_reports_it() {
        let a = parse(OK).unwrap().permissions;
        let mut b = a.clone();
        assert_eq!(a.key(), b.key());
        b.exec.insert("curl".into());
        b.network = true;
        assert_ne!(a.key(), b.key());
        assert_eq!(b.added_vs(&a), vec!["run «curl»".to_string(), "access the internet".to_string()]);
        assert!(a.added_vs(&b).is_empty());
        let mut c = a.clone();
        c.agents = true;
        assert_eq!(c.key(), format!("{};agents=1", a.key()), "quem não pede agentes mantém a chave antiga");
        assert_eq!(c.added_vs(&a), vec!["read the AI agents".to_string()]);
        let mut d = c.clone();
        d.agents_manage = true;
        assert!(d.key() != c.key() && d.added_vs(&c).len() == 1, "ler não autoriza a continuar");
    }

    #[test]
    fn opens_is_validated_shown_and_keeps_old_keys() {
        let with = |opens: &str, ui: &str| parse(&format!(r#"{{"id":"x","name":"x","opens":{opens},"permissions":{{"ui":{ui}}},"modifies":["a"]}}"#));
        let p = with(r#"["db","sqlite3"]"#, r#"["panel"]"#).unwrap().permissions;
        let old = parse(r#"{"id":"x","name":"x","permissions":{"ui":["panel"]},"modifies":["a"]}"#).unwrap().permissions;
        assert_eq!(old.key(), "exec=;ws=0;ui=panel;net=0", "quem não usa mantém a chave antiga");
        assert_eq!(p.key(), format!("{};opens=db,sqlite3", old.key()));
        assert!(p.lines().iter().any(|l| l.text.contains("«.db», «.sqlite3»")));
        assert_eq!(p.added_vs(&old), ["open «.db» files", "open «.sqlite3» files"]);
        assert!(old.added_vs(&p).is_empty());
        for bad in [r#"[]"#, r#""db""#, r#"[".db"]"#, r#"["DB"]"#, r#"["a/b"]"#, r#"[""]"#, r#"[1]"#, r#"["a","b","c","d","e","f","g","h","i","j","k"]"#] {
            assert!(with(bad, r#"["panel"]"#).unwrap_err().contains("opens"), "{bad}");
        }
        assert!(with(r#"["db"]"#, "[]").unwrap_err().contains("panel"));
    }

    #[test]
    fn empty_permissions_say_so() {
        let m = parse(r#"{"id":"x","name":"x","permissions":{},"modifies":["a"]}"#).unwrap();
        assert!(m.permissions.lines()[0].text.contains("No permissions"));
    }
}
