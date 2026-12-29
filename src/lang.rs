//! Linguagens suportadas: servidor LSP, comandos de executar/testar e instalação do servidor sem sudo.
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangId { C, Cpp, Rust, Zig, Py, Java, Go, Ts, Js, Jsx, Html, Css }

#[derive(Debug)]
pub struct Lang {
    pub id: LangId,
    pub name: &'static str,
    /// Extensões (com ponto), separadas por espaço.
    pub exts: &'static str,
    /// Comando do language server (stdio).
    pub lsp_cmd: &'static str,
    /// languageId do LSP.
    pub lsp_id: &'static str,
}

pub static LANGS: &[Lang] = &[
    Lang { id: LangId::C, name: "C", exts: ".c .h", lsp_cmd: "clangd", lsp_id: "c" },
    Lang { id: LangId::Cpp, name: "C++", exts: ".cpp .cc .cxx .hpp .hh .hxx", lsp_cmd: "clangd", lsp_id: "cpp" },
    Lang { id: LangId::Rust, name: "Rust", exts: ".rs", lsp_cmd: "rust-analyzer", lsp_id: "rust" },
    Lang { id: LangId::Zig, name: "Zig", exts: ".zig", lsp_cmd: "zls", lsp_id: "zig" },
    Lang { id: LangId::Py, name: "Python", exts: ".py", lsp_cmd: "pylsp", lsp_id: "python" },
    Lang { id: LangId::Java, name: "Java", exts: ".java", lsp_cmd: "jdtls", lsp_id: "java" },
    Lang { id: LangId::Go, name: "Go", exts: ".go", lsp_cmd: "gopls", lsp_id: "go" },
    Lang { id: LangId::Ts, name: "TypeScript", exts: ".ts .tsx .mts", lsp_cmd: "typescript-language-server --stdio", lsp_id: "typescript" },
    Lang { id: LangId::Js, name: "JavaScript", exts: ".js .mjs .cjs", lsp_cmd: "typescript-language-server --stdio", lsp_id: "javascript" },
    Lang { id: LangId::Jsx, name: "JSX", exts: ".jsx", lsp_cmd: "typescript-language-server --stdio", lsp_id: "javascriptreact" },
    Lang { id: LangId::Html, name: "HTML", exts: ".html .htm", lsp_cmd: "vscode-html-language-server --stdio", lsp_id: "html" },
    Lang { id: LangId::Css, name: "CSS", exts: ".css", lsp_cmd: "vscode-css-language-server --stdio", lsp_id: "css" },
];

pub fn detect(path: &str) -> Option<&'static Lang> {
    let name = crate::platform::file_name(path);
    let dot = name.rfind('.')?;
    let ext = name[dot..].to_ascii_lowercase();
    LANGS.iter().find(|l| l.exts.split(' ').any(|e| e == ext))
}

pub fn lsp_id(l: Option<&Lang>, path: &str) -> &'static str {
    match l {
        None => "plaintext",
        Some(l) if l.id == LangId::Ts && path.ends_with(".tsx") => "typescriptreact",
        Some(l) => l.lsp_id,
    }
}

/// Dialeto do shell que vai executar os comandos: `sh` (Linux/macOS) ou `cmd.exe` (Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor { Sh, Cmd }

impl Flavor {
    /// O do terminal embutido nesta plataforma (CED_SHELL com outro shell no Windows exige comandos próprios).
    pub fn native() -> Flavor { if cfg!(windows) { Flavor::Cmd } else { Flavor::Sh } }
}

/// Aspas simples para o `sh`.
pub fn sh_quote(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }

pub fn quote(f: Flavor, s: &str) -> String {
    match f { Flavor::Sh => sh_quote(s), Flavor::Cmd => format!("\"{}\"", s.replace('"', "\"\"")) }
}

fn cd(f: Flavor, dir: &str) -> String {
    match f { Flavor::Sh => format!("cd {}", sh_quote(dir)), Flavor::Cmd => format!("cd /d {}", quote(f, dir)) }
}

/// Executável gerado por `cc`/`rustc` (já com aspas no `cmd`). Fica na pasta do usuário: em `/tmp`, outra pessoa
/// do mesmo computador poderia trocá-lo antes de ele rodar.
fn tmp_exe(f: Flavor, name: &str) -> String {
    match f { Flavor::Sh => format!("~/.cache/{name}"), Flavor::Cmd => format!("\"%TEMP%\\{name}.exe\"") }
}

fn python(f: Flavor) -> &'static str { match f { Flavor::Sh => "python3", Flavor::Cmd => "python" } }

fn note(f: Flavor, text: &str) -> String {
    match f { Flavor::Sh => format!("echo {}", sh_quote(text)), Flavor::Cmd => format!("echo {}", text.replace(['&', '|', '<', '>', '^', '%'], " ")) }
}

/// Sobe diretórios procurando um arquivo (até 8 níveis); devolve a pasta que o contém.
pub fn find_up(path: &str, name: &str) -> Option<String> {
    let mut dir = Path::new(path).parent()?.to_path_buf();
    for _ in 0..8 {
        if dir.join(name).exists() { return Some(dir.to_string_lossy().into_owned()); }
        if !dir.pop() { break; }
    }
    None
}

/// A pasta dos executáveis pode ainda não existir numa conta nova.
fn make_cache() { let _ = std::fs::create_dir_all(crate::platform::home_dir().join(".cache")); }

pub fn run_command(l: &Lang, path: &str) -> Option<String> { make_cache(); run_command_for(Flavor::native(), l, path) }
pub fn test_command(l: &Lang, path: &str) -> Option<String> { make_cache(); test_command_for(Flavor::native(), l, path) }

pub fn run_command_for(f: Flavor, l: &Lang, path: &str) -> Option<String> {
    let q = quote(f, path);
    let dir = crate::platform::dir_name(path);
    let tmp = tmp_exe(f, "ced_run");
    Some(match l.id {
        LangId::C => format!("cc -g -Wall -Wextra {q} -o {tmp} && {tmp}"),
        LangId::Cpp => format!("c++ -g -Wall -Wextra -std=c++20 {q} -o {tmp} && {tmp}"),
        LangId::Rust => match find_up(path, "Cargo.toml") {
            Some(p) => format!("{} && cargo run", cd(f, &p)),
            None => format!("rustc {q} -o {tmp} && {tmp}"),
        },
        LangId::Zig => format!("zig run {q}"),
        LangId::Py => format!("{} {q}", python(f)),
        LangId::Java => format!("java {q}"), // JEP 330: executa o .java direto
        LangId::Go => match find_up(path, "go.mod") {
            Some(_) => format!("{} && go run .", cd(f, &dir)),
            None => format!("go run {q}"),
        },
        LangId::Ts | LangId::Jsx => format!("npx --yes tsx {q}"),
        LangId::Js => format!("node {q}"),
        LangId::Html | LangId::Css => return None,
    })
}

pub fn test_command_for(f: Flavor, l: &Lang, path: &str) -> Option<String> {
    let q = quote(f, path);
    let dir = crate::platform::dir_name(path);
    let tmp = tmp_exe(f, "ced_test");
    Some(match l.id {
        LangId::C | LangId::Cpp => match find_up(path, "Makefile") {
            Some(p) => format!("{} && make test", cd(f, &p)),
            None => note(f, crate::i18n::tr("No Makefile with a test target")),
        },
        LangId::Rust => match find_up(path, "Cargo.toml") {
            Some(p) => format!("{} && cargo test", cd(f, &p)),
            None => format!("rustc --test {q} -o {tmp} && {tmp}"),
        },
        LangId::Zig => format!("zig test {q}"),
        LangId::Py => format!("{} && {} -m unittest discover -v", cd(f, &dir), python(f)),
        LangId::Java => {
            if let Some(p) = find_up(path, "pom.xml") { format!("{} && mvn test", cd(f, &p)) }
            else if let Some(p) = find_up(path, "build.gradle") { format!("{} && gradle test", cd(f, &p)) }
            else { note(f, crate::i18n::tr("No pom.xml/build.gradle")) }
        }
        LangId::Go => {
            let base = find_up(path, "go.mod").unwrap_or(dir);
            format!("{} && go test -v ./...", cd(f, &base))
        }
        LangId::Ts | LangId::Jsx => format!("{} && npx --yes tsx --test", cd(f, &dir)),
        LangId::Js => format!("{} && node --test", cd(f, &dir)),
        LangId::Html | LangId::Css => return None,
    })
}

pub fn html_serve_command(path: &str, root: Option<&str>, port: u16) -> String { html_serve_command_for(Flavor::native(), path, root, port) }

pub fn html_serve_command_for(f: Flavor, path: &str, root: Option<&str>, port: u16) -> String {
    let (dir, rel) = match root {
        Some(r) if crate::platform::is_within(path, r) && Path::new(path) != Path::new(r) =>
            (r.to_string(), format!("/{}", crate::platform::rel_to(path, r))),
        _ => (crate::platform::dir_name(path), format!("/{}", crate::platform::file_name(path))),
    };
    format!("npx --yes live-server {} --port={} --open={}", quote(f, &dir), port, quote(f, &rel))
}

const PRE: &str = r#"set -e
B="$HOME/.local/bin"
L="$HOME/.local/share/ced/lsp"
mkdir -p "$B" "$L"
need(){ command -v "$1" >/dev/null 2>&1 || { echo "✘ Requires '$1' to be installed"; exit 1; }; }
venv(){ need python3; python3 -m venv "$L/$1" && "$L/$1/bin/pip" install -q --upgrade "$2" && ln -sf "$L/$1/bin/$3" "$B/$3"; }
arch(){ case "$(uname -m)" in x86_64|aarch64) uname -m;; *) echo "✘ Unsupported architecture" >&2; exit 1;; esac; }
trap 'rc=$?; if [ $rc -eq 0 ]; then echo "✔ Installed in $B"; else echo "✘ Failed (exit code $rc)"; fi' EXIT
"#;

/// Script que baixa/instala o LSP na pasta do usuário, sem sudo/admin: `sh` no Unix, PowerShell no Windows.
pub fn lsp_install_script(l: &Lang) -> Option<String> {
    if cfg!(windows) { Some(crate::lsp_install_win::script(l.id)) } else { lsp_install_script_unix(l) }
}

/// Como instalar o servidor na mão (mostrado quando não há instalador automático).
pub fn lsp_install_hint(l: &Lang) -> &'static str {
    match l.id {
        LangId::C | LangId::Cpp => crate::i18n::tr("Install clangd (LLVM) and put it in your PATH."),
        LangId::Rust => crate::i18n::tr("Install with: rustup component add rust-analyzer"),
        LangId::Zig => crate::i18n::tr("Download zls from https://github.com/zigtools/zls/releases and put it in your PATH."),
        LangId::Py => crate::i18n::tr("Install with: pip install python-lsp-server"),
        LangId::Java => crate::i18n::tr("Download jdtls (Eclipse) and put it in your PATH. Requires a recent JDK (current versions need Java 25+)."),
        LangId::Go => crate::i18n::tr("Install with: go install golang.org/x/tools/gopls@latest"),
        LangId::Ts | LangId::Js | LangId::Jsx => crate::i18n::tr("Install with: npm install -g typescript@5 typescript-language-server"),
        LangId::Html | LangId::Css => crate::i18n::tr("Install with: npm install -g vscode-langservers-extracted"),
    }
}

fn lsp_install_script_unix(l: &Lang) -> Option<String> {
    let body: &str = match l.id {
        LangId::C | LangId::Cpp => "venv clangd clangd clangd\n",
        LangId::Py => "venv pylsp python-lsp-server pylsp\n",
        LangId::Rust => concat!(
            "need curl\nT=\"$(arch)\"\n",
            "curl -fL -o \"$L/ra.gz\" \"https://github.com/rust-lang/rust-analyzer/releases/latest/download/rust-analyzer-$T-unknown-linux-gnu.gz\"\n",
            "gunzip -f \"$L/ra.gz\"\nchmod +x \"$L/ra\"\nmv \"$L/ra\" \"$B/rust-analyzer\"\n"),
        LangId::Zig => concat!(
            "need curl\nneed tar\nT=\"$(arch)\"\n",
            "curl -fL -o \"$L/zls.tar.xz\" \"https://github.com/zigtools/zls/releases/latest/download/zls-$T-linux.tar.xz\"\n",
            "rm -rf \"$L/zls\"\nmkdir -p \"$L/zls\"\ntar -xJf \"$L/zls.tar.xz\" -C \"$L/zls\"\n",
            "Z=\"$(find \"$L/zls\" -type f -name zls | head -n 1)\"\nchmod +x \"$Z\"\nln -sf \"$Z\" \"$B/zls\"\n"),
        LangId::Go => "need go\nGOBIN=\"$B\" go install golang.org/x/tools/gopls@latest\n",
        LangId::Java => concat!(
            "need curl\nneed java\nneed tar\n",
            "curl -fL -o \"$L/jdtls.tar.gz\" \"https://download.eclipse.org/jdtls/snapshots/jdt-language-server-latest.tar.gz\"\n",
            "rm -rf \"$L/jdtls\"\nmkdir -p \"$L/jdtls\"\ntar -xzf \"$L/jdtls.tar.gz\" -C \"$L/jdtls\"\n",
            "printf '#!/bin/sh\\nexec \"%s\" \"$@\"\\n' \"$L/jdtls/bin/jdtls\" > \"$B/jdtls\"\nchmod +x \"$B/jdtls\"\n",
            "echo \"Note: jdtls requires a recent JDK (current versions need Java 25+)\"\n"),
        // typescript@7 é o port nativo e não traz tsserver.js: o typescript-language-server não inicia com ele
        LangId::Ts | LangId::Js | LangId::Jsx =>
            "need npm\nnpm install -g --prefix \"$L/typescript\" typescript@5 typescript-language-server\nln -sf \"$L/typescript/bin/typescript-language-server\" \"$B/typescript-language-server\"\n",
        LangId::Html | LangId::Css => "need npm\nnpm install -g --prefix \"$HOME/.local\" vscode-langservers-extracted\n",
    };
    Some(format!("{PRE}{body}"))
}

fn valid_ident(s: &str, dots: bool) -> bool {
    let mut ch = s.chars();
    match ch.next() { Some(c) if c.is_ascii_alphabetic() || c == '_' => {} _ => return false }
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || (dots && c == '.'))
}

/// Fallback de documentação quando o LSP não tem (argv, sem shell). Retorna (argv, título).
pub fn doc_fallback_argv(l: &Lang, word: &str, chain: &str) -> Option<(Vec<String>, &'static str)> {
    let c = if chain.is_empty() { word } else { chain };
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match l.id {
        LangId::C | LangId::Cpp if valid_ident(word, false) =>
            Some((v(&["man", "-P", "cat", "-s", "2,3", word]), "man page")),
        LangId::Py if valid_ident(c, true) => Some((v(&[if cfg!(windows) { "python" } else { "python3" }, "-m", "pydoc", c]), "pydoc")),
        LangId::Go if valid_ident(c, true) && c.contains('.') => Some((v(&["go", "doc", c]), "go doc")),
        _ => None,
    }
}

/// O primeiro "token" do comando do LSP (o executável).
pub fn lsp_program(l: &Lang) -> &str { l.lsp_cmd.split(' ').next().unwrap_or(l.lsp_cmd) }

#[cfg(test)]
mod tests {
    use super::*;

    const SH: Flavor = Flavor::Sh;
    const CMD: Flavor = Flavor::Cmd;

    #[test]
    fn detect_by_extension() {
        assert_eq!(detect("/x/main.c").unwrap().id, LangId::C);
        assert_eq!(detect("/x/A.CPP").unwrap().id, LangId::Cpp);
        assert_eq!(detect("a.rs").unwrap().id, LangId::Rust);
        assert_eq!(detect("a.tsx").unwrap().id, LangId::Ts);
        assert_eq!(detect("a.mjs").unwrap().id, LangId::Js);
        assert_eq!(detect("a.jsx").unwrap().id, LangId::Jsx);
        assert!(detect("README").is_none());
        assert!(detect("/dir.c/arquivo").is_none(), "ponto só no diretório");
        assert!(detect("a.xyz").is_none());
    }

    #[test]
    fn lsp_ids() {
        assert_eq!(lsp_id(None, "x"), "plaintext");
        assert_eq!(lsp_id(detect("a.tsx"), "a.tsx"), "typescriptreact");
        assert_eq!(lsp_id(detect("a.ts"), "a.ts"), "typescript");
        assert_eq!(lsp_id(detect("a.py"), "a.py"), "python");
    }

    #[test]
    fn quoting_both_flavors() {
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
        assert_eq!(quote(CMD, r"C:\Meus Projetos\a.py"), r#""C:\Meus Projetos\a.py""#);
        assert_eq!(quote(CMD, r#"a"b"#), r#""a""b""#);
    }

    #[test]
    fn run_commands_sh() {
        let p = "/tmp/ced-lang-t/x y.py";
        assert_eq!(run_command_for(SH, detect(p).unwrap(), p).unwrap(), "python3 '/tmp/ced-lang-t/x y.py'");
        assert!(run_command_for(SH, detect("a.c").unwrap(), "a.c").unwrap().contains("cc -g -Wall -Wextra 'a.c' -o ~/.cache/ced_run && ~/.cache/ced_run"));
        assert!(run_command_for(SH, detect("a.html").unwrap(), "a.html").is_none());
        assert!(run_command_for(SH, detect("a.css").unwrap(), "a.css").is_none());
        assert_eq!(run_command_for(SH, detect("a.js").unwrap(), "a.js").unwrap(), "node 'a.js'");
        assert!(run_command_for(SH, detect("a.rs").unwrap(), "/nao/existe/a.rs").unwrap().starts_with("rustc "));
    }

    #[test]
    fn run_commands_cmd() {
        let p = r"C:\ced-nao-existe\meu app\x.py";
        assert_eq!(run_command_for(CMD, detect(p).unwrap(), p).unwrap(), r#"python "C:\ced-nao-existe\meu app\x.py""#);
        let c = run_command_for(CMD, detect("a.c").unwrap(), "a.c").unwrap();
        assert_eq!(c, r#"cc -g -Wall -Wextra "a.c" -o "%TEMP%\ced_run.exe" && "%TEMP%\ced_run.exe""#);
        assert_eq!(run_command_for(CMD, detect("a.js").unwrap(), "a.js").unwrap(), r#"node "a.js""#);
        assert!(!run_command_for(CMD, detect("a.c").unwrap(), "a.c").unwrap().contains('\''), "sem aspas simples no cmd");
        assert!(run_command_for(CMD, detect("a.html").unwrap(), "a.html").is_none());
    }

    #[test]
    fn rust_project_uses_cargo() {
        let d = std::env::temp_dir().join(format!("ced-lang-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("Cargo.toml"), "").unwrap();
        let f = d.join("src").join("main.rs");
        let f = f.to_str().unwrap();
        let r = run_command_for(SH, detect(f).unwrap(), f).unwrap();
        assert!(r.starts_with("cd ") && r.ends_with("&& cargo run"));
        assert!(test_command_for(SH, detect(f).unwrap(), f).unwrap().ends_with("&& cargo test"));
        let w = run_command_for(CMD, detect(f).unwrap(), f).unwrap();
        assert!(w.starts_with("cd /d \"") && w.ends_with("&& cargo run"), "{w}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn test_commands() {
        assert_eq!(test_command_for(SH, detect("a.zig").unwrap(), "a.zig").unwrap(), "zig test 'a.zig'");
        assert!(test_command_for(SH, detect("a.html").unwrap(), "a.html").is_none());
        let none = std::env::temp_dir().join("ced-sem-nada-xyz").join("a.c");
        let none = none.to_str().unwrap();
        assert!(test_command_for(SH, detect(none).unwrap(), none).unwrap().starts_with("echo"));
        assert!(test_command_for(CMD, detect(none).unwrap(), none).unwrap().starts_with("echo"));
        let py = std::env::temp_dir().join("ced-sem-nada-xyz").join("a.py");
        let py = py.to_str().unwrap();
        assert!(test_command_for(SH, detect(py).unwrap(), py).unwrap().contains("python3 -m unittest discover"));
        assert!(test_command_for(CMD, detect(py).unwrap(), py).unwrap().contains("python -m unittest discover"));
    }

    #[test]
    fn html_serve() {
        let root = std::env::temp_dir().join("ced-site");
        let file = root.join("index.html");
        let (r, f) = (root.to_str().unwrap(), file.to_str().unwrap());
        let c = html_serve_command_for(SH, f, Some(r), 5500);
        assert_eq!(c, format!("npx --yes live-server {} --port=5500 --open='/index.html'", sh_quote(r)));
        let other = std::env::temp_dir().join("ced-outro").join("x.html");
        let c = html_serve_command_for(SH, other.to_str().unwrap(), Some(r), 5500);
        assert!(c.contains("ced-outro") && c.contains("--open='/x.html'"));
        let near = std::env::temp_dir().join("ced-sitezz").join("x.html");
        let c = html_serve_command_for(SH, near.to_str().unwrap(), Some(r), 80);
        assert!(c.contains("ced-sitezz"), "prefixo de nome não conta como dentro da raiz");
        let c = html_serve_command_for(CMD, f, Some(r), 5500);
        assert!(c.contains(&format!("live-server \"{r}\"")) && c.contains("--open=\"/index.html\""), "{c}");
    }

    #[cfg(unix)]
    #[test]
    fn install_scripts_exist_for_all() {
        for l in LANGS {
            let s = lsp_install_script(l).unwrap();
            assert!(s.starts_with("set -e"));
            assert!(s.contains("trap "));
        }
        assert!(lsp_install_script(detect("a.rs").unwrap()).unwrap().contains("rust-analyzer"));
    }

    #[test]
    fn every_language_has_an_install_hint() {
        for l in LANGS { assert!(lsp_install_hint(l).len() > 10, "{}", l.name); }
        for l in LANGS { assert!(lsp_install_script(l).is_some(), "{}", l.name); }
    }

    #[test]
    fn doc_fallbacks() {
        let (a, t) = doc_fallback_argv(detect("a.c").unwrap(), "printf", "").unwrap();
        assert_eq!(t, "man page");
        assert_eq!(a.last().unwrap(), "printf");
        assert!(doc_fallback_argv(detect("a.c").unwrap(), "a;rm", "").is_none(), "nada de injeção");
        let (a, t) = doc_fallback_argv(detect("a.py").unwrap(), "join", "os.path.join").unwrap();
        assert_eq!((t, a.last().unwrap().as_str()), ("pydoc", "os.path.join"));
        assert!(doc_fallback_argv(detect("a.go").unwrap(), "Println", "").is_none());
        assert!(doc_fallback_argv(detect("a.go").unwrap(), "Println", "fmt.Println").is_some());
        assert!(doc_fallback_argv(detect("a.rs").unwrap(), "x", "").is_none());
    }
}
