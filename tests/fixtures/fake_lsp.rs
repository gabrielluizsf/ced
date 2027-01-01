//! Servidor de linguagem falso dos testes (`src/lsp_state_tests.rs`), compilado só com a biblioteca padrão.
//! Modos: slow (demora a iniciar), busy (vazio enquanto carrega), error, needchange, links (definição vazia, há
//! documentLink), jdt (classe dentro de um .jar), ghost (alvo que não existe), noinit (não inicia), plain (a própria posição),
//! hello (um pedido e um diagnóstico ao abrir o arquivo, e uma resposta para o mouse parado).
use std::io::{BufRead, Read, Write};

/// O valor logo depois de `"key":`, que nestas mensagens é um número ou um texto sem escapes.
fn value<'a>(m: &'a str, key: &str) -> Option<&'a str> {
    let v = m.split_once(&format!("\"{key}\":"))?.1.trim_start();
    Some(match v.strip_prefix('"') { Some(s) => s.split('"').next()?, None => v.split([',', '}']).next()? })
}

fn read(i: &mut impl BufRead) -> Option<String> {
    let mut len = 0;
    loop {
        let mut l = String::new();
        if i.read_line(&mut l).ok()? == 0 { return None; }
        let l = l.trim();
        if l.is_empty() { break; }
        if let Some((k, v)) = l.split_once(':') { if k.eq_ignore_ascii_case("content-length") { len = v.trim().parse().ok()?; } }
    }
    let mut b = vec![0; len];
    i.read_exact(&mut b).ok()?;
    String::from_utf8(b).ok()
}

fn send(body: &str) {
    let m = format!("{{\"jsonrpc\":\"2.0\",{body}}}");
    let mut o = std::io::stdout().lock();
    let _ = write!(o, "Content-Length: {}\r\n\r\n{m}", m.len()).and_then(|()| o.flush());
}

fn range(l: &str, a: &str, b: &str) -> String { format!(r#"{{"start":{{"line":{l},"character":{a}}},"end":{{"line":{l},"character":{b}}}}}"#) }

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let (mut asked, mut changed, mut uri) = (0, false, String::new());
    let mut input = std::io::stdin().lock();
    while let Some(m) = read(&mut input) {
        let id = value(&m, "id").unwrap_or("null").to_string();
        let result = |r: &str| send(&format!(r#""id":{id},"result":{r}"#));
        let error = |e: &str| send(&format!(r#""id":{id},"error":{{"code":-32603,"message":"{e}"}}"#));
        let place = |uri: &str, r: &str| result(&format!(r#"[{{"uri":"{uri}","range":{r}}}]"#));
        match value(&m, "method").unwrap_or("") {
            "initialize" => {
                if mode == "slow" { std::thread::sleep(std::time::Duration::from_millis(1500)); }
                if mode == "noinit" { error("Could not find a valid TypeScript installation"); } else { result(r#"{"capabilities":{}}"#); }
                if mode == "busy" { send(r#""method":"$/progress","params":{"token":"t","value":{"kind":"begin"}}"#); }
            }
            "textDocument/didOpen" => {
                uri = value(&m, "uri").unwrap_or("").to_string();
                if mode == "hello" {
                    send(r#""id":99,"method":"window/workDoneProgress/create","params":{}"#);
                    send(&format!(r#""method":"textDocument/publishDiagnostics","params":{{"uri":"{uri}","diagnostics":[{{"range":{},"severity":1,"message":"ruim"}}]}}"#, range("0", "0", "3")));
                }
            }
            "textDocument/hover" => result(r#"{"contents":{"kind":"markdown","value":"doc **fake**"}}"#),
            "textDocument/didChange" => changed = true,
            "textDocument/definition" => {
                asked += 1;
                let (here, line, col) = (value(&m, "uri").unwrap_or(""), value(&m, "line").unwrap_or("0"), value(&m, "character").unwrap_or("0"));
                match mode.as_str() {
                    "error" => error("boom inside server"),
                    "busy" if asked < 3 => result("[]"),
                    "links" => result("[]"),
                    "needchange" => place(here, &range(if changed { "1" } else { "0" }, "0", "0")),
                    "jdt" => place("jdt://contents/java.base/java.lang/String.class?=x", &range("1", "13", "19")),
                    "ghost" => place(if cfg!(windows) { "file:///C:/nao/existe.rs" } else { "file:///nao/existe.rs" }, &range("0", "0", "0")),
                    _ => place(here, &range(line, col, col)),
                }
            }
            "textDocument/documentLink" => {
                let dir = uri.rsplit_once('/').map_or("", |x| x.0);
                result(&format!(r#"[{{"range":{},"target":"{dir}/other.css"}}]"#, range("0", "9", "18")));
            }
            "java/classFileContents" => result(r#""package java.lang;\npublic class String {}\n""#),
            "exit" => break,
            _ => {}
        }
    }
}
