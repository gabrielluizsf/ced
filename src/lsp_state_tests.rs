//! Regressões do "ir para definição" com um servidor falso: o App de verdade, sem servidores instalados.
use crate::app::Modal;
use crate::lsp_e2e_tests::Rig;
use std::path::{Path, PathBuf};

/// Modos (palavras no 1º argumento): slow (demora a iniciar), busy (vazio enquanto carrega), error, needchange,
/// links (definição vazia, há documentLink), jdt (classe dentro de um .jar), ghost (alvo que não existe).
/// Sem modo especial, a definição é a própria posição pedida.
const FAKE: &str = r#"
import sys, json, time
mode = sys.argv[1].split(',')
def read():
    h = {}
    while True:
        l = sys.stdin.buffer.readline()
        if not l: return None
        l = l.decode().strip()
        if not l: break
        k, v = l.split(':', 1); h[k.lower()] = v.strip()
    return json.loads(sys.stdin.buffer.read(int(h['content-length'])))
def send(m):
    m['jsonrpc'] = '2.0'
    b = json.dumps(m).encode()
    sys.stdout.buffer.write(b'Content-Length: %d\r\n\r\n' % len(b) + b); sys.stdout.buffer.flush()
def rng(l, c, c2): return {'start': {'line': l, 'character': c}, 'end': {'line': l, 'character': c2}}
asked = 0; changed = False; uri = ''
while True:
    m = read()
    if m is None: break
    meth = m.get('method'); i = m.get('id')
    if meth == 'initialize':
        if 'slow' in mode: time.sleep(1.5)
        if 'noinit' in mode: send({'id': i, 'error': {'code': -32603, 'message': 'Could not find a valid TypeScript installation'}})
        else: send({'id': i, 'result': {'capabilities': {}}})
        if 'busy' in mode: send({'method': '$/progress', 'params': {'token': 't', 'value': {'kind': 'begin'}}})
    elif meth == 'textDocument/didOpen': uri = m['params']['textDocument']['uri']
    elif meth == 'textDocument/didChange': changed = True
    elif meth == 'textDocument/definition':
        asked += 1
        p = m['params']['position']
        here = {'uri': m['params']['textDocument']['uri'], 'range': rng(p['line'], p['character'], p['character'])}
        if 'error' in mode: send({'id': i, 'error': {'code': -32603, 'message': 'boom inside server'}})
        elif 'busy' in mode and asked < 3: send({'id': i, 'result': []})
        elif 'needchange' in mode: send({'id': i, 'result': [dict(here, range=rng(1 if changed else 0, 0, 0))]})
        elif 'links' in mode: send({'id': i, 'result': []})
        elif 'jdt' in mode: send({'id': i, 'result': [{'uri': 'jdt://contents/java.base/java.lang/String.class?=x', 'range': rng(1, 13, 19)}]})
        elif 'ghost' in mode: send({'id': i, 'result': [{'uri': 'file:///nao/existe.rs', 'range': rng(0, 0, 0)}]})
        else: send({'id': i, 'result': [here]})
    elif meth == 'textDocument/documentLink':
        send({'id': i, 'result': [{'range': rng(0, 9, 18), 'target': uri.rsplit('/', 1)[0] + '/other.css'}]})
    elif meth == 'java/classFileContents':
        send({'id': i, 'result': 'package java.lang;\npublic class String {}\n'})
    elif meth == 'exit': break
"#;

/// Pasta com `bin/`, o servidor falso e um arquivo aberto no App; `servers` = (pasta, programa, roteiro sh).
struct Fake { rig: Rig, dir: PathBuf, file: String }

impl Fake {
    fn new(tag: &str, file: &str, text: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("ced-fake-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        std::fs::write(dir.join("fake.py"), FAKE).unwrap();
        std::fs::write(dir.join("proj").join(file), text).unwrap();
        std::fs::write(dir.join("proj/other.css"), "a {}\n").unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut rig = Rig::new(&dir.join("proj"));
        rig.app.set_root(dir.join("proj").to_str().unwrap());
        rig.app.lsp_x.dirs = Some(vec![]);
        let file = dir.join("proj").join(file).to_string_lossy().into_owned();
        Fake { rig, dir, file }
    }

    /// Instala `prog` na pasta `bin` (que entra na busca): `mode` roda o servidor falso, `Err` morre com a mensagem.
    fn server(&mut self, bin: &str, prog: &str, mode: Result<&str, &str>) {
        use std::os::unix::fs::PermissionsExt;
        let d = self.dir.join(bin);
        std::fs::create_dir_all(&d).unwrap();
        let body = match mode {
            Ok(m) => format!("exec python3 '{}' {m}", self.dir.join("fake.py").display()),
            Err(msg) => format!("echo '{msg}' >&2\nexit 1"),
        };
        let p = d.join(prog);
        std::fs::write(&p, format!("#!/bin/sh\nPATH=\"$PATH:/usr/bin:/bin\"\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dirs = self.rig.app.lsp_x.dirs.get_or_insert_with(Vec::new);
        if !dirs.contains(&d) { dirs.push(d); }
    }

    fn open(&mut self) -> usize { self.rig.app.open_doc(&self.file).unwrap() }

    /// Ctrl+clique em (linha, coluna) e espera o resultado.
    fn click(&mut self, line: usize, col: usize, right: bool, done: impl Fn(&crate::app::App) -> bool) -> bool {
        self.rig.click(&self.file.clone(), line, col, right);
        self.rig.pump(15.0, |a| done(a))
    }

    fn cursor(&self) -> (String, (usize, usize)) { let d = &self.rig.app.docs[self.rig.app.active]; (d.name(), d.cursor) }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.rig.app.servers.clear();
        let _ = std::fs::remove_dir_all(Path::new(&self.dir));
    }
}

const RS: &str = "fn main() {\n    let é = \"😀\"; abc();\n}\n";

#[test]
fn ctrl_click_asks_for_the_character_under_the_pointer() {
    let mut f = Fake::new("under", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("plain"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    // o 'c' de "abc" é a coluna 19 em caracteres (há acento e emoji antes: em UTF-16 é 20)
    let col = RS.split('\n').nth(1).unwrap().chars().position(|c| c == 'c').unwrap();
    assert!(f.click(1, col, true, |a| a.docs[a.active].cursor == (1, col)), "{:?} {}", f.cursor(), f.rig.app.status);
    f.rig.pump(0.3, |_| false);
    assert_eq!(f.cursor().1, (1, col), "a metade direita da última letra ainda é a palavra");
}

#[test]
fn request_made_before_the_server_is_ready_is_sent_later() {
    let mut f = Fake::new("slow", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("slow"));
    f.open();
    assert!(f.click(1, 4, false, |a| !a.lsp_x.busy() && a.docs[0].cursor == (1, 4)), "{}", f.rig.app.status);
}

#[test]
fn empty_answer_while_loading_is_retried() {
    let mut f = Fake::new("busy", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("busy"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    f.rig.click(&f.file.clone(), 1, 4, false);
    assert!(f.rig.pump(15.0, |a| !a.lsp_x.busy()));
    assert_eq!(f.cursor().1, (1, 4), "{}", f.rig.app.status);
    assert!(!f.rig.app.status.contains("not found"), "{}", f.rig.app.status);
}

#[test]
fn server_error_reply_is_shown() {
    let mut f = Fake::new("error", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("error"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    assert!(f.click(1, 4, false, |a| a.status.contains("boom inside server")), "{}", f.rig.app.status);
}

#[test]
fn typed_text_reaches_the_server_before_the_definition_request() {
    let mut f = Fake::new("change", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("needchange"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    f.rig.app.docs[i].text.push_str("// x\n");
    f.rig.app.docs[i].touch();
    f.rig.app.definition_at((0, 0));
    assert!(f.rig.pump(10.0, |a| !a.lsp_x.busy()));
    assert_eq!(f.cursor().1 .0, 1, "o servidor viu a edição antes do pedido");
}

#[test]
fn broken_proxy_is_skipped_for_the_next_one() {
    let mut f = Fake::new("proxy", "a.rs", RS);
    f.server("cargo", "rust-analyzer", Err("error: Unknown binary rust-analyzer in official toolchain"));
    f.server("local", "rust-analyzer", Ok("plain"));
    let i = f.open();
    assert!(f.rig.pump(15.0, |a| a.docs[i].opened), "{}", f.rig.app.status);
    assert!(f.rig.app.modal.is_none());
}

#[test]
fn startup_failure_is_explained_and_can_be_retried() {
    let mut f = Fake::new("dead", "a.rs", RS);
    f.server("cargo", "rust-analyzer", Err("error: Unknown binary rust-analyzer"));
    f.open();
    assert!(f.rig.pump(15.0, |a| a.modal.is_some()));
    let Some(Modal::Confirm { msg, .. }) = &f.rig.app.modal else { panic!("esperava a oferta de instalar") };
    assert!(msg.contains("Unknown binary") && msg.contains("Install"), "{msg}");
    // o usuário instalou o componente: o próximo Ctrl+clique abre o servidor de novo
    f.rig.app.modal = None;
    f.server("cargo", "rust-analyzer", Ok("plain"));
    assert!(f.click(1, 4, false, |a| !a.lsp_x.busy() && a.docs[0].opened && a.docs[0].cursor == (1, 4)), "{}", f.rig.app.status);
}

#[test]
fn missing_server_offers_to_install() {
    let mut f = Fake::new("missing", "a.go", "package main\n");
    f.open();
    let Some(Modal::Confirm { msg, .. }) = &f.rig.app.modal else { panic!("sem oferta") };
    assert!(msg.contains("gopls"), "{msg}");
}

#[test]
fn css_import_uses_the_document_link() {
    let mut f = Fake::new("links", "a.css", "@import \"other.css\";\n");
    f.server("bin", "vscode-css-language-server", Ok("links"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    assert!(f.click(0, 12, false, |a| a.docs[a.active].name() == "other.css"), "{}", f.rig.app.status);
}

#[test]
fn class_inside_a_jar_opens_read_only() {
    let mut f = Fake::new("jdt", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("jdt"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    assert!(f.click(1, 4, false, |a| a.docs[a.active].name() == "String.java"), "{}", f.rig.app.status);
    f.rig.pump(0.3, |_| false);
    let d = &f.rig.app.docs[f.rig.app.active];
    assert_eq!(d.cursor, (1, 13));
    assert!(std::fs::metadata(&d.path).unwrap().permissions().readonly() && d.server.is_none());
    let _ = std::fs::remove_dir_all(crate::lsp_state::virtual_dir());
}

#[test]
fn targets_that_do_not_exist_are_not_opened() {
    let mut f = Fake::new("ghost", "a.rs", RS);
    f.server("bin", "rust-analyzer", Ok("ghost"));
    let i = f.open();
    assert!(f.rig.pump(10.0, |a| a.docs[i].opened));
    assert!(f.click(1, 4, false, |a| a.status.contains("not a file")), "{}", f.rig.app.status);
    assert_eq!(f.rig.app.docs.len(), 1);
}

#[test]
fn initialize_error_is_a_startup_failure() {
    let mut f = Fake::new("init", "a.ts", "const a = 1;\n");
    f.server("bin", "typescript-language-server", Ok("noinit"));
    f.open();
    assert!(f.rig.pump(15.0, |a| a.modal.is_some()), "{}", f.rig.app.status);
    let Some(Modal::Confirm { msg, .. }) = &f.rig.app.modal else { panic!("esperava a oferta de instalar") };
    assert!(msg.contains("valid TypeScript"), "{msg}");
    assert!(f.rig.app.servers.is_empty());
}
