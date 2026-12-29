//! Onde termina cada fileira. A mesma regra vale para o índice e para as páginas.
use super::MAX_ROW;

/// Primeiro `\n`. Compara 32 bytes por vez, o que o compilador transforma em instruções vetoriais.
pub fn newline(b: &[u8]) -> Option<usize> {
    let mut at = 0;
    for c in b.chunks(32) {
        if c.iter().fold(false, |hit, x| hit | (*x == b'\n')) { return c.iter().position(|x| *x == b'\n').map(|i| at + i); }
        at += c.len();
    }
    None
}

/// Tamanho da fileira no começo de `b`. `None` = faltam bytes para saber.
pub fn row_len(b: &[u8], end_of_file: bool) -> Option<usize> {
    if let Some(i) = newline(&b[..b.len().min(MAX_ROW)]) { return Some(i + 1); }
    if b.len() > MAX_ROW {
        // não corta um caractere UTF-8 ao meio
        let back = (0..4).find(|k| b[MAX_ROW - k] & 0b1100_0000 != 0b1000_0000).unwrap_or(0);
        return Some(MAX_ROW - back);
    }
    (end_of_file && !b.is_empty()).then_some(b.len())
}
