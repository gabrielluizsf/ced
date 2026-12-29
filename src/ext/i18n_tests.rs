//! Idiomas vindos de extensões: permissão, validação, troca e escolha salva.

use super::*;
use crate::i18n::tr;
use serde_json::json;

const LANG: &str = r#"{"id":"l","name":"L","permissions":{"ui":["language","panel"]},"modifies":["languages"]}"#;
const PT: &str = "ced.i18n.register({id:'pt',name:'Português',strings:{'Open':'Abrir','Hi {n}':'Oi {n}'}});";

fn host(manifest_json: &str, code: &str) -> ExtHost {
    let mut h = ExtHost::new();
    h.add(manifest::parse(manifest_json).unwrap(), code, HashMap::new(), false, None, None);
    h
}

fn eval(h: &mut ExtHost, id: &str, code: &str) -> String { call_str(h.ctx_of(id).unwrap(), code).unwrap() }

/// Devolve o motivo da recusa, ou "ok".
fn attempt(h: &mut ExtHost, code: &str) -> String {
    eval(h, "l", &format!("(function(){{ try {{ {code}; return 'ok'; }} catch (e) {{ return String(e.message); }} }})()"))
}

#[test]
fn without_the_permission_nothing_is_registered_or_switched() {
    let mut h = host(r#"{"id":"l","name":"L","permissions":{},"modifies":["x"]}"#, "");
    for call in ["ced.i18n.register({id:'pt',name:'P',strings:{Open:'Abrir'}})", "ced.i18n.set('en')", "ced.i18n.registerGlossary({entries:[{pos:'n',en:'a'}]})"] {
        assert!(attempt(&mut h, call).contains("ui:\"language\""), "{call}");
    }
    assert_eq!(h.langs.borrow().list().len(), 1);
    assert!(h.langs.borrow().words().entries.is_empty());
    assert!(h.take_outs().is_empty());
    assert_eq!(eval(&mut h, "l", "ced.i18n.t('Open') + ' ' + ced.i18n.current()"), "Open en", "consultar não exige permissão");
}

#[test]
fn bad_dictionaries_are_rejected() {
    let mut h = host(LANG, "");
    let big = format!("ced.i18n.register({{id:'xx',name:'X',strings:{{a:'{}'}}}})", "b".repeat(3000));
    for call in [
        "ced.i18n.register({id:'en',name:'Mine',strings:{}})", "ced.i18n.register({id:'x!',name:'X',strings:{}})",
        "ced.i18n.register({id:'xx',name:'',strings:{}})", "ced.i18n.register({id:'xx',name:'English',strings:{}})",
        "ced.i18n.register({id:'xx',name:'X',strings:{a:1}})", "ced.i18n.register({id:'xx',name:'X',strings:{'{n} items':'itens'}})",
        "ced.i18n.register({id:'xx',name:'X',strings:{a:'b\\u0007'}})", "ced.i18n.register({id:'xx',name:'X',strings:{a:'b\\u202e'}})",
        "ced.i18n.register({id:'xx',name:'X',strings:{a:'b\\nc'}})", big.as_str(),
        "ced.i18n.registerGlossary({})", "ced.i18n.registerGlossary({entries:[{pos:'zz',en:'a'}]})",
        "ced.i18n.registerGlossary({entries:[{pos:'n',en:'{a}'}]})", "ced.i18n.registerGlossary({entries:[{pos:'n',en:';'}]})",
        "ced.i18n.registerGlossary({patterns:[{en:'a {Y}'}]})", "ced.i18n.registerGlossary({patterns:[{xx:'a {X}'}]})",
    ] {
        let why = attempt(&mut h, call);
        assert!(why.starts_with("language"), "{call}: {why}");
    }
    assert!(attempt(&mut h, "for (var i = 0; i < 40; i++) ced.i18n.register({id:'x'+i,name:'X'+i,strings:{}})").contains("too many"));
    let many = "var e = []; for (var i = 0; i < 2001; i++) e.push({pos:'n',en:'w'+i}); ced.i18n.registerGlossary({entries:e})";
    assert!(attempt(&mut h, many).contains("too many"));
}

#[test]
fn switching_applies_at_once_and_is_reported() {
    let code = format!("{PT} ced.ui.registerPanel({{id:'p', get title() {{ return ced.i18n.t('Open'); }}, render: function(){{ return ced.text(ced.i18n.t('Hi {{n}}', {{n: '{{n}}x'}})); }}}});");
    let mut h = host(LANG, &code);
    assert_eq!((tr("Open"), h.panels()[0].title.as_str()), ("Open", "Open"));
    assert_eq!(attempt(&mut h, "ced.i18n.set('pt')"), "ok");
    assert_eq!(h.take_outs(), [Out::SetLanguage("pt".into())]);
    assert_eq!((tr("Open"), h.panels()[0].title.as_str()), ("Abrir", "Abrir"));
    assert_eq!(h.render("l/p", &HashMap::new()).unwrap()["text"], json!("Oi {n}x"), "uma passada só");
    assert!(attempt(&mut h, "ced.i18n.set('zz')").contains("unknown"));
    assert_eq!(attempt(&mut h, "ced.i18n.set('en')"), "ok");
    h.take_outs();
    assert_eq!((tr("Open"), h.panels()[0].title.as_str()), ("Open", "Open"));
}

#[test]
fn saved_choice_waits_for_the_extension() {
    let mut h = ExtHost::new();
    h.set_language("pt");
    assert_eq!((h.langs.borrow().current(), tr("Open")), ("en", "Open"), "sem a extensão: inglês");
    h.add(manifest::parse(LANG).unwrap(), PT, HashMap::new(), false, None, None);
    assert_eq!((h.langs.borrow().current(), tr("Open")), ("pt", "Abrir"), "ao registrar, vale a escolha salva");
    h.clear();
    assert_eq!((h.langs.borrow().current(), tr("Open")), ("en", "Open"), "extensão removida");
    h.add(manifest::parse(LANG).unwrap(), PT, HashMap::new(), false, None, None);
    assert_eq!(tr("Open"), "Abrir", "voltou");
    h.set_language("de");
    assert_eq!((h.langs.borrow().current(), tr("Open")), ("en", "Open"));
}

#[test]
fn an_extension_cannot_switch_while_loading() {
    let mut h = host(LANG, &format!("{PT} ced.i18n.set('pt');"));
    assert!(matches!(h.infos()[0].state, State::Failed(_)));
    assert_eq!(h.langs.borrow().list().len(), 1, "quem falhou não deixa idioma para trás");
    assert!(h.take_outs().is_empty());
}
