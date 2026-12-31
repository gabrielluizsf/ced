//! Círculos e cantos redondos chegam como um leque de triângulos finos. Aqui viram uma forma só, com uma
//! faixa por linha: os mesmos pixels, sem pagar o custo de cada fatia.
use super::raster::{first, Clip, Edge, Vert};

/// Quantos triângulos, a partir de `at`, são fatias seguidas em volta do mesmo ponto: (a, meio, b), (b, meio, c)...
pub fn length(idx: &[u32], at: usize) -> usize {
    let t = |i: usize| idx.get(i * 3..i * 3 + 3);
    let mut n = 1;
    while let (Some(a), Some(b)) = (t(at + n - 1), t(at + n)) { if b[1] != a[1] || b[0] != a[2] { break; } n += 1; }
    n
}

fn turn(a: &Vert, b: &Vert, c: &Vert) -> f32 { (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y) }

/// Sem dobras nem pontas para dentro: aí cada linha da tela corta a forma em uma faixa só. `p[0]` é o meio do leque.
fn convex(p: &[Vert]) -> bool {
    let n = p.len();
    let corners = (0..n).map(|i| turn(&p[i], &p[(i + 1) % n], &p[(i + 2) % n]));
    let slices = (1..n - 1).map(|i| turn(&p[0], &p[i], &p[i + 1]));
    let (mut plus, mut minus) = (false, false);
    for v in corners.chain(slices) { if !v.is_finite() { return false; } plus |= v > 0.0; minus |= v < 0.0; }
    plus != minus
}

/// Chama `row(y, x0, x1)` para cada linha. `false`: não é uma forma simples, desenhe triângulo por triângulo.
pub fn fill(p: &[Vert], clip: Clip, spans: &mut Vec<(f32, f32)>, mut row: impl FnMut(usize, usize, usize)) -> bool {
    if p.len() < 4 || !convex(p) { return false; }
    let (lo, hi) = p.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v.y), a.1.max(v.y)));
    let (y0, y1) = (first(lo).max(clip[1]), first(hi).min(clip[3]));
    if y0 >= y1 { return true; }
    spans.clear();
    spans.resize(y1 - y0, (f32::MAX, f32::MIN));
    for i in 0..p.len() {
        let e = Edge::new(&p[i], &p[(i + 1) % p.len()]);
        for y in first(e.y).max(y0)..first(e.end).min(y1) {
            let (x, s) = (e.at(y as f32 + 0.5), &mut spans[y - y0]);
            *s = (s.0.min(x), s.1.max(x));
        }
    }
    for (i, (l, r)) in spans.iter().enumerate() {
        if l > r { continue; }
        let (l, r) = (first(*l).max(clip[0]), first(*r).min(clip[2]));
        if l < r { row(y0 + i, l, r); }
    }
    true
}
