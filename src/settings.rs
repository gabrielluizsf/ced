//! Configuração do usuário em ~/.config/ced/settings.ini (mesmo formato do Ced em C, então o arquivo existente continua valendo).
//! Leitura e gravação passam pelo rfs_br.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub file: PathBuf,
    pub theme: String,
    /// Id do idioma da interface; um id desconhecido vale como português, mas continua gravado.
    pub language: String,
    /// Caminhos absolutos, o mais recente primeiro.
    pub recent: Vec<String>,
    /// id do comando -> atalho personalizado (só o que difere do padrão).
    pub keys: BTreeMap<String, String>,
    /// Pasta com o código das extensões embutidas, para quem desenvolve o Ced (vazio: usa as do binário).
    pub extensions_dev: String,
    /// Ordem dos ícones da barra de cima; vazia vale a de fábrica.
    pub bar: Vec<String>,
    /// Os agentes podem responder às perguntas do Ced (apagar, mover, fechar) no lugar do usuário.
    pub ai_answers: bool,
    /// Não procurar versões novas do Ced.
    pub no_updates: bool,
    /// desenhar com o processador, sem a placa de vídeo
    pub software: bool,
}

pub fn default_file() -> PathBuf { crate::platform::config_dir().join("ced").join("settings.ini") }

/// Texto de lista no formato do GKeyFile: itens separados por ';', com '\;' e '\\' escapados.
fn parse_list(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for c in v.chars() {
        if esc { cur.push(c); esc = false; }
        else if c == '\\' { esc = true; }
        else if c == ';' { out.push(std::mem::take(&mut cur)); }
        else { cur.push(c); }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn fmt_list(items: &[String]) -> String {
    let mut s = String::new();
    for it in items {
        for c in it.chars() {
            if c == ';' || c == '\\' { s.push('\\'); }
            s.push(c);
        }
        s.push(';');
    }
    s
}

impl Settings {
    /// Padrões se o arquivo não existir; descarta pastas recentes que sumiram.
    pub fn load(file: &Path) -> Settings {
        let mut s = Settings { file: file.to_path_buf(), theme: "phosphor".into(), language: "en".into(), ..Default::default() };
        if let Ok(text) = crate::fsops::read_text(file) {
            s.parse(&text);
        }
        s
    }

    pub fn parse(&mut self, text: &str) {
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') { continue; }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { section = name.to_string(); continue; }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match (section.as_str(), k) {
                ("ui", "theme") if !v.is_empty() => self.theme = v.to_string(),
                ("ui", "language") if !v.is_empty() => self.language = v.to_string(),
                ("ui", "bar") => self.bar = parse_list(v),
                ("agents", "answer") => self.ai_answers = v == "1",
                ("screen", "software") => self.software = v == "1",
                ("updates", "check") => self.no_updates = v == "0",
                ("extensions", "dev") => self.extensions_dev = v.to_string(),
                ("recent", "folders") => {
                    for p in parse_list(v) {
                        if self.recent.len() < MAX_RECENT && Path::new(&p).is_dir() { self.recent.push(p); }
                    }
                }
                ("keys", _) if !v.is_empty() => { self.keys.insert(k.to_string(), v.to_string()); }
                _ => {}
            }
        }
    }

    pub fn to_text(&self) -> String {
        let language = if self.language.is_empty() { String::new() } else { format!("language={}\n", self.language) };
        let bar = if self.bar.is_empty() { String::new() } else { format!("bar={}\n", fmt_list(&self.bar)) };
        let mut o = format!("[ui]\ntheme={}\n{language}{bar}\n[recent]\nfolders={}\n", self.theme, fmt_list(&self.recent));
        if !self.extensions_dev.is_empty() { o.push_str(&format!("\n[extensions]\ndev={}\n", self.extensions_dev)); }
        if self.ai_answers { o.push_str("\n[agents]\nanswer=1\n"); }
        if self.software { o.push_str("\n[screen]\nsoftware=1\n"); }
        if self.no_updates { o.push_str("\n[updates]\ncheck=0\n"); }
        if !self.keys.is_empty() {
            o.push_str("\n[keys]\n");
            for (k, v) in &self.keys { o.push_str(&format!("{k}={v}\n")); }
        }
        o
    }

    /// Grava de forma atômica (via fsops/rfs_br): uma queda no meio do salvar não corrompe suas configurações.
    pub fn save(&self) -> bool {
        if let Some(dir) = self.file.parent() {
            if crate::fsops::ensure_dir(dir).is_err() { return false; }
        }
        crate::fsops::write_text(&self.file, &self.to_text()).is_ok()
    }

    pub fn remove_recent(&mut self, path: &str) { self.recent.retain(|p| p != path); }

    pub fn add_recent(&mut self, path: &str) {
        let p = canonical(path);
        self.remove_recent(&p);
        self.recent.insert(0, p);
        self.recent.truncate(MAX_RECENT);
    }
}

/// Caminho absoluto sem `.`/`..`/separadores duplos (sem exigir que exista, como g_canonicalize_filename).
pub fn canonical(path: &str) -> String {
    let p = Path::new(path);
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut out = PathBuf::new();
    for c in abs.components() {
        use std::path::Component::*;
        match c {
            Prefix(_) | RootDir => out.push(c.as_os_str()),
            ParentDir => { out.pop(); }
            Normal(n) => out.push(n),
            CurDir => {}
        }
    }
    out.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_development_folder_survives_saving() {
        let mut s = Settings::default();
        assert!(!s.to_text().contains("[extensions]"));
        s.parse("[extensions]\ndev=/p/ced/extensions\n");
        let mut again = Settings::default();
        again.parse(&s.to_text());
        assert_eq!(again.extensions_dev, "/p/ced/extensions");
    }

    fn tmpdir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ced-set-{}-{}", n, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn defaults_when_missing() {
        let s = Settings::load(&std::env::temp_dir().join("ced-nao-existe").join("settings.ini"));
        assert_eq!(s.theme, "phosphor");
        assert!(s.recent.is_empty() && s.keys.is_empty());
    }

    #[test]
    fn roundtrip_and_drops_missing_dirs() {
        let d = tmpdir("rt");
        let proj = d.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let f = d.join("cfg/settings.ini");
        let mut s = Settings::load(&f);
        s.theme = "ice".into();
        s.add_recent(proj.to_str().unwrap());
        s.recent.push(std::env::temp_dir().join("ced-nao-existe-mais").to_string_lossy().into_owned());
        s.keys.insert("run".into(), "Ctrl+r".into());
        assert!(s.save());
        let t = Settings::load(&f);
        assert_eq!(t.theme, "ice");
        assert_eq!(t.recent, vec![proj.to_string_lossy().to_string()]);
        assert_eq!(t.keys.get("run").map(String::as_str), Some("Ctrl+r"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn recent_dedup_order_and_cap() {
        let base = std::env::temp_dir();
        let p = |n: &str| canonical(base.join(n).to_str().unwrap());
        let mut s = Settings::default();
        for i in 0..12 { s.add_recent(base.join(format!("p{i}")).to_str().unwrap()); }
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], p("p11"));
        s.add_recent(base.join("p5").join("..").join("p9").to_str().unwrap());
        assert_eq!(s.recent[0], p("p9"));
        assert_eq!(s.recent.iter().filter(|x| **x == p("p9")).count(), 1);
        s.remove_recent(&p("p9"));
        assert!(!s.recent.contains(&p("p9")));
    }

    #[test]
    fn canonical_resolves_dots() {
        let base = std::env::temp_dir();
        let a = canonical(base.join("x").join(".").join("y").join("..").join("z").to_str().unwrap());
        assert_eq!(a, canonical(base.join("x").join("z").to_str().unwrap()));
        assert!(Path::new(&canonical("rel/ativo")).is_absolute());
        // `ced .` e `ced ./` no terminal
        let here = std::env::current_dir().unwrap();
        for dot in [".", "./"] { assert_eq!(Path::new(&canonical(dot)), here, "{dot}"); }
    }

    #[test]
    fn list_escaping() {
        let v = vec!["/a;b".to_string(), "/c\\d".to_string()];
        assert_eq!(parse_list(&fmt_list(&v)), v);
    }

    #[test]
    fn language_roundtrip_default_and_unknown() {
        let d = tmpdir("lang");
        let f = d.join("settings.ini");
        std::fs::write(&f, "[ui]\ntheme=ice\n").unwrap();
        let mut s = Settings::load(&f);
        assert_eq!((s.theme.as_str(), s.language.as_str()), ("ice", "en"), "arquivo antigo, sem language");
        s.language = "xx".into();
        assert!(s.save());
        assert_eq!(Settings::load(&f).language, "xx", "idioma desconhecido não é apagado");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn reads_glib_keyfile() {
        let mut s = Settings::default();
        s.parse("[ui]\ntheme=cyber\n[keys]\nrun=F6\nvazio=\n");
        assert_eq!(s.theme, "cyber");
        assert_eq!(s.keys.len(), 1);
    }
}
