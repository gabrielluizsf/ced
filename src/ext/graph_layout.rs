//! Posição dos nós do grafo: árvores da esquerda para a direita, cada pai centrado nos filhos.

use std::collections::{HashMap, HashSet};

/// `nodes`: (id, pai). Devolve (coluna, linha) de cada um, na ordem recebida.
/// Pai desconhecido ou em círculo não atrapalha: o nó vira raiz.
pub fn place(nodes: &[(&str, Option<&str>)]) -> Vec<(f32, f32)> {
    let index: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.0, i)).collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots = Vec::new();
    for (i, (_, p)) in nodes.iter().enumerate() {
        match p.and_then(|p| index.get(p)).filter(|p| **p != i) { Some(p) => children[*p].push(i), None => roots.push(i) }
    }
    let mut out = vec![(0.0, 0.0); nodes.len()];
    let mut seen = HashSet::new();
    let mut row = 0.0;
    // cada árvore: (nós, altura, largura em colunas)
    let mut trees: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for r in roots.into_iter().chain(0..nodes.len()) {
        if seen.contains(&r) { continue; }
        // sem recursão: a profundidade vem de fora
        let mut order = Vec::new();
        let mut stack = vec![(r, 0.0)];
        while let Some((i, depth)) = stack.pop() {
            if !seen.insert(i) { continue; }
            out[i].0 = depth;
            order.push(i);
            stack.extend(children[i].iter().rev().map(|c| (*c, depth + 1.0)));
        }
        let mut placed = HashSet::new();
        for &i in &order {
            if !children[i].iter().any(|c| out[*c].0 == out[i].0 + 1.0) { out[i].1 = row; row += 1.0; placed.insert(i); }
        }
        for &i in order.iter().rev() {
            if placed.contains(&i) { continue; }
            let ys: Vec<f32> = children[i].iter().filter(|c| out[**c].0 == out[i].0 + 1.0).map(|c| out[*c].1).collect();
            out[i].1 = (ys[0] + ys[ys.len() - 1]) / 2.0;
        }
        let wide = order.iter().map(|i| out[*i].0).fold(0.0, f32::max) + 1.0;
        trees.push((order, row, wide));
        row = 0.0;
    }
    pack(&trees, &mut out);
    out
}

const GAP: f32 = 0.35;

/// Põe as árvores uma embaixo da outra e abre outra coluna quando a altura passa do razoável.
fn pack(trees: &[(Vec<usize>, f32, f32)], out: &mut [(f32, f32)]) {
    let total: f32 = trees.iter().map(|t| t.1).sum();
    let limit = trees.iter().map(|t| t.1).fold((total * 1.2).sqrt().max(5.0), f32::max);
    let (mut x, mut y, mut widest) = (0.0, 0.0, 0.0f32);
    for (nodes, tall, wide) in trees {
        if y > 0.0 && y + tall > limit + GAP * 5.0 { x += widest; y = 0.0; widest = 0.0; }
        for i in nodes { out[*i].0 += x; out[*i].1 += y; }
        y += tall + GAP;
        widest = widest.max(*wide);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parents_are_centered_and_nothing_overlaps() {
        let p = place(&[("s", None), ("a", Some("s")), ("b", Some("s")), ("c", Some("s")), ("d", Some("a")), ("t", None)]);
        assert_eq!(p.iter().map(|p| p.0).collect::<Vec<_>>(), [0.0, 1.0, 1.0, 1.0, 2.0, 0.0]);
        assert_eq!(p[0].1, (p[1].1 + p[3].1) / 2.0);
        for i in 0..p.len() { for j in 0..i { assert!(p[i].0 != p[j].0 || (p[i].1 - p[j].1).abs() >= 1.0, "{i} e {j}"); } }
    }

    #[test]
    fn many_loose_nodes_spread_over_columns_without_overlapping() {
        let ids: Vec<String> = (0..30).map(|i| i.to_string()).collect();
        let p = place(&ids.iter().map(|s| (s.as_str(), None)).collect::<Vec<_>>());
        let (w, h) = p.iter().fold((0.0f32, 0.0f32), |m, q| (m.0.max(q.0), m.1.max(q.1)));
        assert!(w >= 3.0 && h < 10.0, "{w} x {h}");
        for i in 0..p.len() { for j in 0..i { assert!(p[i].0 != p[j].0 || (p[i].1 - p[j].1).abs() >= 1.0, "{i} e {j}"); } }
    }

    #[test]
    fn cycles_unknown_parents_and_long_chains_end() {
        assert_eq!(place(&[("a", Some("b")), ("b", Some("a")), ("c", Some("c")), ("d", Some("?"))]).len(), 4);
        let ids: Vec<String> = (0..20_000).map(|i| i.to_string()).collect();
        let chain: Vec<(&str, Option<&str>)> = ids.iter().enumerate().map(|(i, s)| (s.as_str(), i.checked_sub(1).map(|p| ids[p].as_str()))).collect();
        assert_eq!(place(&chain)[19_999].0, 19_999.0);
        assert!(place(&[]).is_empty());
    }
}
