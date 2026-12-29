//! Gramática de rótulos de interface: escolhe a classe de cada palavra, monta grupos nominais e os
//! escreve na ordem e concordância do idioma de destino.

use super::glossary::{Glossary, Pos, Sense, VForm};
use super::inflect;
use super::lex::Tok;

#[derive(Debug, Clone)]
enum Item {
    Word(Sense, Pos),
    Keep(String),
    Punct(char),
}

/// Pedaço da saída.
pub enum Out { Text(String), Punct(char) }

pub struct Clause<'g> { pub g: &'g Glossary, pub source: &'g str, pub target: &'g str, pub force_part: bool }

/// Grupo nominal: o núcleo e o que o acompanha.
#[derive(Default)]
struct Group {
    det: Vec<Sense>,
    counts: Vec<String>,
    mods: Vec<(Item, Pos)>,
    head: Option<Item>,
    of: Option<Box<Group>>,
    pred: Vec<Sense>,
}

impl Clause<'_> {
    fn pos(&self, s: &Sense) -> Pos { self.g.entries[s.concept].pos }

    /// Classe mais provável de uma palavra ambígua, pelo que vem antes e depois.
    fn choose(&self, senses: &[Sense], prev: Option<Pos>, next: Option<&Tok>) -> Sense {
        let has = |p: Pos| senses.iter().copied().find(|s| self.pos(s) == p);
        let first = senses[0];
        if senses.iter().all(|s| self.pos(s) == self.pos(&first)) { return first; }
        if let Some(s) = senses.iter().copied().find(|s| s.lemma && self.pos(s) != Pos::Verb && self.pos(s) != Pos::Noun) { return s; }
        let verb = has(Pos::Verb);
        let noun = has(Pos::Noun);
        let next_nominal = match next {
            Some(Tok::Keep(_) | Tok::Unknown(_)) => true,
            Some(Tok::Word { senses, .. }) => senses.iter().any(|s| matches!(self.pos(s), Pos::Noun | Pos::Det | Pos::Adj)),
            _ => false,
        };
        let pick = match prev {
            Some(Pos::Det | Pos::Adj) => noun.or_else(|| has(Pos::Adj)),
            Some(Pos::Verb) => noun.or_else(|| has(Pos::Adj)),
            // depois de um substantivo, uma forma flexionada de verbo o descreve ("File saved")
            Some(Pos::Noun) => senses.iter().copied().find(|s| self.pos(s) != Pos::Noun && !s.lemma).or(noun),
            Some(Pos::Prog | Pos::Perf) => verb,
            _ if next_nominal => verb,
            None => verb.or(noun),
            _ => verb.or(noun),
        };
        pick.unwrap_or(first)
    }

    /// Resolve classes e absorve os marcadores de aspecto (正在, 已, 中).
    fn items(&self, toks: &[Tok]) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        let mut aspect: Option<VForm> = None;
        for (i, t) in toks.iter().enumerate() {
            match t {
                Tok::Punct(c) => out.push(Item::Punct(*c)),
                Tok::Keep(s) | Tok::Unknown(s) => out.push(Item::Keep(s.clone())),
                Tok::Word { senses, .. } => {
                    let prev = match out.last() { Some(Item::Word(_, p)) => Some(*p), _ => aspect.map(|_| Pos::Prog) };
                    let mut s = self.choose(senses, prev, toks.get(i + 1));
                    let pos = self.pos(&s);
                    match pos {
                        Pos::Prog => aspect = Some(VForm::Ger),
                        Pos::Perf => aspect = Some(VForm::Part),
                        Pos::After => { if let Some(Item::Word(v, Pos::Verb)) = out.last_mut() { v.form = VForm::Ger; } }
                        Pos::Particle | Pos::Measure => {}
                        _ => {
                            if pos == Pos::Verb { if let Some(a) = aspect.take() { s.form = a; } }
                            out.push(Item::Word(s, pos));
                        }
                    }
                }
            }
        }
        out
    }

    fn noun_first(&self) -> bool { matches!(self.source, "pt" | "es") }

    /// Lê um grupo nominal a partir de `i`; devolve onde parou.
    fn group(&self, items: &[Item], mut i: usize) -> Option<(Group, usize)> {
        let mut g = Group::default();
        let mut run: Vec<(Item, Pos)> = Vec::new();
        let start = i;
        while let Some(it) = items.get(i) {
            match it {
                Item::Word(s, Pos::Det) => { if !run.is_empty() { break; } g.det.push(*s); }
                Item::Word(_, p @ (Pos::Noun | Pos::Adj)) => run.push((it.clone(), *p)),
                Item::Keep(k) => {
                    let counts = run.is_empty() && (k.starts_with('{') || k.chars().all(|c| c.is_ascii_digit()));
                    if counts { g.counts.push(k.clone()); } else { run.push((it.clone(), Pos::Phrase)); }
                }
                // "o arquivo modificado", "Modified files": particípio junto do núcleo
                Item::Word(s, Pos::Verb) if s.form == VForm::Part && !self.noun_first() && matches!(items.get(i + 1), Some(Item::Word(_, Pos::Noun | Pos::Adj))) => run.push((it.clone(), Pos::Adj)),
                _ => break,
            }
            i += 1;
        }
        let nouns = |r: &(Item, Pos)| r.1 == Pos::Noun;
        let head = if self.noun_first() { run.iter().position(nouns) } else { run.iter().rposition(nouns) }
            .or_else(|| run.iter().rposition(|r| r.1 == Pos::Phrase));
        // "未保存的更改": adjetivo + 的 qualifica o que vem depois, não é posse
        if self.source == "zh" && head.is_none() && !run.is_empty() && run.iter().all(|r| r.1 == Pos::Adj) && matches!(items.get(i), Some(Item::Word(_, Pos::Of))) {
            if let Some((mut other, end)) = self.group(items, i + 1) {
                run.append(&mut other.mods);
                other.mods = run;
                other.det.splice(0..0, g.det);
                return Some((other, end));
            }
        }
        match head {
            Some(h) => {
                let item = run.remove(h).0;
                // "Update available": o que vem depois do núcleo, numa língua de núcleo final, é predicado
                g.head = Some(item);
                g.mods = run;
            }
            None if !g.counts.is_empty() && run.is_empty() => g.head = g.counts.pop().map(Item::Keep),
            None => return None,
        }
        // predicados (particípio, "não encontrado") depois do grupo
        while let Some(it) = items.get(i) {
            match it {
                Item::Word(s, Pos::Post) => g.pred.push(*s),
                Item::Word(s, Pos::Verb) if s.form == VForm::Part => g.pred.push(*s),
                Item::Word(s, Pos::Adj) if !self.noun_first() => g.pred.push(*s),
                _ => break,
            }
            i += 1;
        }
        // "A of B" / "A de B"; no chinês a ordem é inversa ("B 的 A")
        if matches!(items.get(i), Some(Item::Word(_, Pos::Of))) {
            if let Some((mut other, end)) = self.group(items, i + 1) {
                if self.source == "zh" { other.of = Some(Box::new(g)); return Some((other, end)); }
                g.of = Some(Box::new(other));
                return Some((g, end));
            }
        }
        (i > start).then_some((g, i))
    }

    fn word(&self, s: &Sense) -> Option<String> { self.g.form(s.concept, self.target).map(|f| f.text.clone()) }

    /// Verbo ou particípio na forma pedida, concordando com o núcleo.
    fn verb(&self, s: &Sense, form: VForm, fem: bool, many: bool) -> Option<String> {
        let f = self.g.form(s.concept, self.target)?;
        if self.target == "zh" {
            let mark = match form { VForm::Ger => "正在", VForm::Part => "已", _ => "" };
            return Some(format!("{mark}{}", f.text));
        }
        Some(match form {
            VForm::Base => f.text.clone(),
            VForm::Part => inflect::agree(self.target, &f.part.clone().unwrap_or_else(|| inflect::participle(self.target, &f.text)), fem, many),
            VForm::Ger => f.ger.clone().unwrap_or_else(|| inflect::gerund(self.target, &f.text)),
            VForm::Third => inflect::third(self.target, &f.text),
        })
    }

    /// Adjetivo, particípio ou predicado concordando.
    fn quality(&self, s: &Sense, fem: bool, many: bool) -> Option<String> {
        if self.pos(s) == Pos::Verb { return self.verb(s, VForm::Part, fem, many); }
        self.word(s).map(|w| inflect::agree(self.target, &w, fem, many))
    }

    fn determiner(&self, s: &Sense, fem: bool, many: bool) -> Option<String> {
        let w = self.word(s)?;
        let pick = |m: &str, f: &str, mp: &str, fp: &str| Some(match (fem, many) { (false, false) => m, (true, false) => f, (false, true) => mp, (true, true) => fp }.to_string());
        match (self.target, w.as_str()) {
            ("pt", "o") => pick("o", "a", "os", "as"),
            ("es", "el") => pick("el", "la", "los", "las"),
            ("pt", "um") => pick("um", "uma", "uns", "umas"),
            ("es", "un") => pick("un", "una", "unos", "unas"),
            ("pt", "todos") => pick("todos o", "toda a", "todos os", "todas as"),
            ("es", "todos") => pick("todo el", "toda la", "todos los", "todas las"),
            ("pt", "sem" | "em" | "de") | ("es", "sin") => Some(w),
            _ => Some(inflect::agree(self.target, w.trim_end_matches('s'), fem, many)),
        }
    }

    /// (texto, feminino, plural) de um grupo.
    fn write(&self, gr: &Group, in_of: bool) -> Option<(String, bool, bool)> {
        let plural_det = gr.det.iter().any(|d| d.concept < self.g.entries.len() && self.g.form(d.concept, "en").is_some_and(|f| matches!(f.text.as_str(), "all" | "no" | "these" | "some")));
        let counted = gr.counts.iter().any(|c| c != "1");
        let (head, fem, many) = match gr.head.as_ref()? {
            Item::Keep(k) => (k.clone(), false, false),
            Item::Word(s, _) => {
                let e = &self.g.entries[s.concept];
                let f = self.g.form(s.concept, self.target)?;
                let bare_zh = self.source == "zh" && e.many && !in_of && gr.counts.is_empty();
                let many = s.many || counted || plural_det || bare_zh;
                let text = if many && self.target != "zh" { f.plural.clone().unwrap_or_else(|| inflect::plural(self.target, &f.text)) } else { f.text.clone() };
                (text, f.fem, many)
            }
            Item::Punct(_) => return None,
        };
        let romance = matches!(self.target, "pt" | "es");
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut de = Vec::new();
        for (m, p) in &gr.mods {
            match m {
                Item::Keep(k) => if romance { after.push(k.clone()) } else { before.push(k.clone()) },
                Item::Word(s, _) if *p == Pos::Noun => {
                    let f = self.g.form(s.concept, self.target)?;
                    let t = if s.many { f.plural.clone().unwrap_or_else(|| inflect::plural(self.target, &f.text)) } else { f.text.clone() };
                    if romance { de.push(format!("de {t}")) } else { before.push(t) }
                }
                Item::Word(s, _) => {
                    let t = self.quality(s, fem, many)?;
                    if romance && !self.g.entries[s.concept].front { after.push(t) } else { before.push(t) }
                }
                Item::Punct(_) => {}
            }
        }
        // "git commit message" -> "mensagem de commit de git"
        if !self.noun_first() { de.reverse(); }
        let mut parts: Vec<String> = Vec::new();
        for d in &gr.det { parts.push(self.determiner(d, fem, many)?); }
        parts.extend(gr.counts.iter().cloned());
        let of = match &gr.of { Some(o) => Some((self.write(o, true)?.0, !o.det.is_empty())), None => None };
        if self.target == "zh" { if let Some((t, _)) = &of { parts.push(format!("{t}的")); } }
        parts.extend(before);
        parts.push(head);
        parts.extend(after);
        parts.extend(de);
        if let Some((t, _)) = of {
            match self.target {
                "pt" => parts.push(contract(&t, &[("o ", "do "), ("a ", "da "), ("os ", "dos "), ("as ", "das ")])),
                "es" => parts.push(contract(&t, &[("el ", "del ")])),
                "en" => parts.push(format!("of {t}")),
                _ => {}
            }
        }
        for p in &gr.pred { parts.push(self.quality(p, fem, many)?); }
        Some((join(self.target, &parts), fem, many))
    }

    /// `None` = alguma palavra não tem forma no destino.
    pub fn render(&self, toks: &[Tok]) -> Option<Vec<Out>> {
        let items = self.items(toks);
        let mut out = Vec::new();
        let (mut fem, mut many) = (false, false);
        let mut i = 0;
        while i < items.len() {
            // "已提交 3 个文件": o particípio vai para depois do que foi feito
            if self.source == "zh" {
                if let Item::Word(v, Pos::Verb) = &items[i] {
                    if v.form == VForm::Part {
                        if let Some((mut gr, end)) = self.group(&items, i + 1) {
                            gr.pred.push(*v);
                            out.push(Out::Text(self.write(&gr, false)?.0));
                            i = end;
                            continue;
                        }
                    }
                }
            }
            if let Some((gr, end)) = self.group(&items, i) {
                let (t, f, m) = self.write(&gr, false)?;
                (fem, many) = (f, m);
                out.push(Out::Text(t));
                i = end;
                continue;
            }
            match &items[i] {
                Item::Punct(c) => out.push(Out::Punct(*c)),
                Item::Keep(k) => out.push(Out::Text(k.clone())),
                Item::Word(s, p) => out.push(Out::Text(match p {
                    Pos::Verb => self.verb(s, if self.force_part { VForm::Part } else { s.form }, fem, many)?,
                    Pos::Det => self.determiner(s, false, self.target != "zh" && self.word(s).is_some_and(|w| w.ends_with('s')))?,
                    Pos::Adj | Pos::Post => self.quality(s, fem, many)?,
                    _ => self.word(s)?,
                })),
            }
            i += 1;
        }
        Some(out)
    }
}

fn contract(of: &str, table: &[(&str, &str)]) -> String {
    for (art, joined) in table { if let Some(rest) = of.strip_prefix(art) { return format!("{joined}{rest}"); } }
    format!("de {of}")
}

/// Junta palavras; no chinês só há espaço entre trechos latinos.
pub fn join(target: &str, parts: &[String]) -> String {
    let mut s = String::new();
    for p in parts.iter().filter(|p| !p.is_empty()) {
        let glued = target == "zh" && (s.ends_with(super::lex::cjk) || p.starts_with(super::lex::cjk));
        if !s.is_empty() && !glued { s.push(' '); }
        s.push_str(p);
    }
    s
}
