//! Realce de arquivos grandes: roda numa thread e, a cada edição, refaz só o trecho que mudou.
use crate::highlight::{push_run, Highlighter, LineColorer, Runs};
use crate::theme::{col, Theme};
use eframe::egui::Color32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// Linhas entre dois pontos de retomada.
const STEP: usize = 256;

/// Resultado do realce de uma versão do texto.
pub struct Snapshot {
    key: u64,
    theme: u64,
    path: String,
    text: String,
    runs: Runs,
    points: Vec<(usize, LineColorer)>,
}

fn common_prefix(a: &str, b: &str) -> usize {
    let mut n = a.as_bytes().iter().zip(b.as_bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(n) || !b.is_char_boundary(n) { n -= 1; }
    n
}

fn common_suffix(a: &str, b: &str, prefix: usize) -> usize {
    let max = a.len().min(b.len()) - prefix;
    let mut n = a.as_bytes().iter().rev().zip(b.as_bytes().iter().rev()).take(max).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(a.len() - n) || !b.is_char_boundary(b.len() - n) { n -= 1; }
    n
}

/// Copia as faixas de `[from, to)` deslocadas para `at`.
fn copy_runs(out: &mut Runs, runs: &Runs, from: usize, to: usize, at: usize) {
    let first = runs.partition_point(|r| r.1 <= from);
    for r in &runs[first..] {
        if r.0 >= to { break; }
        push_run(out, r.0.max(from) - from + at, r.1.min(to) - from + at, r.2);
    }
}

/// Realça `text`, reaproveitando `prev`. `None` = cancelado ou sem gramática.
fn compute(hl: &Highlighter, prev: Option<&Snapshot>, text: String, path: &str, t: &'static Theme, key: u64, cancel: &AtomicBool) -> Option<Snapshot> {
    let prev = prev.filter(|p| p.theme == t.key() && p.path == path);
    let mut state = hl.colorer(path, t)?;
    let ctx = hl.context(t);
    let (mut runs, mut points): (Runs, Vec<(usize, LineColorer)>) = Default::default();
    let mut pos = 0;
    let mut suffix = 0;
    if let Some(p) = prev {
        let pre = common_prefix(&p.text, &text);
        suffix = common_suffix(&p.text, &text, pre);
        let n = p.points.partition_point(|c| c.0 <= pre);
        if n > 0 {
            points = p.points[..n].to_vec();
            (pos, state) = points.pop().unwrap();
            copy_runs(&mut runs, &p.runs, 0, pos, 0);
        }
    }
    let mut since = STEP;
    while pos < text.len() {
        if cancel.load(Ordering::Relaxed) { return None; }
        // ponto de retomada da versão anterior que cai nesta mesma linha (só no trecho final, que não mudou)
        let old = prev.filter(|_| pos + suffix >= text.len()).and_then(|p| {
            let at = pos + p.text.len() - text.len();
            p.points.binary_search_by_key(&at, |c| c.0).ok().map(|i| (p, i))
        });
        if let Some((p, i)) = old {
            if p.points[i].1 == state {
                let from = p.points[i].0;
                copy_runs(&mut runs, &p.runs, from, p.text.len(), pos);
                points.extend(p.points[i..].iter().map(|(b, s)| (b - from + pos, s.clone())));
                return Some(Snapshot { key, theme: t.key(), path: path.to_string(), text, runs, points });
            }
        }
        if since >= STEP || old.is_some() { points.push((pos, state.clone())); since = 0; }
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1);
        if !state.line(&ctx, &text[pos..end], pos, &mut runs, &|| cancel.load(Ordering::Relaxed)) { return None; }
        pos = end;
        since += 1;
    }
    Some(Snapshot { key, theme: t.key(), path: path.to_string(), text, runs, points })
}

struct Job { key: u64, rx: Receiver<Option<Snapshot>>, cancel: Arc<AtomicBool> }

impl Drop for Job { fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); } }

/// Estado do realce em segundo plano de um documento.
#[derive(Default)]
pub struct BigHighlight { snap: Option<Arc<Snapshot>>, job: Option<Job>, plain: Option<u64>, rev: u64 }

impl BigHighlight {
    /// Recolhe o resultado pronto e, se o texto mudou, pede outro. O número devolvido muda quando há cores novas.
    pub fn poll(&mut self, hl: &Highlighter, text: &str, key: u64, path: &str, t: &'static Theme, wake: impl Fn() + Send + 'static) -> u64 {
        if let Some(j) = &self.job {
            match j.rx.try_recv() {
                Ok(Some(s)) => { self.snap = Some(Arc::new(s)); self.rev += 1; self.job = None; }
                Ok(None) | Err(TryRecvError::Disconnected) => { self.plain = Some(j.key); self.job = None; }
                Err(TryRecvError::Empty) => {}
            }
        }
        let done = self.plain == Some(key) || self.snap.as_ref().is_some_and(|s| s.key == key);
        if self.job.is_none() && !done {
            let (tx, rx) = channel();
            let cancel = Arc::new(AtomicBool::new(false));
            let (hl, prev, text, path, stop) = (hl.clone(), self.snap.clone(), text.to_string(), path.to_string(), cancel.clone());
            std::thread::spawn(move || {
                let r = compute(&hl, prev.as_deref(), text, &path, t, key, &stop);
                drop(prev);
                let _ = tx.send(r);
                wake();
            });
            self.job = Some(Job { key, rx, cancel });
        }
        self.rev
    }

    /// Cores para `text`. Enquanto o realce novo não chega, as da versão anterior são encaixadas em volta da edição.
    pub fn colors(&self, text: &str, t: &Theme) -> Runs {
        let Some(s) = self.snap.as_ref().filter(|s| s.theme == t.key()) else { return vec![(0, text.len(), col(t.fg))] };
        if s.text == text { return s.runs.clone(); }
        let pre = common_prefix(&s.text, text);
        let suf = common_suffix(&s.text, text, pre);
        let mut out = Runs::new();
        copy_runs(&mut out, &s.runs, 0, pre, 0);
        let mid: Color32 = out.last().map_or(col(t.fg), |r| r.2);
        push_run(&mut out, pre, text.len() - suf, mid);
        copy_runs(&mut out, &s.runs, s.text.len() - suf, s.text.len(), text.len() - suf);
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

    fn full(hl: &Highlighter, text: &str) -> Snapshot { compute(hl, None, text.into(), "a.rs", theme_find("ice"), 0, &AtomicBool::new(false)).unwrap() }

    #[test]
    fn incremental_is_identical_to_full() {
        let hl = Highlighter::new();
        let text = sample(1500);
        let base = full(&hl, &text);
        assert_eq!(base.runs, hl.colors(&text, "a.rs", theme_find("ice")), "mesmas cores do realce direto");
        let at = |l: usize| text.split_inclusive('\n').take(l).map(str::len).sum::<usize>();
        // (posição, bytes removidos, texto inserido)
        let edits = [(0, 0, "// x\n"), (at(700), 0, "/* abre e não fecha\n"), (at(700), at(701) - at(700), ""), (at(256), 0, "\n"), (at(255), at(900) - at(255), ""), (text.len(), 0, "let z = 1;"), (at(1499), 0, "\"")];
        for (p, del, ins) in edits {
            let mut new = text.clone();
            new.replace_range(p..p + del, ins);
            let inc = compute(&hl, Some(&base), new.clone(), "a.rs", theme_find("ice"), 1, &AtomicBool::new(false)).unwrap();
            assert_eq!(inc.runs, full(&hl, &new).runs, "edição em {p}: {ins:?}");
            // e uma segunda edição por cima do resultado reaproveitado
            let mut again = new.clone();
            again.insert_str(again.len() / 2 / 100 * 100 - (0..4).find(|k| again.is_char_boundary(again.len() / 2 / 100 * 100 - k)).unwrap(), "\"");
            let inc2 = compute(&hl, Some(&inc), again.clone(), "a.rs", theme_find("ice"), 2, &AtomicBool::new(false)).unwrap();
            assert_eq!(inc2.runs, full(&hl, &again).runs);
        }
    }

    #[test]
    fn background_result_arrives_and_stale_colors_cover_the_text() {
        let hl = Highlighter::new();
        let t = theme_find("ice");
        let mut text = sample(600);
        let mut b = BigHighlight::default();
        assert_eq!(b.poll(&hl, &text, 1, "a.rs", t, || {}), 0);
        assert_eq!(b.colors(&text, t).len(), 1, "sem cores até a thread terminar");
        let t0 = Instant::now();
        while b.poll(&hl, &text, 1, "a.rs", t, || {}) == 0 { assert!(t0.elapsed() < Duration::from_secs(60)); std::thread::sleep(Duration::from_millis(5)); }
        assert_eq!(b.colors(&text, t), hl.colors(&text, "a.rs", t));
        text.insert_str(10, "é");
        let c = b.colors(&text, t);
        assert_eq!((c[0].0, c.last().unwrap().1), (0, text.len()));
        assert!(c.len() > 100 && c.windows(2).all(|w| w[0].1 == w[1].0));
    }

    #[test]
    fn no_grammar_does_not_respawn() {
        let (hl, t) = (Highlighter::new(), theme_find("ice"));
        let mut b = BigHighlight::default();
        b.poll(&hl, "x", 1, "LICENSE", t, || {});
        let t0 = Instant::now();
        while b.job.is_some() { b.poll(&hl, "x", 1, "LICENSE", t, || {}); assert!(t0.elapsed() < Duration::from_secs(20)); }
        b.poll(&hl, "x", 1, "LICENSE", t, || {});
        assert!(b.job.is_none());
    }

    /// Medição (não roda por padrão): cargo test --release -- --ignored --nocapture bench_big
    #[test]
    #[ignore]
    fn bench_big() {
        let hl = Highlighter::new();
        let text = sample(100_000);
        let t0 = Instant::now();
        let base = full(&hl, &text);
        let whole = t0.elapsed();
        let mut new = text.clone();
        new.insert_str(text.len() / 2 / 100 * 100, "x");
        let t0 = Instant::now();
        compute(&hl, Some(&base), new, "a.rs", theme_find("ice"), 1, &AtomicBool::new(false)).unwrap();
        println!("{} KB: inteiro {whole:?}, após uma edição {:?}", text.len() / 1024, t0.elapsed());
    }
}
