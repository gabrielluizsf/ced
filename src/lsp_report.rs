//! O que o servidor conta sobre si: stderr, progresso e os pedidos que faz ao editor.
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

const LINES: usize = 12;
const WIDTH: usize = 240;

/// As últimas linhas do stderr, em memória limitada mesmo sem quebras de linha.
#[derive(Default)]
pub struct Tail { lines: VecDeque<String>, cur: Vec<u8> }

impl Tail {
    pub fn push(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == b'\n' { self.flush(); }
            else if self.cur.len() < WIDTH { self.cur.push(b); }
        }
    }

    fn flush(&mut self) {
        let line: String = String::from_utf8_lossy(&self.cur).chars().filter(|c| !c.is_control()).collect();
        self.cur.clear();
        if line.trim().is_empty() { return; }
        if self.lines.len() == LINES { self.lines.pop_front(); }
        self.lines.push_back(line);
    }

    pub fn text(&self) -> String {
        let last: String = String::from_utf8_lossy(&self.cur).chars().filter(|c| !c.is_control()).collect();
        self.lines.iter().cloned().chain(Some(last).filter(|l| !l.trim().is_empty())).collect::<Vec<_>>().join("\n")
    }

    /// Lê `from` numa thread; o canal avisa quando o fluxo acaba.
    pub fn follow(mut from: impl Read + Send + 'static) -> (Arc<Mutex<Tail>>, Receiver<()>) {
        let tail = Arc::new(Mutex::new(Tail::default()));
        let (t, (tx, rx)) = (tail.clone(), channel());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = from.read(&mut buf) {
                if n == 0 { break; }
                if let Ok(mut t) = t.lock() { t.push(&buf[..n]); }
            }
            let _ = tx.send(());
        });
        (tail, rx)
    }
}

/// Progresso ($/progress), rust-analyzer (serverStatus) e jdtls (language/status).
#[derive(Default)]
pub struct Busy { tokens: HashSet<String>, not_quiescent: bool, java_starting: bool }

impl Busy {
    pub fn note(&mut self, method: &str, p: &Value) {
        match method {
            "$/progress" => {
                let token = p["token"].to_string();
                match p["value"]["kind"].as_str() {
                    Some("begin") if self.tokens.len() < 256 => { self.tokens.insert(token); }
                    Some("end") => { self.tokens.remove(&token); }
                    _ => {}
                }
            }
            "experimental/serverStatus" => self.not_quiescent = p["quiescent"].as_bool() == Some(false),
            "language/status" => match p["type"].as_str() {
                Some("Starting") => self.java_starting = true,
                Some("Started" | "ServiceReady" | "Error") => self.java_starting = false,
                _ => {}
            },
            _ => {}
        }
    }

    pub fn is_busy(&self) -> bool { !self.tokens.is_empty() || self.not_quiescent || self.java_starting }
}

/// Resposta aos pedidos do servidor. Nada é executado nem alterado a pedido dele.
pub fn client_reply(method: &str, params: &Value) -> Value {
    match method {
        // um item de resposta para cada item pedido
        "workspace/configuration" => Value::Array(vec![Value::Null; params["items"].as_array().map_or(0, |i| i.len().min(1000))]),
        "workspace/applyEdit" => json!({"applied": false}),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stderr_is_bounded() {
        let mut t = Tail::default();
        t.push(&vec![b'x'; 1 << 20]);
        t.push(b"\n");
        for i in 0..100 { t.push(format!("linha {i}\n").as_bytes()); }
        t.push(b"sem fim\x1b[31m");
        let s = t.text();
        assert!(s.len() < 4000 && s.ends_with("sem fim[31m") && s.contains("linha 99") && !s.contains("linha 1\n"), "{s}");
    }

    #[test]
    fn busy_until_every_task_ends() {
        let mut b = Busy::default();
        b.note("$/progress", &json!({"token": 1, "value": {"kind": "begin"}}));
        b.note("experimental/serverStatus", &json!({"quiescent": false}));
        b.note("$/progress", &json!({"token": 1, "value": {"kind": "end"}}));
        assert!(b.is_busy());
        b.note("experimental/serverStatus", &json!({"quiescent": true}));
        assert!(!b.is_busy());
        b.note("language/status", &json!({"type": "Starting"}));
        assert!(b.is_busy());
        b.note("language/status", &json!({"type": "ServiceReady"}));
        assert!(!b.is_busy());
    }

    #[test]
    fn answers_server_requests() {
        assert_eq!(client_reply("workspace/configuration", &json!({"items": [{}, {}]})), json!([null, null]));
        assert_eq!(client_reply("workspace/applyEdit", &json!({})), json!({"applied": false}));
        assert_eq!(client_reply("window/workDoneProgress/create", &json!({})), Value::Null);
    }
}
