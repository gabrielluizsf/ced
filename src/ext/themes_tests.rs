use super::manifest::{self, Risk};
use super::themes::unreadable;
use super::*;
use crate::{theme, theme_list};

/// O exemplo do README é o próprio teste: se deixar de funcionar, falha aqui.
fn example() -> String {
    let doc = include_str!("../../README.md");
    let at = doc.find("### A theme as an extension").unwrap();
    doc[at..].split("```json").nth(1).unwrap().split("```").next().unwrap().to_string()
}

fn host(json: &str) -> ExtHost {
    let mut h = ExtHost::new();
    h.add(manifest::parse(json).unwrap(), "", HashMap::new(), false, None, None);
    h
}

#[test]
fn a_theme_needs_only_the_manifest() {
    let m = manifest::parse(&example()).unwrap();
    assert!(m.main.is_empty() && m.permissions.max_risk() == Risk::Info);
    let h = host(&example());
    assert_eq!(h.infos()[0].state, State::Active);
    theme_list::set_extra(&h.themes());
    let t = theme::theme_find("sunset/sunset");
    assert_eq!((t.name, t.bg, t.kw, theme_list::all().len()), ("Sunset", "#1a1020", "#ff8a5c", 8));
    theme_list::set_extra(&h.themes());
    assert!(std::ptr::eq(t, theme::theme_find("sunset/sunset")), "recarregar não cria outro");
    theme_list::set_extra(&host(&example().replace("#1a1020", "#1a1021")).themes());
    assert_ne!(t.key(), theme::theme_find("sunset/sunset").key(), "cores novas valem mesmo com o id igual");
    theme_list::set_extra(&[]);
    assert_eq!(theme::theme_find("sunset/sunset").id, "phosphor");
}

#[test]
fn syntax_colors_are_optional() {
    let mut v: Value = serde_json::from_str(&example()).unwrap();
    for k in ["keyword", "string", "number", "comment", "type", "function"] { v["themes"][0]["colors"].as_object_mut().unwrap().remove(k); }
    let m = manifest::parse(&v.to_string()).unwrap();
    assert_eq!((m.themes[0].colors[8].as_str(), m.themes[0].colors[13].as_str()), ("#ff8a5c", "#ffe9dc"));
}

#[test]
fn bad_themes_are_refused_with_the_reason() {
    let ok = example();
    let bad = |from: &str, to: &str| { assert!(ok.contains(from), "{from}"); manifest::parse(&ok.replace(from, to)).unwrap_err() };
    assert!(bad("\"text\": \"#ffe9dc\"", "\"text\": \"#24162d\"").contains("«text» cannot be read"), "esconderia as permissões pedidas");
    assert!(bad("\"error\": \"#ff5c7a\"", "\"error\": \"#1a1020\"").contains("«error»"));
    assert!(bad("\"#ffe9dc\"", "\"red\"").contains("must look like"));
    assert!(bad("\"accent2\": \"#ffc857\",", "").contains("«accent2» is missing"));
    assert!(bad("\"comment\"", "\"coment\"").contains("unknown color «coment»"));
    assert!(bad("[\"theme\"]", "[]").contains("requires"));
    assert!(bad("\"id\": \"sunset\", \"name\": \"Sunset\",\n    \"colors\"", "\"id\": \"../x\", \"name\": \"S\",\n    \"colors\"").contains("id is invalid"));
}

#[test]
fn a_blocked_extension_brings_no_theme() {
    let mut h = ExtHost::new();
    h.add(manifest::parse(&example()).unwrap(), "", HashMap::new(), false, None, Some(super::State::Blocked("sem consentimento".into())));
    assert!(h.themes().is_empty());
}

#[test]
fn the_built_in_themes_follow_the_same_rule() {
    for t in &theme::THEMES { assert_eq!(unreadable(&t.colors()), None, "{}", t.id); }
}

/// O tema escolhido é lido antes das extensões: tem que valer quando elas carregam, e sobreviver sem elas.
#[test]
fn the_choice_survives_until_the_extension_loads() {
    let d = std::env::temp_dir().join(format!("ced-theme-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("settings.ini");
    std::fs::write(&f, "[ui]\ntheme=sunset/sunset\n").unwrap();
    let mut a = crate::app::App::new(eframe::egui::Context::default(), crate::settings::Settings::load(&f));
    a.save_settings();
    assert_eq!((a.theme.id, a.s.theme.as_str()), ("phosphor", "sunset/sunset"));
    theme_list::set_extra(&host(&example()).themes());
    a.refresh_theme();
    assert_eq!(a.theme.id, "sunset/sunset");
    assert!(a.asked("theme", &serde_json::json!({"name": "nada"})).unwrap_err().contains("sunset/sunset"));
    std::fs::remove_dir_all(d).unwrap();
}
