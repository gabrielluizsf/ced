//! Seleção por (fileira, coluna em caracteres) e o texto que ela copia.
use super::{index::Index, page, STEP};
use crate::encoding::Kind;

/// Mais do que isto não vai para a área de transferência.
pub const MAX_COPY: usize = 16 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Spot { pub row: u64, pub col: usize }

/// O texto entre `a` e `b`, lido do disco. O segundo valor diz se foi cortado em `max` bytes.
pub fn text(path: &str, kind: Kind, index: &Index, a: Spot, b: Spot, max: usize) -> std::io::Result<(String, bool)> {
    let (a, b) = (a.min(b), a.max(b));
    let mut out = String::new();
    let step = STEP as u64;
    for n in a.row / step..=b.row / step {
        let Some((start, end)) = index.page(n as usize) else { break };
        for (i, r) in page::read(path, kind, start, end)?.iter().enumerate() {
            let row = n * step + i as u64;
            if row < a.row || row > b.row { continue; }
            // um pedaço de linha longa continua o anterior sem quebra
            if row > a.row && r.line.is_some() { out.push('\n'); }
            let from = if row == a.row { a.col } else { 0 };
            let to = if row == b.row { b.col } else { usize::MAX };
            out.extend(r.text.chars().skip(from).take(to.saturating_sub(from)));
            if out.len() > max {
                let cut = (0..=max).rev().find(|i| out.is_char_boundary(*i)).unwrap_or(0);
                out.truncate(cut);
                return Ok((out, true));
            }
        }
    }
    Ok((out, false))
}
