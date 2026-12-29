//! Flexões regulares de inglês, português e espanhol. As irregulares vêm escritas no glossário.

fn vowel(c: char) -> bool { "aeiouáéíóúâêôãõ".contains(c) }

fn cut(w: &str, n: usize) -> &str { let i = w.char_indices().rev().nth(n - 1).map_or(0, |x| x.0); &w[..i] }

/// Flexiona só a primeira palavra em "X de Y"; nas outras, a última.
fn on_word(w: &str, f: impl Fn(&str) -> String) -> String {
    if let Some((a, b)) = w.split_once(" de ") { return format!("{} de {b}", f(a)); }
    match w.rsplit_once(' ') { Some((a, b)) => format!("{a} {}", f(b)), None => f(w) }
}

pub fn plural(lang: &str, word: &str) -> String {
    match lang {
        "en" => on_en(word),
        "pt" => on_word(word, |w| {
            if w.ends_with("ão") { format!("{}ões", cut(w, 2)) }
            else if w.ends_with('s') || w.ends_with('x') { w.to_string() }
            else if w.ends_with('m') { format!("{}ns", cut(w, 1)) }
            else if w.ends_with("al") { format!("{}ais", cut(w, 2)) }
            else if w.ends_with("el") { format!("{}éis", cut(w, 2)) }
            else if w.ends_with("il") { format!("{}is", cut(w, 1)) }
            else if w.ends_with('r') || w.ends_with('z') { format!("{w}es") }
            else { format!("{w}s") }
        }),
        "es" => on_word(word, |w| {
            if w.ends_with("ión") { format!("{}iones", cut(w, 3)) }
            else if w.ends_with('s') { w.to_string() }
            else if w.ends_with('z') { format!("{}ces", cut(w, 1)) }
            else if w.chars().last().is_some_and(vowel) { format!("{w}s") }
            else { format!("{w}es") }
        }),
        _ => word.to_string(),
    }
}

fn on_en(w: &str) -> String {
    let consonant_y = w.ends_with('y') && !cut(w, 1).chars().last().is_some_and(vowel);
    if consonant_y { format!("{}ies", cut(w, 1)) }
    else if ["s", "x", "ch", "sh"].iter().any(|s| w.ends_with(s)) { format!("{w}es") }
    else { format!("{w}s") }
}

/// Adjetivo concordando em gênero e número (pt/es). Locuções com preposição não variam.
pub fn agree(lang: &str, adj: &str, fem: bool, many: bool) -> String {
    if !matches!(lang, "pt" | "es") || ["em ", "en ", "sem ", "sin ", "de ", "somente "].iter().any(|p| adj.starts_with(p)) { return adj.to_string(); }
    let (head, last) = match adj.rsplit_once([' ', '-']) { Some((_, l)) => adj.split_at(adj.len() - l.len()), None => ("", adj) };
    let mut w = last.to_string();
    if fem && w.ends_with('o') { w.pop(); w.push('a'); }
    else if fem && w.ends_with("or") && w != "anterior" && w != "maior" { w.push('a'); }
    if many { w = plural(lang, &w); }
    format!("{head}{w}")
}

fn verb_on_first(v: &str, f: impl Fn(&str) -> String) -> String {
    match v.split_once(' ') { Some((a, b)) => format!("{} {b}", f(a)), None => f(v) }
}

pub fn participle(lang: &str, inf: &str) -> String {
    match lang {
        "en" => verb_on_first(inf, |v| {
            if v.ends_with('e') { format!("{v}d") }
            else if v.ends_with('y') && !cut(v, 1).chars().last().is_some_and(vowel) { format!("{}ied", cut(v, 1)) }
            else { format!("{v}ed") }
        }),
        "pt" | "es" => verb_on_first(inf, |v| {
            if v.ends_with("ar") { format!("{}ado", cut(v, 2)) }
            else if v.ends_with("er") || v.ends_with("ir") { format!("{}{}", cut(v, 2), if lang == "es" && v.ends_with("er") && cut(v, 2).ends_with(['a', 'e']) { "ído" } else { "ido" }) }
            else { v.to_string() }
        }),
        _ => inf.to_string(),
    }
}

pub fn gerund(lang: &str, inf: &str) -> String {
    match lang {
        "en" => verb_on_first(inf, |v| if v.ends_with('e') && !v.ends_with("ee") { format!("{}ing", cut(v, 1)) } else { format!("{v}ing") }),
        "pt" => verb_on_first(inf, |v| if v.ends_with('r') { format!("{}ndo", cut(v, 1)) } else { v.to_string() }),
        "es" => verb_on_first(inf, |v| {
            if v.ends_with("ar") { format!("{}ando", cut(v, 2)) }
            else if v.ends_with("er") || v.ends_with("ir") { format!("{}iendo", cut(v, 2)) }
            else { v.to_string() }
        }),
        _ => inf.to_string(),
    }
}

/// Terceira pessoa do singular no presente.
pub fn third(lang: &str, inf: &str) -> String {
    match lang {
        "en" => verb_on_first(inf, on_en),
        "pt" | "es" => verb_on_first(inf, |v| {
            if v.ends_with("ar") { format!("{}a", cut(v, 2)) }
            else if v.ends_with("er") || v.ends_with("ir") { format!("{}e", cut(v, 2)) }
            else { v.to_string() }
        }),
        _ => inf.to_string(),
    }
}
