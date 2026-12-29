//! Leitura incremental de um registro que só cresce. Arquivos enormes: só o começo e o fim.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

pub const HEAD: u64 = 512 * 1024;
pub const LAST: u64 = 6 * 1024 * 1024;
/// Final lido das conversas que não estão mais em uso.
pub const OLD: u64 = 1024 * 1024;
/// Linha maior que isso é ignorada (sem ser guardada inteira).
pub const MAX_LINE: usize = 4 * 1024 * 1024;

pub struct Tail { path: PathBuf, last: u64, pos: u64, line: Vec<u8>, skipping: bool, started: bool }

impl Tail {
    pub fn new(path: PathBuf, last: u64) -> Tail { Tail { path, last, pos: 0, line: Vec::new(), skipping: false, started: false } }

    /// O arquivo ficou menor do que o ponto já lido (foi trocado): é preciso recomeçar.
    pub fn shrunk(&self) -> bool { std::fs::metadata(&self.path).is_ok_and(|m| m.len() < self.pos) }

    /// Entrega as linhas completas novas.
    pub fn poll(&mut self, each: &mut dyn FnMut(&str)) -> io::Result<()> {
        let mut f = File::open(&self.path)?;
        let len = f.metadata()?.len();
        if len <= self.pos { return Ok(()); }
        if !self.started && len > HEAD + self.last {
            self.read(&mut f, HEAD, each)?;
            self.jump(len - self.last);
        } else if len - self.pos > HEAD + self.last { self.jump(len - self.last); }
        self.started = true;
        self.read(&mut f, len - self.pos, each)
    }

    /// Pula para `pos`, provavelmente no meio de uma linha: ela é descartada.
    fn jump(&mut self, pos: u64) { self.pos = pos; self.line.clear(); self.skipping = true; }

    fn read(&mut self, f: &mut File, amount: u64, each: &mut dyn FnMut(&str)) -> io::Result<()> {
        f.seek(SeekFrom::Start(self.pos))?;
        let mut left = amount;
        let mut buf = vec![0u8; 64 * 1024];
        while left > 0 {
            let want = buf.len().min(left as usize);
            let n = f.read(&mut buf[..want])?;
            if n == 0 { break; }
            self.pos += n as u64;
            left -= n as u64;
            let mut rest = &buf[..n];
            while let Some(i) = rest.iter().position(|b| *b == b'\n') {
                self.push(&rest[..i]);
                if !self.skipping { if let Ok(s) = std::str::from_utf8(&self.line) { each(s); } }
                self.line.clear();
                self.skipping = false;
                rest = &rest[i + 1..];
            }
            self.push(rest);
        }
        Ok(())
    }

    fn push(&mut self, part: &[u8]) {
        if self.skipping { return; }
        if self.line.len() + part.len() > MAX_LINE { self.line = Vec::new(); self.skipping = true; } else { self.line.extend_from_slice(part); }
    }
}
