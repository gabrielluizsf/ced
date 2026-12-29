//! Texto do documento com o começo de cada linha sempre em dia.
use super::At;
use std::collections::VecDeque;
use std::ops::{Deref, Range};
use std::sync::atomic::{AtomicU64, Ordering};

/// Mudanças lembradas. Quem ficou mais para trás que isto recomeça do zero.
const LOG: usize = 1024;
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
struct Change { at: usize, new: usize, len: usize }

pub struct Buffer {
    text: String,
    starts: Vec<usize>,
    /// Muda a cada edição e nunca se repete entre textos.
    rev: u64,
    log: VecDeque<Change>,
}

impl Deref for Buffer { type Target = str; fn deref(&self) -> &str { &self.text } }

impl From<String> for Buffer {
    fn from(text: String) -> Buffer {
        let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        Buffer { text, starts, rev: NEXT.fetch_add(1 << 32, Ordering::Relaxed), log: VecDeque::new() }
    }
}

impl From<&str> for Buffer { fn from(s: &str) -> Buffer { s.to_string().into() } }

impl Buffer {
    pub fn rev(&self) -> u64 { self.rev }
    pub fn line_count(&self) -> usize { self.starts.len() }

    /// A linha com a quebra. Vazia se não existe.
    pub fn raw_line(&self, line: usize) -> &str { &self.text[self.span(line)] }

    /// Bytes da linha, com a quebra.
    pub fn span(&self, line: usize) -> Range<usize> {
        let end = |l: usize| self.starts.get(l).copied().unwrap_or(self.text.len());
        end(line)..end(line + 1)
    }

    /// A linha sem `\n` nem `\r` final.
    pub fn line(&self, line: usize) -> &str {
        let l = self.raw_line(line);
        let l = l.strip_suffix('\n').unwrap_or(l);
        l.strip_suffix('\r').unwrap_or(l)
    }

    /// Linha em que um byte está.
    pub fn line_of(&self, byte: usize) -> usize { self.starts.partition_point(|s| *s <= byte) - 1 }

    pub fn len_of(&self, line: usize) -> usize { self.line(line).chars().count() }

    pub fn end(&self) -> At { let l = self.starts.len() - 1; (l, self.len_of(l)) }

    /// A posição mais próxima que existe no texto.
    pub fn clamp(&self, at: At) -> At {
        if at.0 >= self.starts.len() { return self.end(); }
        (at.0, at.1.min(self.len_of(at.0)))
    }

    pub fn byte(&self, at: At) -> usize {
        if at.0 >= self.starts.len() { return self.text.len(); }
        self.starts[at.0] + col_to_byte(self.line(at.0), at.1)
    }

    pub fn at(&self, byte: usize) -> At {
        let l = self.line_of(byte);
        let line = self.line(l);
        (l, line.char_indices().take_while(|(i, _)| self.starts[l] + i < byte).count())
    }

    /// O texto entre duas posições em ordem.
    pub fn slice(&self, a: At, b: At) -> &str { &self.text[self.byte(a)..self.byte(b)] }

    /// Troca um trecho e devolve o que havia nele.
    pub fn replace(&mut self, r: Range<usize>, with: &str) -> String {
        let old = self.text[r.clone()].to_string();
        self.text.replace_range(r.clone(), with);
        let (a, b) = (self.starts.partition_point(|s| *s <= r.start), self.starts.partition_point(|s| *s <= r.end));
        for s in &mut self.starts[b..] { *s = *s - old.len() + with.len(); }
        self.starts.splice(a..b, with.match_indices('\n').map(|(i, _)| r.start + i + 1));
        self.rev += 1;
        if self.log.len() == LOG { self.log.pop_front(); }
        self.log.push_back(Change { at: r.start, new: with.len(), len: self.text.len() });
        old
    }

    /// Bytes iguais no começo e no fim desde a versão `rev`. `None` = não dá para saber.
    pub fn same_since(&self, rev: u64) -> Option<(usize, usize)> {
        let back = usize::try_from(self.rev.checked_sub(rev)?).ok()?;
        if back == 0 { return Some((self.text.len(), 0)); }
        let from = self.log.len().checked_sub(back)?;
        Some(self.log.range(from..).fold((usize::MAX, usize::MAX), |(pre, suf), c| (pre.min(c.at), suf.min(c.len - c.at - c.new))))
    }

    #[cfg(test)]
    pub fn push_str(&mut self, s: &str) { let n = self.text.len(); self.replace(n..n, s); }
}

pub fn col_to_byte(line: &str, col: usize) -> usize { line.char_indices().nth(col).map_or(line.len(), |(b, _)| b) }

/// O trecho que muda de `old` para `new`: (bytes de `old` a trocar, texto novo).
pub fn difference<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) { pre -= 1; }
    let max = a.len().min(b.len()) - pre;
    let mut suf = a.iter().rev().zip(b.iter().rev()).take(max).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(a.len() - suf) || !new.is_char_boundary(b.len() - suf) { suf -= 1; }
    (pre..a.len() - suf, &new[pre..b.len() - suf])
}
