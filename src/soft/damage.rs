//! O que mudou de um quadro para o outro, em quadrados da tela: só eles são desenhados de novo.
use eframe::egui::{epaint::{Mesh, Primitive, Vertex}, ClippedPrimitive, TextureId};

const SIDE: usize = 32;

/// Em pixels: x0, y0, x1, y1.
pub type Area = [usize; 4];

struct Tiles { on: Vec<bool>, cols: usize, rows: usize, scale: f32 }

type Tri<'a> = [&'a Vertex; 3];

fn tri(m: &Mesh, i: usize) -> Option<Tri<'_>> { let v = |k: usize| m.vertices.get(*m.indices.get(i * 3 + k)? as usize); Some([v(0)?, v(1)?, v(2)?]) }

impl Tiles {
    /// Marca os quadrados que este retângulo (em pontos) toca, com um pixel de folga.
    fn mark(&mut self, min: [f32; 2], max: [f32; 2]) {
        let side = SIDE as f32;
        let from = |v: f32| ((v * self.scale - 1.0) / side).floor().max(0.0) as usize;
        let to = |v: f32, n: usize| (((v * self.scale + 1.0) / side).ceil().max(0.0) as usize).min(n);
        let (x0, x1, y0, y1) = (from(min[0]), to(max[0], self.cols), from(min[1]), to(max[1], self.rows));
        for y in y0..y1 { if x0 < x1 { self.on[y * self.cols + x0..y * self.cols + x1].fill(true); } }
    }

    fn triangle(&mut self, p: &ClippedPrimitive, t: Option<Tri>) {
        let Some(t) = t else { return };
        let c = p.clip_rect;
        let (xs, ys) = (t.map(|v| v.pos.x), t.map(|v| v.pos.y));
        let low = |a: [f32; 3]| a.into_iter().fold(f32::MAX, f32::min);
        let high = |a: [f32; 3]| a.into_iter().fold(f32::MIN, f32::max);
        self.mark([low(xs).max(c.left()), low(ys).max(c.top())], [high(xs).min(c.right()), high(ys).min(c.bottom())]);
    }

    fn whole(&mut self, p: &ClippedPrimitive) {
        if let Primitive::Mesh(m) = &p.primitive { for i in 0..m.indices.len() / 3 { self.triangle(p, tri(m, i)); } }
    }

    fn compare(&mut self, pa: &ClippedPrimitive, a: &Mesh, pb: &ClippedPrimitive, b: &Mesh) {
        if a == b { return; }
        let (na, nb) = (a.indices.len() / 3, b.indices.len() / 3);
        // entrou ou saiu alguma coisa no meio: o começo e o fim continuam iguais
        let same = |i: usize, j: usize| tri(a, i) == tri(b, j);
        let head = (0..na.min(nb)).take_while(|&i| same(i, i)).count();
        let tail = (0..na.min(nb) - head).take_while(|&i| same(na - 1 - i, nb - 1 - i)).count();
        let (ea, eb) = (na - tail, nb - tail);
        for i in head..ea.max(eb) {
            if na == nb && same(i, i) { continue; }
            if i < ea { self.triangle(pa, tri(a, i)); }
            if i < eb { self.triangle(pb, tri(b, i)); }
        }
    }

    /// Junta os quadrados marcados em poucos retângulos.
    fn areas(&self, w: usize, h: usize) -> Vec<Area> {
        let (mut done, mut open): (Vec<Area>, Vec<Area>) = Default::default();
        for y in 0..self.rows {
            let row = &self.on[y * self.cols..(y + 1) * self.cols];
            let (mut next, mut x) = (Vec::new(), 0);
            while x < self.cols {
                if !row[x] { x += 1; continue; }
                let end = (x..self.cols).find(|&k| !row[k]).unwrap_or(self.cols);
                let (x0, x1, y1) = (x * SIDE, (end * SIDE).min(w), ((y + 1) * SIDE).min(h));
                match open.iter().position(|a| a[0] == x0 && a[2] == x1) { Some(i) => { let a = open.swap_remove(i); next.push([x0, a[1], x1, y1]); } None => next.push([x0, y * SIDE, x1, y1]) }
                x = end;
            }
            done.append(&mut open);
            open = next;
        }
        done.append(&mut open);
        done
    }
}

/// `touched`: imagens trocadas neste quadro.
pub fn changed(old: &[ClippedPrimitive], new: &[ClippedPrimitive], touched: &[TextureId], w: usize, h: usize, scale: f32) -> Vec<Area> {
    let (cols, rows) = (w.div_ceil(SIDE), h.div_ceil(SIDE));
    let mut t = Tiles { on: vec![false; cols * rows], cols, rows, scale };
    let like = |a: &ClippedPrimitive, b: &ClippedPrimitive| a.clip_rect == b.clip_rect && matches!((&a.primitive, &b.primitive), (Primitive::Mesh(x), Primitive::Mesh(y)) if x.texture_id == y.texture_id);
    let n = old.len().min(new.len());
    let head = (0..n).take_while(|&i| like(&old[i], &new[i])).count();
    let tail = (0..n - head).take_while(|&i| like(&old[old.len() - 1 - i], &new[new.len() - 1 - i])).count();
    let pairs = (0..head).map(|i| (i, i)).chain((0..tail).map(|i| (old.len() - 1 - i, new.len() - 1 - i)));
    for (i, j) in pairs {
        let (Primitive::Mesh(a), Primitive::Mesh(b)) = (&old[i].primitive, &new[j].primitive) else { continue };
        if touched.contains(&b.texture_id) { t.whole(&old[i]); t.whole(&new[j]); } else { t.compare(&old[i], a, &new[j], b); }
    }
    for p in old[head..old.len() - tail].iter().chain(&new[head..new.len() - tail]) { t.whole(p); }
    t.areas(w, h)
}
