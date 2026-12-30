use super::*;
use crate::ext::{bundled, file_icons, manifest, ExtHost, State};
use std::collections::HashMap;

fn host(stopped: Option<State>) -> ExtHost {
    let b = bundled::EXTENSIONS.iter().find(|b| b.id == "icons").unwrap();
    let mut h = ExtHost::new();
    h.add(manifest::parse(b.manifest).unwrap(), "", b.assets(), true, None, stopped);
    h
}

#[test]
fn every_language_of_ced_has_a_logo_that_can_be_seen_in_every_theme() {
    use resvg::usvg::{Options, Tree, TreeParsing};
    let icons = host(None).file_icons();
    for end in crate::lang::LANGS.iter().flat_map(|l| l.exts.split(' ')) {
        let svg = icons.get(&end[1..]).unwrap_or_else(|| panic!("{end} sem logo"));
        let mut pm = resvg::tiny_skia::Pixmap::new(64, 64).unwrap();
        resvg::Tree::from_usvg(&Tree::from_data(svg.as_bytes(), &Options::default()).unwrap()).render(resvg::tiny_skia::Transform::from_scale(0.5, 0.5), &mut pm.as_mut());
        let solid: Vec<_> = pm.data().chunks(4).filter(|p| p[3] > 200).collect();
        assert!(solid.len() > 150, "{end}: só {} pixels", solid.len());
        for t in crate::theme::THEMES {
            let seen = solid.iter().filter(|p| crate::theme::contrast(&format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]), t.bg) > 1.4).count();
            // um logo claro pode se destacar só pelas letras dele (JavaScript no tema claro)
            assert!(seen * 8 > solid.len(), "{end} some no tema {}: {seen} de {}", t.id, solid.len());
        }
    }
}

#[test]
fn the_logo_follows_the_file_name_and_the_extension() {
    set(host(None).file_icons());
    let same = |a: &str, b: &str| logo(a).unwrap().0 == logo(b).unwrap().0;
    assert!(same("/x/a.rs", "/y/B.RS") && same("/x/a.jsx", "/x/a.tsx") && !same("/x/a.c", "/x/a.cpp"));
    assert!(logo("/x/rs").is_none() && logo("/x.rs/notas").is_none() && logo("/x/a.txt").is_none());
    set(host(Some(State::Off)).file_icons());
    assert!(logo("/x/a.rs").is_none(), "desligada: voltam as letras");
}

#[test]
fn only_simple_drawings_reach_the_screen() {
    let svg = |x: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\">{x}</svg>");
    assert!(file_icons::safe(&svg("<g><path d=\"M0 0h9v9z\"/></g>")).is_ok());
    for bad in ["<image href=\"/etc/passwd\"/>", "<use href=\"#a\"/>", "<text>a</text>", "<style>a{}</style>", "<filter id=\"a\"/>", "<script/>", "<g>"] { assert!(file_icons::safe(&svg(bad)).is_err(), "{bad}"); }
    assert!(file_icons::safe(&format!("<!DOCTYPE a [<!ENTITY b \"c\">]>{}", svg("&b;"))).is_err());
    assert!(file_icons::safe(&svg(&" ".repeat(70_000))).is_err());
    // o ruim não aparece, e os outros continuam
    let m = manifest::parse(r#"{"id":"a","name":"A","permissions":{"ui":["icons"]},"modifies":["x"],"icons":{"aa":"a.svg","bb":"b.svg","cc":"falta.svg"}}"#).unwrap();
    let mut h = ExtHost::new();
    h.add(m, "", HashMap::from([("a.svg".to_string(), svg("<path d=\"M0 0\"/>")), ("b.svg".to_string(), svg("<image/>"))]), false, None, None);
    assert_eq!(h.file_icons().into_keys().collect::<Vec<_>>(), ["aa"]);
}

#[test]
fn a_bad_list_is_refused() {
    let with = |ui: &str, icons: &str| manifest::parse(&format!(r#"{{"id":"a","name":"A","permissions":{{"ui":[{ui}]}},"modifies":["x"],"icons":{icons}}}"#));
    assert!(with(r#""icons""#, r#"{"rs":"a.svg"}"#).unwrap().main.is_empty());
    assert!(with("", r#"{"rs":"a.svg"}"#).unwrap_err().contains("requires"));
    for bad in [r#"{".rs":"a.svg"}"#, r#"{"RS":"a.svg"}"#, r#"{"rs":"../a.svg"}"#, r#"{"rs":"a.png"}"#, r#"{"rs":1}"#, "[]"] { assert!(with(r#""icons""#, bad).is_err(), "{bad}"); }
}
