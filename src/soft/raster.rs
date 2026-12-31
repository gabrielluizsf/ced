//! Desenha as malhas do egui com o processador, com as mesmas contas que a placa de vídeo faria.
use eframe::egui::{self, epaint, ClippedPrimitive, Color32, TextureId};
use super::{damage::Area, fan};
use std::collections::HashMap;

struct Tex { w: usize, h: usize, px: Vec<Color32> }

#[derive(Default)]
pub struct Raster { texs: HashMap<TextureId, Tex> }

/// Uma faixa de linhas da tela, para cada processador fazer a sua.
struct Band<'a> { px: &'a mut [u32], w: usize, left: usize, right: usize, top: usize, bottom: usize }

/// Limites em pixels: x0, y0, x1, y1.
pub type Clip = [usize; 4];

/// Valor que muda em linha reta pela tela: `at` no ponto (x, y).
#[derive(Clone, Copy)]
struct Slope { base: f32, dx: f32, dy: f32 }
impl Slope { fn at(&self, x: f32, y: f32) -> f32 { self.base + self.dx * x + self.dy * y } }

#[derive(Clone, Copy)]
pub struct Vert { pub x: f32, pub y: f32, u: f32, v: f32, c: Color32 }

impl Raster {
    pub fn update(&mut self, delta: &egui::TexturesDelta) {
        for (id, d) in &delta.set {
            let [w, h] = d.image.size();
            let px: Vec<Color32> = match &d.image { epaint::ImageData::Color(c) => c.pixels.clone(), epaint::ImageData::Font(f) => f.srgba_pixels(None).collect() };
            match d.pos {
                None => { self.texs.insert(*id, Tex { w, h, px }); }
                Some([x, y]) => {
                    let Some(t) = self.texs.get_mut(id).filter(|t| x + w <= t.w && y + h <= t.h) else { continue };
                    for r in 0..h { let at = (y + r) * t.w + x; t.px[at..at + w].copy_from_slice(&px[r * w..(r + 1) * w]); }
                }
            }
        }
    }

    pub fn free(&mut self, delta: &egui::TexturesDelta) { for id in &delta.free { self.texs.remove(id); } }

    /// `out`: um u32 por pixel, 0x00RRGGBB. Só os pixels de `areas` mudam.
    pub fn paint(&self, out: &mut [u32], w: usize, h: usize, scale: f32, back: Color32, prims: &[ClippedPrimitive], threads: usize, areas: &[Area]) {
        if w == 0 || h == 0 || out.len() < w * h { return; }
        let pieces = pieces(prims, scale, w, h);
        for area in areas {
            let [x0, y0, x1, y1] = [area[0].min(w), area[1].min(h), area[2].min(w), area[3].min(h)];
            if x0 >= x1 || y0 >= y1 { continue; }
            // chamar outro processador custa mais do que desenhar um pedaço pequeno
            let threads = if (x1 - x0) * (y1 - y0) < 60_000 { 1 } else { threads.max(1) };
            let rows = (y1 - y0).div_ceil(threads);
            std::thread::scope(|s| {
                let pieces = &pieces;
                let mut bands = out[y0 * w..y1 * w].chunks_mut(rows * w).enumerate().map(|(i, px)| { let n = px.len() / w; Band { px, w, left: x0, right: x1, top: y0 + i * rows, bottom: y0 + i * rows + n } });
                let first = bands.next();
                for mut b in bands { s.spawn(move || self.band(&mut b, scale, back, prims, pieces)); }
                if let Some(mut b) = first { self.band(&mut b, scale, back, prims, pieces); }
            });
        }
    }

    fn band(&self, b: &mut Band, scale: f32, back: Color32, prims: &[ClippedPrimitive], pieces: &[Piece]) {
        let (w, l, r) = (b.w, b.left, b.right);
        for row in b.px.chunks_mut(w) { row[l..r].fill(pack(back)); }
        let (mut shape, mut spans) = (Vec::new(), Vec::new());
        for p in pieces {
            let clip = [p.on[0].max(b.left), p.on[1].max(b.top), p.on[2].min(b.right), p.on[3].min(b.bottom)];
            if clip[0] >= clip[2] || clip[1] >= clip[3] { continue; }
            let epaint::Primitive::Mesh(m) = &prims[p.prim].primitive else { continue };
            let Some(t) = self.texs.get(&m.texture_id).filter(|t| t.w > 0 && t.h > 0) else { continue };
            let vert = |k: u32| { let v = &m.vertices[k as usize]; Vert { x: v.pos.x * scale, y: v.pos.y * scale, u: v.uv.x * t.w as f32, v: v.uv.y * t.h as f32, c: v.color } };
            let tris = &m.indices[p.at * 3..(p.at + p.n) * 3];
            if p.n > 2 {
                shape.clear();
                shape.extend([tris[1], tris[0]].into_iter().chain(tris.chunks_exact(3).map(|t| t[2])).map(vert));
                if solid_fan(b, clip, t, &shape, &mut spans) { continue; }
            }
            for tri in tris.chunks_exact(3) { triangle(b, clip, t, [vert(tri[0]), vert(tri[1]), vert(tri[2])]); }
        }
    }
}

/// Um leque ou um triângulo, com os pixels que ele pode tocar. Feito uma vez por quadro: os pedaços da tela que
/// ele não toca nem olham para ele.
struct Piece { on: Clip, prim: usize, at: usize, n: usize }

fn pieces(prims: &[ClippedPrimitive], scale: f32, w: usize, h: usize) -> Vec<Piece> {
    let mut out = Vec::new();
    for (prim, p) in prims.iter().enumerate() {
        let epaint::Primitive::Mesh(m) = &p.primitive else { continue };
        let edge = |v: f32, max: usize| (v * scale).round().clamp(0.0, max as f32) as usize;
        let c = [edge(p.clip_rect.left(), w), edge(p.clip_rect.top(), h), edge(p.clip_rect.right(), w), edge(p.clip_rect.bottom(), h)];
        if c[0] >= c[2] || c[1] >= c[3] { continue; }
        let mut at = 0;
        while at < m.indices.len() / 3 {
            let n = fan::length(&m.indices, at);
            let (mut lo, mut hi, mut whole) = ([f32::MAX; 2], [f32::MIN; 2], true);
            for k in &m.indices[at * 3..(at + n) * 3] {
                let Some(v) = m.vertices.get(*k as usize) else { whole = false; break };
                (lo, hi) = ([lo[0].min(v.pos.x), lo[1].min(v.pos.y)], [hi[0].max(v.pos.x), hi[1].max(v.pos.y)]);
            }
            let on = [first(lo[0] * scale).max(c[0]), first(lo[1] * scale).max(c[1]), first(hi[0] * scale).min(c[2]), first(hi[1] * scale).min(c[3])];
            if whole && on[0] < on[2] && on[1] < on[3] { out.push(Piece { on, prim, at, n }); }
            at += n;
        }
    }
    out
}

fn pack(c: Color32) -> u32 { (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32 }

fn mul(a: u32, b: u32) -> u32 { let v = a * b + 128; (v + (v >> 8)) >> 8 }

/// Cor já pronta para somar: `c` + o que está lá vezes `k`. Vermelho e azul vão juntos na mesma conta.
fn over(d: u32, c: u32, k: u32) -> u32 {
    let round = |v: u32| ((v + ((v >> 8) & 0xff00ff)) >> 8) & 0xff00ff;
    let rb = round((d & 0xff00ff) * k + 0x800080);
    let g = round(((d >> 8) & 0xff) * k + 0x80);
    // a cor multiplicada pela transparência nunca passa de 255 - k; se passar, o limite segura
    let rb = rb + (c & 0xff00ff);
    let g = g + ((c >> 8) & 0xff);
    if (rb | g << 16) & 0x1000100 == 0 && g < 256 { return rb | g << 8; }
    (rb >> 16).min(255) << 16 | g.min(255) << 8 | (rb & 0x1ff).min(255)
}

/// Cor com transparência já multiplicada por cima do que está lá.
fn blend(dst: &mut u32, c: Color32) {
    if c.a() == 255 { *dst = pack(c); return; }
    if c == Color32::TRANSPARENT { return; }
    *dst = over(*dst, pack(c), 255 - c.a() as u32);
}

/// Uma cor só em toda a linha: a conta que o compilador faz em vários pixels de uma vez.
fn blend_row(row: &mut [u32], c: Color32) {
    if c.a() == 255 { row.fill(pack(c)); return; }
    let (p, k) = (pack(c), 255 - c.a() as u32);
    if [c.r(), c.g(), c.b()].iter().any(|v| *v > c.a()) { for d in row { *d = over(*d, p, k); } return; }
    for d in row {
        let round = |v: u32| ((v + ((v >> 8) & 0xff00ff)) >> 8) & 0xff00ff;
        *d = p + (round((*d & 0xff00ff) * k + 0x800080) | round(((*d >> 8) & 0xff) * k + 0x80) << 8);
    }
}

fn tint(c: Color32, t: Color32) -> Color32 {
    if t == Color32::WHITE { return c; }
    let m = |a: u8, b: u8| mul(a as u32, b as u32) as u8;
    Color32::from_rgba_premultiplied(m(c.r(), t.r()), m(c.g(), t.g()), m(c.b(), t.b()), m(c.a(), t.a()))
}

impl Tex {
    fn px(&self, x: i32, y: i32) -> Color32 { self.px[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize] }

    /// Mistura os quatro pontos em volta, para imagens esticadas ou encolhidas.
    fn smooth(&self, u: f32, v: f32) -> Color32 {
        let (u, v) = (u - 0.5, v - 0.5);
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (x, y) = (x as i32, y as i32);
        let p = [self.px(x, y), self.px(x + 1, y), self.px(x, y + 1), self.px(x + 1, y + 1)].map(|c| c.to_array());
        let k = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let ch = |i: usize| (0..4).map(|n| p[n][i] as f32 * k[n]).sum::<f32>().round() as u8;
        Color32::from_rgba_premultiplied(ch(0), ch(1), ch(2), ch(3))
    }
}

/// Aresta que cruza linhas da tela. As pontas entram sempre na mesma ordem: dois triângulos vizinhos
/// acham o mesmo número, e nenhum pixel fica vazio ou pintado duas vezes.
#[derive(Clone, Copy)]
pub struct Edge { x: f32, pub y: f32, step: f32, pub end: f32 }
impl Edge {
    pub fn new(a: &Vert, b: &Vert) -> Edge {
        let (a, b) = if (a.y, a.x) <= (b.y, b.x) { (a, b) } else { (b, a) };
        Edge { x: a.x, y: a.y, step: (b.x - a.x) / (b.y - a.y), end: b.y }
    }
    pub fn at(&self, y: f32) -> f32 { self.x + (y - self.y) * self.step }
}

/// O primeiro pixel com o centro em `e` ou depois.
pub fn first(e: f32) -> usize { let v = e - 0.5; let n = v as i32; n.saturating_add((v > n as f32) as i32).max(0) as usize }

/// Um leque de uma cor só. `false`: não é o caso.
fn solid_fan(b: &mut Band, clip: Clip, t: &Tex, p: &[Vert], spans: &mut Vec<(f32, f32)>) -> bool {
    let a = p[0];
    if !p.iter().all(|v| v.c == a.c && v.u == a.u && v.v == a.v) { return false; }
    let c = tint(t.smooth(a.u, a.v), a.c);
    let (w, top) = (b.w, b.top);
    fan::fill(p, clip, spans, |y, l, r| if c != Color32::TRANSPARENT { blend_row(&mut b.px[(y - top) * w + l..(y - top) * w + r], c) })
}

fn triangle(b: &mut Band, clip: Clip, t: &Tex, v: [Vert; 3]) {
    let min = |a: f32, b: f32, c: f32| a.min(b).min(c);
    let max = |a: f32, b: f32, c: f32| a.max(b).max(c);
    let (y0, y1) = (first(min(v[0].y, v[1].y, v[2].y)).max(clip[1]), first(max(v[0].y, v[1].y, v[2].y)).min(clip[3]));
    if y0 >= y1 || first(min(v[0].x, v[1].x, v[2].x)).max(clip[0]) >= first(max(v[0].x, v[1].x, v[2].x)).min(clip[2]) { return; }
    let area = (v[1].x - v[0].x) * (v[2].y - v[0].y) - (v[2].x - v[0].x) * (v[1].y - v[0].y);
    if area == 0.0 || !area.is_finite() { return; }
    // de cima a baixo: a aresta comprida de um lado, e do outro a de cima até o vértice do meio e depois a de baixo
    let mut o = [&v[0], &v[1], &v[2]];
    let before = |a: &Vert, b: &Vert| (a.y, a.x) <= (b.y, b.x);
    if !before(o[0], o[1]) { o.swap(0, 1); }
    if !before(o[1], o[2]) { o.swap(1, 2); }
    if !before(o[0], o[1]) { o.swap(0, 1); }
    let (long, high, low) = (Edge::new(o[0], o[2]), Edge::new(o[0], o[1]), Edge::new(o[1], o[2]));
    let span = |y: usize| {
        let y = y as f32 + 0.5;
        let (p, q) = (long.at(y), if y < high.end { high.at(y) } else { low.at(y) });
        if p < q { (first(p).max(clip[0]), first(q).min(clip[2])) } else { (first(q).max(clip[0]), first(p).min(clip[2])) }
    };
    let flat = v[0].c == v[1].c && v[1].c == v[2].c;
    let still = v.iter().all(|p| p.u == v[0].u && p.v == v[0].v);
    let fixed = still.then(|| t.smooth(v[0].u, v[0].v));
    if fixed == Some(Color32::TRANSPARENT) { return; }
    let (w, top) = (b.w, b.top);
    let rows = (y0..y1).filter_map(|y| { let (l, r) = span(y); (l < r).then_some((y, l, r)) });
    if let (Some(c), true) = (fixed, flat) {
        let c = tint(c, v[0].c);
        if c == Color32::TRANSPARENT { return; }
        let (p, k) = (pack(c), 255 - c.a() as u32);
        for (y, l, r) in rows {
            let row = &mut b.px[(y - top) * w + l..(y - top) * w + r];
            // numa linha curta, preparar a conta de vários pixels custa mais do que ela
            if row.len() < 12 && k > 0 { for d in row { *d = over(*d, p, k); } } else { blend_row(row, c); }
        }
        return;
    }
    if let Some(p) = fixed {
        // bordas suaves e degradês: a cor anda em passos inteiros, contados a partir do próprio triângulo,
        // para o mesmo pixel dar a mesma cor em qualquer pedaço da tela
        let (e1, e2) = ((v[1].x - v[0].x, v[1].y - v[0].y), (v[2].x - v[0].x, v[2].y - v[0].y));
        let (x0, one) = (min(v[0].x, v[1].x, v[2].x).max(0.0).floor(), 65536.0 / area);
        let [a, q, r] = v.map(|p| p.c.to_array().map(|c| c as f32));
        let dx: [f32; 4] = std::array::from_fn(|k| ((q[k] - a[k]) * e2.1 - (r[k] - a[k]) * e1.1) * one);
        let dy: [f32; 4] = std::array::from_fn(|k| ((r[k] - a[k]) * e1.0 - (q[k] - a[k]) * e2.0) * one);
        let step = dx.map(|d| d as i64);
        for (y, l, r) in rows {
            let (ox, oy) = (x0 + 0.5 - v[0].x, y as f32 + 0.5 - v[0].y);
            let from = (l - (x0 as usize).min(l)) as i64;
            let mut at: [i64; 4] = std::array::from_fn(|k| (a[k] * 65536.0 + 32768.0 + dx[k] * ox + dy[k] * oy) as i64 + step[k] * from);
            for d in &mut b.px[(y - top) * w + l..(y - top) * w + r] {
                let c = at.map(|v| (v >> 16).clamp(0, 255) as u8);
                blend(d, tint(p, Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3])));
                for k in 0..4 { at[k] += step[k]; }
            }
        }
        return;
    }
    let slope = |f: &dyn Fn(&Vert) -> f32| {
        let (p, q, r) = (f(&v[0]), f(&v[1]), f(&v[2]));
        let dx = ((q - p) * (v[2].y - v[0].y) - (r - p) * (v[1].y - v[0].y)) / area;
        let dy = ((r - p) * (v[1].x - v[0].x) - (q - p) * (v[2].x - v[0].x)) / area;
        Slope { base: p - dx * v[0].x - dy * v[0].y, dx, dy }
    };
    let (su, sv) = (slope(&|p| p.u), slope(&|p| p.v));
    // letras e ícones têm um ponto da imagem para cada pixel
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    let whole = |s: f32| near(s, s.round());
    if flat && near(su.dx, 1.0) && near(sv.dy, 1.0) && near(su.dy, 0.0) && near(sv.dx, 0.0) && whole(su.at(0.0, 0.0)) && whole(sv.at(0.0, 0.0)) {
        let (dx, dy) = (su.at(0.0, 0.0).round() as i64, sv.at(0.0, 0.0).round() as i64);
        for (y, l, r) in rows {
            let row = (y as i64 + dy).clamp(0, t.h as i64 - 1) as usize * t.w;
            for (i, d) in b.px[(y - top) * w + l..(y - top) * w + r].iter_mut().enumerate() {
                let p = t.px[row + ((l + i) as i64 + dx).clamp(0, t.w as i64 - 1) as usize];
                if p != Color32::TRANSPARENT { blend(d, tint(p, v[0].c)); }
            }
        }
        return;
    }
    let sc: [Slope; 4] = std::array::from_fn(|i| slope(&|p| p.c.to_array()[i] as f32));
    for (y, l, r) in rows {
        let yc = y as f32 + 0.5;
        for (i, d) in b.px[(y - top) * w + l..(y - top) * w + r].iter_mut().enumerate() {
            let xc = (l + i) as f32 + 0.5;
            let c = if flat { v[0].c } else { let [r, g, bl, a] = std::array::from_fn(|k| (sc[k].at(xc, yc) + 0.5) as u8); Color32::from_rgba_premultiplied(r, g, bl, a) };
            blend(d, tint(t.smooth(su.at(xc, yc), sv.at(xc, yc)), c));
        }
    }
}
