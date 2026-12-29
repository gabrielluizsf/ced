//! Para onde o cursor vai: letra, palavra e linha.
use super::{buffer::Buffer, At, Sel};

pub fn left(b: &Buffer, (l, c): At) -> At {
    match (l, c) { (0, 0) => (0, 0), (_, 0) => (l - 1, b.len_of(l - 1)), _ => (l, c - 1) }
}

pub fn right(b: &Buffer, (l, c): At) -> At {
    if c < b.len_of(l) { (l, c + 1) } else if l + 1 < b.line_count() { (l + 1, 0) } else { (l, c) }
}

pub fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

/// Bytes até o fim da palavra: o primeiro caractere sempre passa e o segundo diz o que continua.
fn word_len(mut it: impl Iterator<Item = char>) -> usize {
    let Some(first) = it.next() else { return 0 };
    let Some(second) = it.next() else { return first.len_utf8() };
    first.len_utf8() + second.len_utf8() + it.take_while(|c| is_word(*c) == is_word(second)).map(char::len_utf8).sum::<usize>()
}

pub fn next_word(b: &Buffer, at: At) -> At { let i = b.byte(at); b.at(i + word_len(b[i..].chars())) }

pub fn prev_word(b: &Buffer, at: At) -> At { let i = b.byte(at); b.at(i - word_len(b[..i].chars().rev())) }

/// Clique duplo: a palavra, ou os sinais e espaços vizinhos, sem sair da linha.
pub fn word_at(b: &Buffer, at: At) -> Sel {
    let c: Vec<char> = b.line(at.0).chars().collect();
    let i = at.1.min(c.len());
    let kind = i.checked_sub(1).map(|p| is_word(c[p])).into_iter().chain(c.get(i).map(|c| is_word(*c))).reduce(|a, b| a || b).unwrap_or(false);
    let from = c[..i].iter().rev().take_while(|c| is_word(**c) == kind).count();
    let to = c[i..].iter().take_while(|c| is_word(**c) == kind).count();
    Sel { tail: (at.0, i - from), head: (at.0, i + to) }
}
