//! Editar uma extensão muda a que está em uso, sem nunca ganhar permissão sozinha.
use super::*;
use install::{commit, package_from_dir};
use registry::Registry;

struct Rig { base: PathBuf, src: PathBuf, ext: PathBuf, reg: Registry }

const MJ: &str = r#"{"id":"demo","name":"Demo","permissions":{"ui":["panel"]},"modifies":["x"]}"#;
fn code(text: &str) -> String { format!("ced.ui.registerPanel({{ id: 'p', title: 'P', render: () => ced.text('{text}') }});") }

impl Rig {
    fn new(n: &str) -> Rig {
        let base = std::env::temp_dir().join(format!("ced-live-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, ext) = (base.join("src"), base.join("extensions"));
        std::fs::create_dir_all(&src).unwrap();
        let mut r = Rig { reg: Registry::load(&base.join("reg.json")), base, src, ext };
        r.edit("extension.json", MJ);
        r.edit("index.ts", &code("um"));
        commit(&package_from_dir(&r.src).unwrap(), &mut r.reg, &r.ext).unwrap();
        r
    }
    fn edit(&self, name: &str, text: &str) { std::fs::write(self.src.join(name), text).unwrap(); }
    fn shown(&self) -> String {
        let mut h = ExtHost::new();
        h.load_all(&self.ext, &self.reg);
        h.render("demo/p", &HashMap::new()).map(|v| v["text"].as_str().unwrap().to_string()).unwrap_or_default()
    }
}
impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.base); } }

#[test]
fn editing_the_source_folder_updates_the_installed_extension() {
    let mut r = Rig::new("edit");
    let before = live::print(&r.ext, None);
    let s = live::sync(&r.ext, &mut r.reg);
    assert!(s.ask.is_empty() && s.errors.is_empty());
    assert_eq!(before, live::print(&r.ext, None), "sem mudança, nada a recarregar");
    r.edit("index.ts", &code("dois"));
    live::sync(&r.ext, &mut r.reg);
    assert_ne!(before, live::print(&r.ext, None));
    assert_eq!(r.shown(), "dois");
    let w = live::watched(&r.ext, &r.reg, None);
    assert!(w.contains(&r.src) && w.contains(&r.ext.join("demo")) && w.contains(&r.ext));
}

#[test]
fn a_half_written_file_keeps_the_version_that_works() {
    let mut r = Rig::new("broken");
    r.edit("index.ts", "const = ;");
    assert_eq!(live::sync(&r.ext, &mut r.reg).errors[0].0, "demo");
    assert_eq!(r.shown(), "um");
    // editada direto na pasta instalada
    let old = live::print(&r.ext, None);
    std::fs::write(r.ext.join("demo/index.ts"), "const = ;").unwrap();
    assert_eq!(live::broken(&old, &live::print(&r.ext, None)).unwrap().0, "demo");
    std::fs::write(r.ext.join("demo/index.ts"), code("três")).unwrap();
    assert!(live::broken(&old, &live::print(&r.ext, None)).is_none());
}

#[test]
fn edits_made_in_the_installed_copy_are_not_overwritten() {
    let mut r = Rig::new("copy");
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(r.ext.join("demo/index.ts"), code("na cópia")).unwrap();
    live::sync(&r.ext, &mut r.reg);
    assert_eq!(r.shown(), "na cópia");
    std::thread::sleep(Duration::from_millis(20));
    r.edit("index.ts", &code("na origem"));
    live::sync(&r.ext, &mut r.reg);
    assert_eq!(r.shown(), "na origem", "a origem mudou depois: vale a mais nova");
}

#[test]
fn new_permissions_wait_for_the_user() {
    let mut r = Rig::new("perms");
    r.edit("extension.json", &MJ.replace(r#""ui":["panel"]"#, r#""ui":["panel"],"exec":["curl"],"workspace":"read""#));
    r.edit("index.ts", &code("dois"));
    let s = live::sync(&r.ext, &mut r.reg);
    assert_eq!(s.ask.len(), 1);
    assert_eq!(r.shown(), "um", "nada é gravado antes do aceite");
}

#[test]
fn another_id_in_the_source_folder_is_ignored() {
    let mut r = Rig::new("id");
    r.edit("extension.json", &MJ.replace("demo", "git"));
    let s = live::sync(&r.ext, &mut r.reg);
    assert!(s.ask.is_empty() && !r.ext.join("git").exists());
    assert_eq!(r.shown(), "um");
}

#[test]
fn a_built_in_extension_can_come_from_a_folder_with_the_same_permissions() {
    let r = Rig::new("dev");
    let dev = r.base.join("dev");
    let b = bundled::EXTENSIONS.iter().find(|b| b.id == "docker").unwrap();
    std::fs::create_dir_all(dev.join("docker")).unwrap();
    std::fs::write(dev.join("docker/index.ts"), code("da pasta").replace("'p'", "'main'")).unwrap();
    let shown = |manifest: &str| {
        std::fs::write(dev.join("docker/extension.json"), manifest).unwrap();
        let mut h = ExtHost::new();
        h.dev = Some(dev.clone());
        h.load_all(&r.ext, &r.reg);
        h.render("docker/main", &HashMap::new()).unwrap().to_string().contains("da pasta")
    };
    assert!(shown(b.manifest));
    assert!(!shown(&b.manifest.replacen("\"docker\"]", "\"docker\", \"sh\"]", 1)), "outra permissão: fica a embutida");
    assert_eq!(live::print(&r.ext, Some(&dev)).len(), 4);
}

#[test]
fn the_carbon_theme_comes_with_ced_and_its_colors_can_be_edited_live() {
    let r = Rig::new("carbon");
    let dev = r.base.join("dev");
    let own = bundled::EXTENSIONS.iter().find(|b| b.id == "carbon").unwrap().manifest;
    let background = |dev: Option<&PathBuf>| {
        let mut h = ExtHost::new();
        h.dev = dev.cloned();
        h.load_all(&r.ext, &r.reg);
        h.themes().into_iter().find(|t| t.0 == "carbon/carbon").unwrap().1.colors[0].clone()
    };
    assert_eq!(background(None), "#101112");
    std::fs::create_dir_all(dev.join("carbon")).unwrap();
    std::fs::write(dev.join("carbon/extension.json"), own.replace("#101112", "#0b0b0c")).unwrap();
    assert_eq!(background(Some(&dev)), "#0b0b0c");
}

/// A resposta de um programa pedido antes da recarga não pode cair num pedido novo.
#[test]
fn an_answer_from_before_the_reload_is_not_mistaken_for_a_new_one() {
    let m = || manifest::parse(r#"{"id":"t","name":"T","permissions":{"exec":["git"],"workspace":"read"},"modifies":["x"]}"#).unwrap();
    let call = || {
        let mut h = ExtHost::new();
        h.set_root(Some("/".into()));
        h.add(m(), "ced.exec('git', ['--version']);", HashMap::new(), false, None, None);
        match &h.take_outs()[0] { Out::Exec { call, .. } => *call, o => panic!("{o:?}") }
    };
    assert_ne!(call(), call());
}
