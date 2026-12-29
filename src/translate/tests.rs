//! Testes do motor com um glossário mínimo. O corpus, a lista reservada e a conferência do glossário
//! completo usam a extensão de idiomas (`CED_IDIOMAS_DIR`).

use super::glossary::{self, Glossary, Pos};
use super::*;
use crate::ext::idiomas_dir_tests::idiomas_host;
use std::collections::HashMap;
use std::sync::Arc;

const SMALL: &str = "v|open|abrir|abrir|打开\nv|delete|excluir|eliminar|删除\nn|folder|pasta/f|carpeta/f|文件夹\nn|file|arquivo/m|archivo/m|文件\nd|the|o|el|";

fn words(text: &str) -> Arc<Words> { Arc::new(Words { entries: glossary::parse(text), patterns: Vec::new() }) }

/// As palavras que a extensão registra.
fn full() -> Arc<Words> { idiomas_host().words() }

const CORPUS: &str = include_str!("../../tests/fixtures/corpus.tsv");
const HELDOUT: &str = include_str!("../../tests/fixtures/heldout.tsv");

fn rows(t: &str) -> Vec<[&str; 4]> {
    t.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| {
        let c: Vec<&str> = l.split('|').collect();
        [c[0], c[1], c[2], c[3]]
    }).collect()
}

fn ask(d: &Dictionary, w: &Arc<Words>, source: &str, target: &str, text: &str) -> Option<Answer> {
    let b = Batch { texts: vec![text.to_string()], corpus: Arc::default(), declared: Some(source.into()), target: target.into(), words: w.clone() };
    d.translate(&b).pop().unwrap()
}

/// `-` = tem que ficar o original.
fn hit(d: &Dictionary, w: &Arc<Words>, r: &[&str; 4]) -> Result<(), String> {
    let got = ask(d, w, r[0], r[1], r[2]);
    match (&got, r[3]) {
        (None | Some(Answer::Partial(_)), "-") => Ok(()),
        (Some(Answer::Full(t)), want) if t == want => Ok(()),
        _ => Err(format!("{}>{} {} : esperado {} , saiu {got:?}", r[0], r[1], r[2], r[3])),
    }
}

#[test]
#[ignore = "precisa de CED_IDIOMAS_DIR (a extensão de idiomas fica fora do Ced)"]
fn corpus_translates_as_expected() {
    let (d, w) = (Dictionary::default(), full());
    let all = rows(CORPUS);
    assert!(all.len() >= 60);
    let wrong: Vec<String> = all.iter().filter_map(|r| hit(&d, &w, r).err()).collect();
    assert!(wrong.is_empty(), "{} de {} erradas:\n{}", wrong.len(), all.len(), wrong.join("\n"));
}

/// Só mede: a lista reservada nunca serve de ajuste.
#[test]
#[ignore = "precisa de CED_IDIOMAS_DIR (a extensão de idiomas fica fora do Ced)"]
fn heldout_hit_rate_is_reported() {
    let (d, w) = (Dictionary::default(), full());
    let all = rows(HELDOUT);
    assert!(all.len() >= 20);
    let wrong: Vec<String> = all.iter().filter_map(|r| hit(&d, &w, r).err()).collect();
    println!("LISTA RESERVADA: {}/{} certas\n{}", all.len() - wrong.len(), all.len(), wrong.join("\n"));
}

#[test]
#[ignore = "precisa de CED_IDIOMAS_DIR (a extensão de idiomas fica fora do Ced)"]
fn glossary_is_complete_and_unambiguous() {
    let g = Glossary::new(&full());
    let grammar = |p: Pos| matches!(p, Pos::Prog | Pos::Perf | Pos::After | Pos::Particle | Pos::Measure);
    let mut seen: HashMap<(String, String, u8), (usize, usize)> = HashMap::new();
    for (i, e) in g.entries.iter().enumerate() {
        if !grammar(e.pos) && e.forms.contains_key("zh") || !grammar(e.pos) {
            assert!(e.forms.contains_key("en") && e.forms.contains_key("pt"), "falta en/pt: {e:?}");
        }
        for (lang, forms) in &e.forms {
            for f in forms {
                let slot = seen.entry((lang.clone(), f.text.to_lowercase(), e.pos as u8)).or_insert((i, 0));
                if slot.0 != i { assert!(f.preferred || slot.1 == 1, "«{}» ({lang}) em dois conceitos da mesma classe sem prioridade", f.text); }
                if f.preferred { slot.1 += 1; }
            }
        }
    }
    assert!(g.entries.len() >= 400, "{}", g.entries.len());
}

#[test]
fn detects_the_source_language() {
    let g = Glossary::new(&words(SMALL));
    let d = |t: &[&str]| super::detect::detect(&g, &t.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(d(&["打开文件夹", "删除 Git 分支"]), Some("zh"));
    assert_eq!(d(&["Open folder", "Delete the branch"]), Some("en"));
    assert_eq!(d(&["Abrir carpeta", "Eliminar la rama", "¿Seguro?"]), Some("es"));
    assert_eq!(d(&["Excluir alterações", "Abrir pasta"]), Some("pt"));
    assert_eq!(d(&["123", "{0}"]), None);
}

#[test]
fn placeholders_code_and_names_stay() {
    let (d, w) = (Dictionary::default(), words(SMALL));
    assert_eq!(ask(&d, &w, "zh", "en", "打开 {name}"), Some(Answer::Full("Open {name}".into())));
    assert_eq!(ask(&d, &w, "zh", "en", "删除 `rm -rf`"), Some(Answer::Full("Delete `rm -rf`".into())));
    assert_eq!(ask(&d, &w, "en", "en", "Open folder"), None, "mesmo idioma: nada a fazer");
    assert_eq!(ask(&d, &w, "zh", "pt", "打开文件夹"), Some(Answer::Full("Abrir pasta".into())));
}

#[test]
fn without_words_nothing_is_translated() {
    let (d, w) = (Dictionary::default(), Arc::default());
    for t in ["打开文件夹", "删除 {0}"] { assert_eq!(ask(&d, &w, "zh", "pt", t), None, "{t}"); }
}

#[test]
fn hostile_input_is_fast_and_safe() {
    let (d, w) = (Dictionary::default(), words(SMALL));
    let t = std::time::Instant::now();
    for s in ["开".repeat(100_000), "{0}".repeat(2000), "a\u{7}b".into(), "文件".repeat(150), "删除".repeat(150), "file ".repeat(60), "?????".into(), "¿¡".into(), "{".repeat(300), "`".into()] {
        for (from, to) in [("zh", "pt"), ("en", "pt"), ("es", "zh")] { let _ = ask(&d, &w, from, to, &s); }
    }
    assert_eq!(ask(&d, &w, "zh", "pt", &"开".repeat(100_000)), None, "longo demais");
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

#[test]
fn a_later_word_does_not_take_an_earlier_one() {
    let d = Dictionary::default();
    let w = words(&format!("{SMALL}\nn|file|TRAMBOLHO||文件"));
    assert_eq!(ask(&d, &w, "zh", "pt", "删除文件"), Some(Answer::Full("Excluir arquivo".into())));
}

#[test]
#[ignore = "benchmark com CED_IDIOMAS_DIR: cargo test --release -- --ignored translate_bench --nocapture"]
fn translate_bench() {
    let w = full();
    let d = Dictionary::default();
    let t = std::time::Instant::now();
    let _ = Glossary::new(&w);
    let load = t.elapsed();
    let all = rows(CORPUS);
    let t = std::time::Instant::now();
    for _ in 0..20 { for r in &all { let _ = ask(&d, &w, r[0], r[1], r[2]); } }
    println!("índice do glossário: {load:?}; por texto: {:?}", t.elapsed() / (20 * all.len() as u32));
}

/// "未保存的文件" saía como posse ("Não salvo de arquivo").
#[test]
fn chinese_adjective_with_de_qualifies_the_noun() {
    let (d, w) = (Dictionary::default(), words(&format!("{SMALL}\na|unsaved|não salvo|sin guardar|未保存\no|of|de|de|的")));
    assert_eq!(ask(&d, &w, "zh", "pt", "未保存的文件"), Some(Answer::Full("Arquivo não salvo".into())));
}
