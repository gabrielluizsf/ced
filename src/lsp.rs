//! Cliente LSP mínimo: JSON-RPC sobre stdio, em threads. A UI recebe `LspEvent`s por um canal.
use serde_json::{json, Value};
use crate::lsp_report::{client_reply, Busy, Tail};
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub enum Event {
    Ready,
    Diagnostics { uri: String, diags: Vec<Value> },
    Reply { id: u64, result: Result<Value, String> },
    /// 1=erro 2=aviso 3=info
    Message { kind: i64, text: String },
    Exited,
}

#[derive(Debug)]
pub struct LspEvent { pub server: u64, pub ev: Event }

pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Lsp {
    pub name: String,
    child: Child,
    stdin: Arc<Mutex<Box<dyn Write + Send>>>,
    next_id: AtomicU64,
    ready: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    errors: Arc<Mutex<Tail>>,
    busy: Arc<Mutex<Busy>>,
}

// ---------- enquadramento ----------
/// Tudo o que vem do servidor tem tamanho limitado.
const MAX_HEADER: u64 = 8 << 10;
const MAX_FRAME: usize = 64 << 20;

pub fn encode(msg: &Value) -> Vec<u8> {
    let body = msg.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Lê uma mensagem. `Ok(None)` = fim do fluxo.
pub fn read_frame<R: BufRead>(r: &mut R) -> io::Result<Option<Value>> {
    let mut len: Option<usize> = None;
    let mut seen_header = false;
    loop {
        let mut line = String::new();
        if io::Read::take(&mut *r, MAX_HEADER).read_line(&mut line)? == 0 { return Ok(None); }
        if line.len() as u64 >= MAX_HEADER { return Err(io::Error::new(io::ErrorKind::InvalidData, "header too large")); }
        let l = line.trim_end();
        if l.is_empty() {
            if len.is_some() { break; }
            if seen_header { return Err(io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length")); }
            continue; // CRLF solto entre mensagens
        }
        seen_header = true;
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") { len = v.trim().parse().ok(); }
        }
    }
    let n = len.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
    if n > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large")); }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn write_msg(w: &Mutex<Box<dyn Write + Send>>, msg: &Value) {
    if let Ok(mut g) = w.lock() { let _ = g.write_all(&encode(msg)); let _ = g.flush(); }
}

// ---------- URIs e posições ----------
/// Caminho -> URI `file://`. No Windows: `C:\a b\c.rs` -> `file:///C:/a%20b/c.rs`.
pub fn path_to_uri(path: &str) -> String { path_to_uri_for(cfg!(windows), path) }

pub fn path_to_uri_for(windows: bool, path: &str) -> String {
    let p = if windows { path.replace('\\', "/") } else { path.to_string() };
    let mut s = String::from("file://");
    if windows && !p.starts_with('/') { s.push('/'); }
    for b in p.bytes() {
        // ':' fica literal só no "C:" do início
        let drive_colon = windows && b == b':' && s.len() == "file:///".len() + 1;
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) || drive_colon { s.push(b as char); } else { s.push_str(&format!("%{b:02X}")); }
    }
    s
}

pub fn uri_to_path(uri: &str) -> Option<String> { uri_to_path_for(cfg!(windows), uri) }

pub fn uri_to_path_for(windows: bool, uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    let mut p = String::from_utf8(out).ok()?;
    if windows {
        // "/C:/a/b" -> "C:\a\b"; "//servidor/x" fica como UNC
        let bytes = p.as_bytes();
        if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' && bytes[1].is_ascii_alphabetic() { p.remove(0); }
        p = p.replace('/', "\\");
    }
    Some(p)
}

/// Coluna em caracteres -> coluna LSP (UTF-16) dentro da linha.
pub fn utf16_col(line: &str, char_col: usize) -> usize { line.chars().take(char_col).map(char::len_utf16).sum() }

/// Coluna LSP (UTF-16) -> coluna em caracteres.
pub fn char_col(line: &str, utf16: usize) -> usize {
    let mut acc = 0;
    for (i, c) in line.chars().enumerate() {
        if acc >= utf16 { return i; }
        acc += c.len_utf16();
    }
    line.chars().count()
}

// ---------- conteúdo ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Diag { pub l1: usize, pub c1: usize, pub l2: usize, pub c2: usize, pub sev: i64, pub msg: String, pub src: String, pub code: String }

pub fn parse_diag(v: &Value) -> Option<Diag> {
    let r = v.get("range")?;
    let g = |p: &str, k: &str| r.get(p)?.get(k)?.as_u64().map(|x| x as usize);
    Some(Diag {
        l1: g("start", "line")?, c1: g("start", "character")?, l2: g("end", "line")?, c2: g("end", "character")?,
        sev: v.get("severity").and_then(Value::as_i64).unwrap_or(1),
        msg: v.get("message").and_then(Value::as_str).unwrap_or("").to_string(),
        src: v.get("source").and_then(Value::as_str).unwrap_or("").to_string(),
        code: match v.get("code") { Some(Value::String(s)) => s.clone(), Some(Value::Number(n)) => n.to_string(), _ => String::new() },
    })
}

fn marked(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            let val = o.get("value").and_then(Value::as_str).unwrap_or("");
            match o.get("language").and_then(Value::as_str) {
                Some(l) => format!("```{l}\n{val}\n```"),
                None => val.to_string(),
            }
        }
        _ => String::new(),
    }
}

/// `contents` do hover (string | MarkedString | MarkupContent | lista) -> markdown.
pub fn hover_markdown(result: &Value) -> String {
    let c = result.get("contents").unwrap_or(result);
    match c {
        Value::Array(a) => a.iter().map(marked).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n\n---\n\n"),
        other => marked(other),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompItem { pub label: String, pub insert: String, pub detail: String, pub kind: i64 }

pub fn parse_completion(result: &Value) -> Vec<CompItem> {
    let arr = match result { Value::Array(a) => a.as_slice(), Value::Object(o) => o.get("items").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), _ => &[] };
    let mut v: Vec<(String, CompItem)> = arr.iter().filter_map(|i| {
        let label = i.get("label")?.as_str()?.to_string();
        let insert = i.get("insertText").and_then(Value::as_str)
            .or_else(|| i.get("textEdit").and_then(|t| t.get("newText")).and_then(Value::as_str))
            .unwrap_or(&label).to_string();
        let sort = i.get("sortText").and_then(Value::as_str).unwrap_or(&label).to_string();
        Some((sort, CompItem { label, insert, detail: i.get("detail").and_then(Value::as_str).unwrap_or("").to_string(), kind: i.get("kind").and_then(Value::as_i64).unwrap_or(0) }))
    }).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().map(|x| x.1).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target { pub path: String, pub line: usize, /// UTF-16
    pub col: usize }

/// Location | Location[] | LocationLink[] -> alvos.
pub fn parse_targets(result: &Value) -> Vec<Target> {
    let one = |v: &Value| -> Option<Target> {
        let uri = v.get("uri").or_else(|| v.get("targetUri"))?.as_str()?;
        let r = v.get("range").or_else(|| v.get("targetSelectionRange")).or_else(|| v.get("targetRange"))?;
        // o que não é file:// segue como URI: o App decide se sabe abrir
        Some(Target { path: uri_to_path(uri).unwrap_or_else(|| uri.to_string()), line: r.get("start")?.get("line")?.as_u64()? as usize, col: r.get("start")?.get("character")?.as_u64()? as usize })
    };
    match result {
        Value::Array(a) => a.iter().filter_map(one).collect(),
        Value::Object(_) => one(result).into_iter().collect(),
        _ => vec![],
    }
}

// ---------- processo ----------
impl Lsp {
    /// Inicia uma linha de comando pelo shell (usado pelos testes com servidores falsos).
    #[cfg(test)]
    pub fn new(cmd: &str, root: &str, server: u64, tx: Sender<LspEvent>, wake: Wake) -> io::Result<Lsp> {
        let c = if cfg!(windows) { let mut c = Command::new("cmd"); c.arg("/C").arg(cmd); c }
                else { let mut c = Command::new("sh"); c.arg("-c").arg(format!("exec {cmd}")); c };
        let name = crate::platform::file_name(cmd.split_whitespace().next().unwrap_or(cmd));
        Lsp::spawn(c, name, Value::Null, root, server, tx, wake)
    }

    /// Inicia o executável já resolvido, com a raiz do projeto como diretório de trabalho.
    pub fn launch(l: &crate::lsp_launch::Launch, root: &str, server: u64, tx: Sender<LspEvent>, wake: Wake) -> io::Result<Lsp> {
        let mut c = Command::new(&l.program);
        c.args(&l.args).envs(l.env.iter().map(|(k, v)| (k, v)));
        let name = crate::platform::file_name(&l.program.to_string_lossy());
        Lsp::spawn(c, name, l.options.clone(), root, server, tx, wake)
    }

    fn spawn(mut c: Command, name: String, options: Value, root: &str, server: u64, tx: Sender<LspEvent>, wake: Wake) -> io::Result<Lsp> {
        crate::platform::quiet(&mut c);
        let mut child = c.current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stdin: Box<dyn Write + Send> = Box::new(child.stdin.take().ok_or_else(|| io::Error::other("no stdin"))?);
        let stdout = child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?;
        let (errors, errors_done) = Tail::follow(child.stderr.take().ok_or_else(|| io::Error::other("no stderr"))?);
        let l = Lsp { name, child, stdin: Arc::new(Mutex::new(stdin)), next_id: AtomicU64::new(2),
                      ready: Arc::new(AtomicBool::new(false)), failed: Arc::new(AtomicBool::new(false)), errors, busy: Default::default() };
        let (busy, tail) = (l.busy.clone(), l.errors.clone());
        let (w, ready, failed) = (l.stdin.clone(), l.ready.clone(), l.failed.clone());
        std::thread::spawn(move || {
            let send = |ev: Event| { let _ = tx.send(LspEvent { server, ev }); wake(); };
            let mut r = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_frame(&mut r) {
                let method = msg.get("method").and_then(Value::as_str).map(str::to_string);
                let id = msg.get("id").cloned();
                match (method, id) {
                    // requisição do servidor para o cliente: nada do que ele pede é executado
                    (Some(m), Some(id)) => write_msg(&w, &json!({"jsonrpc":"2.0","id":id,"result":client_reply(&m, &msg["params"])})),
                    (Some(m), None) => match m.as_str() {
                        "$/progress" | "experimental/serverStatus" | "language/status" => {
                            if let Ok(mut b) = busy.lock() { b.note(&m, &msg["params"]); }
                        }
                        "textDocument/publishDiagnostics" => {
                            let p = &msg["params"];
                            let uri = p["uri"].as_str().unwrap_or("").to_string();
                            let diags = p["diagnostics"].as_array().cloned().unwrap_or_default();
                            send(Event::Diagnostics { uri, diags });
                        }
                        "window/showMessage" => {
                            let p = &msg["params"];
                            send(Event::Message { kind: p["type"].as_i64().unwrap_or(3), text: p["message"].as_str().unwrap_or("").to_string() });
                        }
                        _ => {}
                    },
                    (None, Some(id)) => {
                        let Some(idn) = id.as_u64() else { continue };
                        let res = match msg.get("error") {
                            Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or_else(|| crate::i18n::tr("server error")).to_string()),
                            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        if idn == 1 {
                            match res {
                                Ok(_) => {
                                    write_msg(&w, &json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
                                    ready.store(true, Ordering::SeqCst);
                                    send(Event::Ready);
                                }
                                // sem initialize o servidor não serve: encerra e explica, como se tivesse caído
                                Err(e) => { failed.store(true, Ordering::SeqCst); if let Ok(mut t) = tail.lock() { t.push(format!("\n{e}\n").as_bytes()); } break; }
                            }
                        } else {
                            send(Event::Reply { id: idn, result: res });
                        }
                    }
                    _ => {}
                }
            }
            // o motivo costuma chegar no stderr logo antes: espera um pouco por ele
            let _ = errors_done.recv_timeout(std::time::Duration::from_millis(500));
            send(Event::Exited);
        });
        let root_uri = path_to_uri(root);
        write_msg(&l.stdin, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "initializationOptions": options,
            "processId": std::process::id(), "rootUri": root_uri,
            "workspaceFolders": [{"uri": root_uri, "name": crate::platform::file_name(root)}],
            "clientInfo": {"name": "ced"},
            "capabilities": {
                "textDocument": {
                    "synchronization": {"didSave": false, "dynamicRegistration": false},
                    "publishDiagnostics": {"relatedInformation": false},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "completion": {"completionItem": {"snippetSupport": false, "documentationFormat": ["markdown", "plaintext"]}},
                    "definition": {"linkSupport": true},
                    "documentLink": {}
                },
                "window": {"workDoneProgress": true},
                "experimental": {"serverStatusNotification": true},
                "workspace": {"workspaceFolders": true, "configuration": false}
            }}}));
        Ok(l)
    }

    pub fn is_ready(&self) -> bool { self.ready.load(Ordering::SeqCst) }
    #[allow(dead_code)]
    /// `initialize` devolveu erro: o servidor não responde pedidos.
    #[allow(dead_code)]
    pub fn has_failed(&self) -> bool { self.failed.load(Ordering::SeqCst) }

    /// O servidor avisou que ainda está carregando ou indexando.
    pub fn is_busy(&self) -> bool { self.busy.lock().is_ok_and(|b| b.is_busy()) }

    /// Últimas linhas do stderr (limitadas), para explicar por que o servidor parou.
    pub fn stderr_tail(&self) -> String { self.errors.lock().map(|t| t.text()).unwrap_or_default() }

    fn notify(&self, method: &str, params: Value) {
        write_msg(&self.stdin, &json!({"jsonrpc":"2.0","method":method,"params":params}));
    }

    pub fn did_open(&self, uri: &str, lang_id: &str, version: i64, text: &str) {
        self.notify("textDocument/didOpen", json!({"textDocument":{"uri":uri,"languageId":lang_id,"version":version,"text":text}}));
    }
    pub fn did_change(&self, uri: &str, version: i64, text: &str) {
        self.notify("textDocument/didChange", json!({"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}));
    }
    pub fn did_close(&self, uri: &str) { self.notify("textDocument/didClose", json!({"textDocument":{"uri":uri}})); }

    /// Pedido com posição (hover, completion, definition…). Devolve o id da resposta (`Event::Reply`).
    pub fn request_pos(&self, method: &str, uri: &str, line: usize, utf16: usize) -> u64 {
        self.request(method, json!({"textDocument":{"uri":uri},"position":{"line":line,"character":utf16}}))
    }

    pub fn request(&self, method: &str, params: Value) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        write_msg(&self.stdin, &json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        id
    }
}

impl Drop for Lsp {
    fn drop(&mut self) {
        write_msg(&self.stdin, &json!({"jsonrpc":"2.0","id":u64::MAX,"method":"shutdown"}));
        self.notify("exit", Value::Null);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn frames_roundtrip_and_partial() {
        let a = json!({"id": 1, "r": "ção"});
        let mut bytes = encode(&a);
        bytes.extend(encode(&json!({"b": 2})));
        let mut c = Cursor::new(bytes);
        assert_eq!(read_frame(&mut c).unwrap().unwrap(), a);
        assert_eq!(read_frame(&mut c).unwrap().unwrap(), json!({"b": 2}));
        assert!(read_frame(&mut c).unwrap().is_none());
        let mut bad = Cursor::new(b"X: 1\r\n\r\n{}".to_vec());
        assert!(read_frame(&mut bad).is_err());
        let mut cut = Cursor::new(b"Content-Length: 50\r\n\r\n{}".to_vec());
        assert!(read_frame(&mut cut).is_err());
    }

    #[test]
    fn uris_unix() {
        assert_eq!(path_to_uri_for(false, "/a b/ç.rs"), "file:///a%20b/%C3%A7.rs");
        assert_eq!(uri_to_path_for(false, "file:///a%20b/%C3%A7.rs").unwrap(), "/a b/ç.rs");
        assert_eq!(uri_to_path_for(false, "file:///x/100%"), Some("/x/100%".into()));
        assert!(uri_to_path_for(false, "http://x").is_none());
        let p = "/tmp/pro jeto/é#?.c";
        assert_eq!(uri_to_path_for(false, &path_to_uri_for(false, p)).unwrap(), p);
    }

    #[test]
    fn uris_windows() {
        assert_eq!(path_to_uri_for(true, r"C:\Users\Ana\Meu Projeto\ç.rs"), "file:///C:/Users/Ana/Meu%20Projeto/%C3%A7.rs");
        assert_eq!(uri_to_path_for(true, "file:///C:/Users/Ana/Meu%20Projeto/%C3%A7.rs").unwrap(), r"C:\Users\Ana\Meu Projeto\ç.rs");
        // o servidor pode mandar a letra do drive em minúscula e ':' escapado (%3A)
        assert_eq!(uri_to_path_for(true, "file:///c%3A/dev/x.c").unwrap(), r"c:\dev\x.c");
        let p = r"D:\a b\c#d.c";
        assert_eq!(uri_to_path_for(true, &path_to_uri_for(true, p)).unwrap(), p);
    }

    #[test]
    fn columns_utf16() {
        let l = "a😀b";
        assert_eq!(utf16_col(l, 2), 3);
        assert_eq!(utf16_col(l, 3), 4);
        assert_eq!(char_col(l, 3), 2);
        assert_eq!(char_col(l, 4), 3);
        assert_eq!(char_col(l, 99), 3);
        assert_eq!(char_col("ação", 2), 2);
    }

    #[test]
    fn parses_diagnostics() {
        let d = parse_diag(&json!({"range":{"start":{"line":1,"character":2},"end":{"line":1,"character":5}},"severity":2,"message":"m","source":"s","code":7})).unwrap();
        assert_eq!((d.l1, d.c1, d.l2, d.c2, d.sev, d.code.as_str()), (1, 2, 1, 5, 2, "7"));
        assert!(parse_diag(&json!({"message":"sem range"})).is_none());
        let d = parse_diag(&json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"code":"E0308"})).unwrap();
        assert_eq!((d.sev, d.code.as_str()), (1, "E0308"));
    }

    #[test]
    fn hover_shapes() {
        assert_eq!(hover_markdown(&json!({"contents":"texto"})), "texto");
        assert_eq!(hover_markdown(&json!({"contents":{"kind":"markdown","value":"**x**"}})), "**x**");
        assert_eq!(hover_markdown(&json!({"contents":{"language":"c","value":"int a"}})), "```c\nint a\n```");
        let m = hover_markdown(&json!({"contents":["a", {"language":"rust","value":"fn b()"}, ""]}));
        assert!(m.contains("a") && m.contains("```rust") && m.contains("---"));
        assert_eq!(hover_markdown(&Value::Null), "");
    }

    #[test]
    fn completion_variants_and_sorting() {
        let r = json!({"items":[{"label":"zeta","sortText":"2"},{"label":"alfa","insertText":"alfa()","detail":"fn","kind":3,"sortText":"1"},{"label":"te","textEdit":{"newText":"texto"}}]});
        let v = parse_completion(&r);
        assert_eq!(v[0], CompItem { label: "alfa".into(), insert: "alfa()".into(), detail: "fn".into(), kind: 3 });
        assert!(v.iter().any(|c| c.label == "te" && c.insert == "texto"));
        assert_eq!(parse_completion(&json!([{"label":"x"}])).len(), 1);
        assert!(parse_completion(&Value::Null).is_empty());
    }

    #[test]
    fn target_shapes() {
        let local = |p: &str| if cfg!(windows) { p.replace('/', "\\") } else { p.to_string() };
        let loc = json!({"uri":"file:///a/b.c","range":{"start":{"line":3,"character":4},"end":{"line":3,"character":9}}});
        assert_eq!(parse_targets(&loc), vec![Target { path: local("/a/b.c"), line: 3, col: 4 }]);
        let link = json!([{"targetUri":"file:///x.rs","targetRange":{"start":{"line":1,"character":0},"end":{"line":9,"character":0}},"targetSelectionRange":{"start":{"line":2,"character":7},"end":{"line":2,"character":9}}}]);
        assert_eq!(parse_targets(&link), vec![Target { path: local("/x.rs"), line: 2, col: 7 }], "prefere o selectionRange");
        assert!(parse_targets(&Value::Null).is_empty());
    }

    /// Servidor falso em Python: responde initialize, hover e publica um diagnóstico no didOpen.
    const FAKE: &str = r#"
import sys, json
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
    b = json.dumps(m).encode()
    sys.stdout.buffer.write(b'Content-Length: %d\r\n\r\n' % len(b) + b); sys.stdout.buffer.flush()
while True:
    m = read()
    if m is None: break
    meth = m.get('method')
    if meth == 'initialize':
        send({'jsonrpc':'2.0','id':m['id'],'result':{'capabilities':{}}})
    elif meth == 'textDocument/didOpen':
        uri = m['params']['textDocument']['uri']
        send({'jsonrpc':'2.0','id':99,'method':'window/workDoneProgress/create','params':{}})
        send({'jsonrpc':'2.0','method':'textDocument/publishDiagnostics','params':{'uri':uri,'diagnostics':[{'range':{'start':{'line':0,'character':0},'end':{'line':0,'character':3}},'severity':1,'message':'ruim'}]}})
    elif meth == 'textDocument/hover':
        send({'jsonrpc':'2.0','id':m['id'],'result':{'contents':{'kind':'markdown','value':'doc **fake**'}}})
    elif meth == 'exit':
        break
"#;

    fn recv(rx: &mpsc::Receiver<LspEvent>) -> Event { rx.recv_timeout(Duration::from_secs(10)).expect("evento do LSP").ev }

    #[test]
    fn talks_to_a_fake_server() {
        let py = if cfg!(windows) { "python" } else { "python3" };
        if Command::new(py).arg("--version").output().is_err() { eprintln!("{py} ausente: pulando"); return; }
        let dir = std::env::temp_dir().join(format!("ced-lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake.py");
        std::fs::write(&script, FAKE).unwrap();
        let (tx, rx) = mpsc::channel();
        // direto, sem shell, como o Ced inicia os servidores de verdade
        let launch = crate::lsp_launch::Launch { program: py.into(), args: vec![script.to_string_lossy().into_owned()], env: vec![], options: Value::Null };
        let lsp = Lsp::launch(&launch, dir.to_str().unwrap(), 7, tx, Arc::new(|| {})).unwrap();
        assert_eq!(lsp.name, py);
        assert!(matches!(recv(&rx), Event::Ready));
        assert!(lsp.is_ready() && !lsp.has_failed());
        lsp.did_open("file:///t.c", "c", 1, "int x;");
        match recv(&rx) {
            Event::Diagnostics { uri, diags } => {
                assert_eq!(uri, "file:///t.c");
                assert_eq!(parse_diag(&diags[0]).unwrap().msg, "ruim");
            }
            e => panic!("esperava diagnóstico, veio {e:?}"),
        }
        let id = lsp.request_pos("textDocument/hover", "file:///t.c", 0, 1);
        match recv(&rx) {
            Event::Reply { id: rid, result } => { assert_eq!(rid, id); assert_eq!(hover_markdown(&result.unwrap()), "doc **fake**"); }
            e => panic!("esperava resposta, veio {e:?}"),
        }
        drop(lsp);
        assert!(matches!(recv(&rx), Event::Exited));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn oversized_frames_are_rejected() {
        let mut huge = Cursor::new(b"Content-Length: 99999999999\r\n\r\n{}".to_vec());
        assert!(read_frame(&mut huge).is_err());
        let mut endless = Cursor::new(vec![b'x'; 1 << 20]);
        assert!(read_frame(&mut endless).is_err());
    }

    /// Um servidor que morre leva o motivo junto.
    #[cfg(unix)]
    #[test]
    fn exit_keeps_the_stderr_tail() {
        let (tx, rx) = mpsc::channel();
        let l = Lsp::new("sh -c 'echo motivo da morte >&2; exit 1'", std::env::temp_dir().to_str().unwrap(), 1, tx, Arc::new(|| {})).unwrap();
        assert!(matches!(recv(&rx), Event::Exited));
        assert_eq!(l.stderr_tail(), "motivo da morte");
    }

    #[test]
    fn missing_server_exits() {
        let (tx, rx) = mpsc::channel();
        let l = Lsp::new("ced-servidor-que-nao-existe-xyz", std::env::temp_dir().to_str().unwrap(), 1, tx, Arc::new(|| {})).unwrap();
        assert!(matches!(recv(&rx), Event::Exited));
        assert!(!l.is_ready());
    }
}
