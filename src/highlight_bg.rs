//! Cores de um documento aberto. A cada edição só o trecho que mudou é refeito: na hora nos arquivos
//! pequenos, numa thread nos grandes. Nos grandes só se colore até onde o usuário está vendo, em pedaços; num
//! salto para longe a página à vista vem primeiro, colorida a partir de um pouco antes dela.
use crate::edit::buffer::Buffer;
use crate::highlight::{push_run, Highlighter, LineColorer, Runs, SYNC_MAX_BYTES};
use crate::theme::{col, Theme};
use eframe::egui::Color32;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// Linhas entre dois pontos de retomada, nos arquivos pequenos e nos grandes.
const STEPS: (usize, usize) = (64, 256);
/// Bytes coloridos por vez, folga depois do que está à vista, e a partir de que distância só a página é colorida.
const SLICE: usize = 256 << 10;
const AHEAD: usize = 64 << 10;
const FAR: usize = 4 << 20;
/// Linhas lidas antes da página à vista, para acertar textos e comentários abertos.
const BEFORE: usize = 100;

/// Faixas seguidas que cobrem o texto todo: basta guardar onde cada uma começa.
#[derive(Default, Clone, PartialEq, Debug)]
struct Packed(Vec<(u32, Color32)>);

impl Packed {
    fn push(&mut self, at: usize, c: Color32) { if self.0.last().is_none_or(|l| l.1 != c) { self.0.push((at as u32, c)); } }

    /// Faixas que tocam `[from, to)`, já cortadas.
    fn range(&self, from: usize, to: usize) -> impl Iterator<Item = (usize, usize, Color32)> + '_ {
        let first = self.0.partition_point(|r| r.0 as usize <= from).saturating_sub(1);
        self.0[first..].iter().enumerate().take_while(move |(_, r)| (r.0 as usize) < to).map(move |(i, r)| {
            let end = self.0.get(first + i + 1).map_or(usize::MAX, |n| n.0 as usize);
            ((r.0 as usize).max(from), end.min(to), r.1)
        })
    }

    fn copy(&mut self, from: &Packed, a: usize, b: usize, at: usize) { for (s, _, c) in from.range(a, b) { self.push(s - a + at, c); } }
}

/// Cores do trecho `[from, upto)` de uma versão do texto.
struct Snapshot { from: usize, upto: usize, rev: u64, theme: u64, path: String, len: usize, runs: Packed, points: Vec<(usize, LineColorer)> }

/// O que não mudou desde a versão guardada: bytes no começo e no fim.
type Same = (usize, usize);

impl Snapshot {
    /// O trecho colorido, em posições do texto de agora (com `len` bytes).
    fn covers(&self, (pre, suf): Same, len: usize) -> Range<usize> {
        let tail = self.len - suf;
        let lo = if self.from <= pre { self.from } else if self.from >= tail { self.from + len - self.len } else { len - suf };
        let hi = if self.upto >= tail { self.upto + len - self.len } else { self.upto.min(pre) };
        lo..hi.max(lo)
    }
}

/// Um pedaço do texto, de linhas inteiras: começa em `at` num texto de `len` bytes.
struct Part<'a> { text: &'a str, at: usize, len: usize }

/// De onde continuar a partir do que já existe: o último ponto guardado antes da mudança.
fn resume(prev: Option<(&Snapshot, Same)>) -> Option<usize> {
    let (p, (pre, _)) = prev?;
    p.points.partition_point(|c| c.0 <= pre).checked_sub(1)
}

/// Realça um pedaço, reaproveitando `prev` (então ele começa no ponto dado por `resume`).
/// `None` = cancelado ou sem gramática.
fn compute(hl: &Highlighter, prev: Option<(&Snapshot, Same)>, part: Part, path: &str, t: &Theme, rev: u64, cancel: &AtomicBool) -> Option<Snapshot> {
    let (len, end) = (part.len, part.at + part.text.len());
    if len > u32::MAX as usize { return None; }
    let mut state = hl.colorer(path, t)?;
    let ctx = hl.context(t);
    let step = if len <= SYNC_MAX_BYTES { STEPS.0 } else { STEPS.1 };
    let (mut runs, mut points): (Packed, Vec<(usize, LineColorer)>) = Default::default();
    let (mut pos, mut from) = (part.at, part.at);
    if let (Some((p, _)), Some(n)) = (prev, resume(prev)) {
        points = p.points[..=n].to_vec();
        (pos, state) = points.pop().unwrap();
        debug_assert_eq!(pos, part.at);
        runs.copy(&p.runs, 0, pos, 0);
        from = 0;
    }
    let done = |runs, points, upto| Some(Snapshot { from, upto, rev, theme: t.key(), path: path.to_string(), len, runs, points });
    let mut since = step;
    let mut line = Runs::new();
    while pos < end {
        if cancel.load(Ordering::Relaxed) { return None; }
        // ponto de retomada da versão anterior que cai nesta mesma linha (só no trecho final, que não mudou)
        let old = prev.filter(|(_, (_, suf))| pos + suf >= len).and_then(|(p, _)| {
            let at = pos + p.len - len;
            p.points.binary_search_by_key(&at, |c| c.0).ok().map(|i| (p, i))
        });
        if let Some((p, i)) = old {
            if p.points[i].1 == state {
                let from = p.points[i].0;
                runs.copy(&p.runs, from, p.upto, pos);
                points.extend(p.points[i..].iter().map(|(b, s)| (b - from + pos, s.clone())));
                return done(runs, points, p.upto - from + pos);
            }
        }
        if since >= step || old.is_some() { points.push((pos, state.clone())); since = 0; }
        let rest = &part.text[pos - part.at..];
        let text = &rest[..rest.find('\n').map_or(rest.len(), |i| i + 1)];
        line.clear();
        if !state.line(&ctx, text, pos, &mut line, &|| cancel.load(Ordering::Relaxed)) { return None; }
        for r in &line { runs.push(r.0, r.2); }
        pos += text.len();
        since += 1;
    }
    // o próximo pedaço continua daqui
    if pos < len { points.push((pos, state)); }
    done(runs, points, pos)
}

enum Got { Page(Option<Snapshot>), Whole(Option<Snapshot>) }

struct Job { rx: Receiver<Got>, cancel: Arc<AtomicBool> }

impl Drop for Job { fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); } }

/// Cores de um documento, sempre em dia ou a caminho.
#[derive(Default)]
pub struct Colors { snap: Option<Arc<Snapshot>>, same: Same, page: Option<Snapshot>, page_same: Same, job: Option<Job>, page_only: bool, plain: bool, rev: u64 }

impl Colors {
    #[cfg(test)]
    pub fn busy(&self) -> bool { self.job.is_some() }

    fn receive(&mut self) {
        while let Some(j) = &self.job {
            match j.rx.try_recv() {
                Ok(Got::Page(Some(s))) => { self.page = Some(s); self.rev += 1; if self.page_only { self.job = None; } }
                Ok(Got::Whole(Some(s))) => { self.snap = Some(Arc::new(s)); self.rev += 1; self.job = None; }
                Ok(_) | Err(TryRecvError::Disconnected) => { self.plain = true; self.job = None; }
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    /// Põe em dia com o texto, até a parte à `view`. O número devolvido muda quando há cores novas.
    pub fn poll(&mut self, hl: &Highlighter, b: &Buffer, view: Range<usize>, path: &str, t: &'static Theme, wake: impl Fn() + Send + 'static) -> u64 {
        self.receive();
        if b.len() <= SYNC_MAX_BYTES {
            (self.job, self.page) = (None, None);
            if !self.plain && !self.snap.as_ref().is_some_and(|s| s.rev == b.rev() && s.theme == t.key() && s.upto == b.len()) {
                let prev = self.snap.as_deref().filter(|s| s.theme == t.key() && s.path == path).and_then(|s| Some((s, b.same_since(s.rev)?)));
                let at = prev.and_then(|p| Some(p.0.points[resume(prev)?].0)).unwrap_or(0);
                let new = compute(hl, prev, Part { text: &b[at..], at, len: b.len() }, path, t, b.rev(), &AtomicBool::new(false));
                self.plain = new.is_none();
                self.snap = new.map(Arc::new);
                self.rev += 1;
            }
        } else if !self.plain && self.job.is_none() { self.start(hl, b, view, path, t, wake); }
        let same = |s: &Snapshot| b.same_since(s.rev).unwrap_or((0, 0));
        self.same = self.snap.as_deref().map_or((0, 0), same);
        self.page_same = self.page.as_ref().map_or((0, 0), same);
        self.rev
    }

    /// Manda colorir o que falta para a parte à vista, se falta.
    fn start(&mut self, hl: &Highlighter, b: &Buffer, view: Range<usize>, path: &str, t: &'static Theme, wake: impl Fn() + Send + 'static) {
        let prev = self.snap.clone().filter(|s| s.theme == t.key() && s.path == path).and_then(|s| { let same = b.same_since(s.rev)?; Some((s, same)) });
        // até onde o que já existe serve, e se já é desta versão do texto
        let known = prev.as_ref().map_or(0, |(s, same)| s.covers(*same, b.len()).end);
        let fresh = prev.as_ref().is_some_and(|(s, _)| s.rev == b.rev());
        let need = (view.end + AHEAD).min(b.len());
        if fresh && known >= need { return; }
        let far = view.start > known + FAR;
        let line = |at: usize| b.span(b.line_of(at.min(b.len())));
        // a página à vista primeiro, se o que existe não chega nela
        let page = (view.end > known && !self.page.as_ref().is_some_and(|p| p.rev == b.rev() && p.theme == t.key() && p.from <= view.start && p.upto >= view.end)).then(|| {
            let from = b.span(b.line_of(view.start).saturating_sub(BEFORE)).start;
            (from, b[from..line(view.end + AHEAD / 8).end].to_string())
        });
        if far && page.is_none() { return; }
        let whole = (!far).then(|| {
            let at = prev.as_ref().and_then(|(s, same)| Some(s.points[resume(Some((s, *same)))?].0)).unwrap_or(0);
            (at, b[at..line(need.max(at + AHEAD).min(at + SLICE)).end].to_string())
        });
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (hl, path, rev, len, stop) = (hl.clone(), path.to_string(), b.rev(), b.len(), cancel.clone());
        std::thread::spawn(move || {
            if let Some((at, text)) = page { let _ = tx.send(Got::Page(compute(&hl, None, Part { text: &text, at, len }, &path, t, rev, &stop))); wake(); }
            if let Some((at, text)) = whole {
                let r = compute(&hl, prev.as_ref().map(|(s, same)| (&**s, *same)), Part { text: &text, at, len }, &path, t, rev, &stop);
                drop(prev);
                let _ = tx.send(Got::Whole(r));
                wake();
            }
        });
        self.page_only = far;
        self.job = Some(Job { rx, cancel });
    }

    /// Cores dos bytes `[from, to)`, contadas a partir de `from`. Enquanto as novas não chegam, valem as da
    /// versão anterior, encaixadas em volta da edição.
    pub fn runs(&self, b: &Buffer, from: usize, to: usize, t: &Theme) -> Runs {
        let fits = |s: &&Snapshot, same: Same| { let c = s.covers(same, b.len()); s.theme == t.key() && c.start <= from && to <= c.end };
        let whole = self.snap.as_deref().filter(|s| fits(s, self.same)).map(|s| (s, self.same));
        let mut out = Runs::new();
        let Some((s, same)) = whole.or_else(|| self.page.as_ref().filter(|s| fits(s, self.page_same)).map(|s| (s, self.page_same))) else { push_run(&mut out, 0, to - from, col(t.fg)); return out };
        let (pre, tail) = (same.0, b.len() - same.1);
        for (x, y, c) in s.runs.range(from, to.min(pre)) { push_run(&mut out, x - from, y - from, c); }
        let (x, y) = (from.max(pre), to.min(tail));
        if x < y {
            let near = pre.checked_sub(1).and_then(|p| s.runs.range(p, pre).next()).map_or(col(t.fg), |r| r.2);
            push_run(&mut out, x - from, y - from, near);
        }
        let shift = |p: usize| p + s.len - b.len();
        if to > tail { for (x, y, c) in s.runs.range(shift(from.max(tail)), shift(to)) { push_run(&mut out, x + b.len() - s.len - from, y + b.len() - s.len - from, c); } }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::theme_find;
    use std::time::{Duration, Instant};

    fn sample(lines: usize) -> String {
        (0..lines).map(|i| match i % 5 { 0 => format!("fn f{i}() {{ // ação\n"), 1 => "    let s = \"texto\";\n".into(), 2 => "    /* bloco\n".into(), 3 => "    fim */ let n = 42;\n".into(), _ => "}\n".into() }).collect()
    }

    fn full(hl: &Highlighter, text: &str) -> Snapshot { compute(hl, None, Part { text, at: 0, len: text.len() }, "a.rs", theme_find("ice"), 0, &AtomicBool::new(false)).unwrap() }

    fn again_from(hl: &Highlighter, base: &Snapshot, same: Same, text: &str, path: &str, rev: u64) -> Snapshot {
        let at = resume(Some((base, same))).map_or(0, |n| base.points[n].0);
        compute(hl, Some((base, same)), Part { text: &text[at..], at, len: text.len() }, path, theme_find("ice"), rev, &AtomicBool::new(false)).unwrap()
    }

    fn same(a: &str, b: &str) -> Same { let (r, with) = crate::edit::buffer::difference(a, b); (r.start, b.len() - r.start - with.len()) }

    #[test]
    fn incremental_is_identical_to_full() {
        let hl = Highlighter::new();
        let text = sample(1500);
        let base = full(&hl, &text);
        assert_eq!(base.runs.range(0, text.len()).collect::<Runs>(), hl.colors(&text, "a.rs", theme_find("ice")), "mesmas cores do realce direto");
        let at = |l: usize| text.split_inclusive('\n').take(l).map(str::len).sum::<usize>();
        // (posição, bytes removidos, texto inserido)
        let edits = [(0, 0, "// x\n"), (at(700), 0, "/* abre e não fecha\n"), (at(700), at(701) - at(700), ""), (at(256), 0, "\n"), (at(255), at(900) - at(255), ""), (text.len(), 0, "let z = 1;"), (at(1499), 0, "\"")];
        for (p, del, ins) in edits {
            let mut new = text.clone();
            new.replace_range(p..p + del, ins);
            let inc = again_from(&hl, &base, same(&text, &new), &new, "a.rs", 1);
            assert_eq!(inc.runs, full(&hl, &new).runs, "edição em {p}: {ins:?}");
            // e uma segunda edição por cima do resultado reaproveitado
            let mut again = new.clone();
            again.insert_str(again.len() / 2 / 100 * 100 - (0..4).find(|k| again.is_char_boundary(again.len() / 2 / 100 * 100 - k)).unwrap(), "\"");
            let inc2 = again_from(&hl, &inc, same(&new, &again), &again, "a.rs", 2);
            assert_eq!(inc2.runs, full(&hl, &again).runs);
        }
    }

    fn settle(c: &mut Colors, hl: &Highlighter, b: &Buffer, path: &str) {
        let t0 = Instant::now();
        loop { c.poll(hl, b, 0..b.len(), path, theme_find("ice"), || {}); if c.job.is_none() { return; } assert!(t0.elapsed() < Duration::from_secs(60)); std::thread::sleep(Duration::from_millis(3)); }
    }

    #[test]
    fn background_result_arrives_and_stale_colors_cover_the_text() {
        let (hl, t) = (Highlighter::new(), theme_find("ice"));
        let mut b = Buffer::from(sample(12_000));
        assert!(b.len() > SYNC_MAX_BYTES);
        let mut c = Colors::default();
        assert_eq!(c.poll(&hl, &b, 0..b.len(), "a.rs", t, || {}), 0);
        assert_eq!(c.runs(&b, 0, b.len(), t).len(), 1, "sem cores até a thread terminar");
        settle(&mut c, &hl, &b, "a.rs");
        assert_eq!(c.runs(&b, 0, b.len(), t), hl.colors(&b, "a.rs", t));
        b.replace(10..10, "é");
        b.replace(5000..5010, "");
        c.poll(&hl, &b, 0..b.len(), "a.rs", t, || {});
        let r = c.runs(&b, 0, b.len(), t);
        assert_eq!((r[0].0, r.last().unwrap().1), (0, b.len()));
        assert!(r.len() > 100 && r.windows(2).all(|w| w[0].1 == w[1].0));
        settle(&mut c, &hl, &b, "a.rs");
        assert_eq!(c.runs(&b, 0, b.len(), t), hl.colors(&b, "a.rs", t));
    }

    /// Espera a parte à vista ficar pronta.
    fn settle_at(c: &mut Colors, hl: &Highlighter, b: &Buffer, view: Range<usize>) {
        let t0 = Instant::now();
        loop { c.poll(hl, b, view.clone(), "a.rs", theme_find("ice"), || {}); if c.job.is_none() { return; } assert!(t0.elapsed() < Duration::from_secs(60)); std::thread::sleep(Duration::from_millis(3)); }
    }

    #[test]
    fn only_what_is_in_sight_is_colored_and_it_matches_the_whole() {
        let (hl, t) = (Highlighter::new(), theme_find("ice"));
        let mut b = Buffer::from(sample(60_000));
        let whole = hl.colors(&b[..700_000], "a.rs", t);
        let want = |r: Range<usize>| whole.iter().filter(|x| x.1 > r.start && x.0 < r.end).map(|x| (x.0.max(r.start) - r.start, x.1.min(r.end) - r.start, x.2)).collect::<Runs>();
        let line = |b: &Buffer, at: usize| b.span(b.line_of(at));
        let mut c = Colors::default();
        let top = 0..line(&b, 3000).end;
        settle_at(&mut c, &hl, &b, top.clone());
        assert_eq!(c.runs(&b, 0, top.end, t), want(top));
        let upto = c.snap.as_ref().unwrap().upto;
        assert!(upto < 2 * SLICE, "parou perto do que está à vista: {upto} de {}", b.len());
        // rola um pouco: continua de onde parou
        let next = line(&b, 600_000).start..line(&b, 603_000).end;
        settle_at(&mut c, &hl, &b, next.clone());
        assert_eq!(c.runs(&b, next.start, next.end, t), want(next.clone()));
        // edita antes: o que já estava colorido depois da edição continua valendo
        b.replace(100..100, "x");
        settle_at(&mut c, &hl, &b, 0..3000);
        assert!(c.snap.as_ref().unwrap().upto > next.end);
        assert_eq!(c.runs(&b, next.start + 1, next.end + 1, t), want(next));
    }

    #[test]
    fn a_far_jump_colors_only_that_page_and_follows_the_typing() {
        let (hl, t) = (Highlighter::new(), theme_find("ice"));
        let mut b = Buffer::from("fn f() { let s = \"texto\"; } // fim\n".repeat(200_000));
        let one = hl.colors(b.raw_line(0), "a.rs", t);
        let mut c = Colors::default();
        let l = 190_000;
        let view = b.span(l).start..b.span(l + 40).end;
        settle_at(&mut c, &hl, &b, view.clone());
        assert!(c.snap.is_none(), "o resto do arquivo não é colorido à toa");
        let shown = |c: &Colors, b: &Buffer, l: usize| { let s = b.span(l); c.runs(b, s.start, s.end, t) };
        let same = |r: Runs| r.iter().zip(&one).all(|(a, b)| a.2 == b.2) && r.len() > 5;
        assert!(same(shown(&c, &b, l)) && same(shown(&c, &b, l + 40)));
        // digitando: as cores não piscam enquanto as novas não chegam
        let at = b.span(l + 5).end;
        b.replace(at..at, " ok");
        c.poll(&hl, &b, view.start..view.end + 3, "a.rs", t, || {});
        assert!(same(shown(&c, &b, l + 5)) && same(shown(&c, &b, l + 30)));
        settle_at(&mut c, &hl, &b, view.start..view.end + 3);
        assert_eq!(c.page.as_ref().unwrap().rev, b.rev());
    }

    #[test]
    fn small_files_are_colored_at_once_line_by_line() {
        let (hl, t) = (Highlighter::new(), theme_find("ice"));
        let (mut b, mut c) = (Buffer::from(sample(300)), Colors::default());
        for (at, ins) in [(0, ""), (40, "/* "), (2000, "\"x\n"), (100, "*/ é")] {
            b.replace(at..at, ins);
            c.poll(&hl, &b, 0..b.len(), "a.rs", t, || {});
            let whole = hl.colors(&b, "a.rs", t);
            assert_eq!(c.runs(&b, 0, b.len(), t), whole);
            for l in 0..b.line_count() {
                let s = b.span(l);
                let want: Runs = whole.iter().filter(|r| r.1 > s.start && r.0 < s.end).map(|r| (r.0.max(s.start) - s.start, r.1.min(s.end) - s.start, r.2)).collect();
                assert_eq!(c.runs(&b, s.start, s.end, t), want, "linha {l}");
            }
        }
    }

    #[test]
    fn no_grammar_does_not_respawn() {
        let hl = Highlighter::new();
        for text in ["x".to_string(), "x\n".repeat(SYNC_MAX_BYTES)] {
            let (b, mut c) = (Buffer::from(text), Colors::default());
            settle(&mut c, &hl, &b, "LICENSE");
            assert!(c.plain);
            c.poll(&hl, &b, 0..b.len(), "LICENSE", theme_find("ice"), || {});
            assert!(c.job.is_none());
        }
    }

    /// Medição (não roda por padrão): cargo test --release -- --ignored --nocapture bench_big
    #[test]
    #[ignore = "medição"]
    fn bench_big() {
        let hl = Highlighter::new();
        let text = sample(100_000);
        let t0 = Instant::now();
        let base = full(&hl, &text);
        let whole = t0.elapsed();
        let mut new = text.clone();
        new.insert_str(text.len() / 2 / 100 * 100, "x");
        let t0 = Instant::now();
        again_from(&hl, &base, same(&text, &new), &new, "a.rs", 1);
        println!("{} KB: inteiro {whole:?}, após uma edição {:?}", text.len() / 1024, t0.elapsed());
    }
}
