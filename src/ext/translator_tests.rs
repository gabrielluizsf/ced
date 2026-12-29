//! Extensão de exemplo em chinês: rótulos traduzidos, dados intocados, cache e resultados ruins.

use super::translator::Translator;
use super::*;
use crate::translate::{Answer, Batch, Dictionary};
use serde_json::json;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MANIFEST: &str = include_str!("../../tests/fixtures/sample-zh/extension.json");
const CODE: &str = include_str!("../../tests/fixtures/sample-zh/index.ts");

#[derive(Default)]
struct Fake { asked: Mutex<Vec<String>>, answers: HashMap<String, String> }

impl Fake {
    fn new(pairs: &[(&str, &str)]) -> Arc<Fake> { Arc::new(Fake { asked: Default::default(), answers: pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }) }
}

impl Provider for Fake {
    fn translate(&self, batch: &Batch) -> Vec<Option<Answer>> {
        self.asked.lock().unwrap().extend(batch.texts.clone());
        batch.texts.iter().map(|t| self.answers.get(t).cloned().map(Answer::Full)).collect()
    }
}

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-zh-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn host(cache: &Path, p: Arc<dyn Provider>) -> ExtHost {
    let mut h = ExtHost::new();
    h.translator = RefCell::new(Translator::new(cache.to_path_buf()));
    h.set_provider(p);
    h.set_language("pt");
    h.langs.borrow_mut().register("t", &json!({"id": "pt", "name": "P", "strings": []})).unwrap();
    h.set_language("pt");
    h.add(manifest::parse(MANIFEST).unwrap(), CODE, HashMap::new(), false, None, None);
    assert_eq!(h.infos()[0].state, State::Active);
    h
}

/// Desenha, espera a fila e desenha de novo.
fn draw(h: &mut ExtHost) -> Value {
    let key = "sample-zh/main";
    h.render(key, &HashMap::new()).unwrap();
    let start = Instant::now();
    while h.translating() {
        h.pump_translations();
        std::thread::sleep(Duration::from_millis(2));
        assert!(start.elapsed() < Duration::from_secs(30));
    }
    (*h.render(key, &HashMap::new()).unwrap()).clone()
}

const PAIRS: &[(&str, &str)] = &[("打开文件夹", "Abrir pasta"), ("删除分支", "Excluir branch"), ("确定要删除吗？", "Excluir?"), ("已提交 {0} 个文件", "{0} arquivos enviados")];

#[test]
fn labels_are_translated_and_data_is_never_sent() {
    let d = dir("labels");
    let fake = Fake::new(PAIRS);
    let mut h = host(&d, fake.clone());
    let v = draw(&mut h);
    let c = &v["children"];
    assert_eq!(c[0]["label"], json!("Abrir pasta"));
    assert_eq!(c[0]["action"], json!("打开文件夹"), "nome de ação não muda");
    assert_eq!((c[1]["label"].clone(), c[1]["confirm"].clone()), (json!("Excluir branch"), json!("Excluir?\n(确定要删除吗？)")));
    assert_eq!(c[2]["text"], json!("3 arquivos enviados"));
    assert_eq!(c[3]["title"], json!("fix: 修复登录错误"), "mensagem de commit");
    assert_eq!(c[3]["detail"], json!("报告.txt"), "nome de arquivo");
    assert_eq!(c[4]["text"], json!("打开文件夹"), "saída de programa em bloco de código");
    let asked = fake.asked.lock().unwrap().clone();
    assert!(!asked.iter().any(|t| t.contains("修复") || t.contains("报告")), "{asked:?}");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn cache_survives_a_reload() {
    let d = dir("cache");
    draw(&mut host(&d, Fake::new(PAIRS)));
    let fake = Fake::new(&[]);
    let v = draw(&mut host(&d, fake.clone()));
    assert_eq!(v["children"][0]["label"], json!("Abrir pasta"));
    assert!(!fake.asked.lock().unwrap().iter().any(|t| t == "打开文件夹"), "já estava no cache");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn bad_results_are_rejected() {
    let d = dir("bad");
    let long = "a".repeat(3000);
    let mut h = host(&d, Fake::new(&[("打开文件夹", "Abrir\u{7}"), ("删除分支", long.as_str()), ("已提交 {0} 个文件", "arquivos enviados")]));
    let v = draw(&mut h);
    assert_eq!(v["children"][0]["label"], json!("打开文件夹"));
    assert_eq!(v["children"][1]["label"], json!("删除分支"));
    assert_eq!(v["children"][2]["text"], json!("已提交 3 个文件"), "marcador perdido");
    let _ = std::fs::remove_dir_all(d); // nada aceito: nem cache há
}

const WORDS: &str = r#"ced.i18n.registerGlossary({ entries: [
    { pos: 'v', en: 'delete', pt: 'excluir', zh: '删除' }, { pos: 'n', en: 'branch', pt: 'branch/m', zh: '分支' },
] });"#;

#[test]
fn consent_texts_show_both() {
    let d = dir("consent");
    let mut h = host(&d, Arc::new(Dictionary::default()));
    let words = r#"{"id":"w","name":"W","permissions":{"ui":["language"]},"modifies":["words"]}"#;
    h.add(manifest::parse(words).unwrap(), WORDS, HashMap::new(), false, None, None);
    let t = h.translator.get_mut();
    assert_eq!(t.shown("sample-zh", "删除分支"), "删除分支", "na fila: só o original");
    while t.busy() { t.pump(); std::thread::sleep(Duration::from_millis(2)); }
    assert_eq!(t.shown("sample-zh", "删除分支"), "Excluir branch\n(删除分支)");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn without_a_provider_everything_stays() {
    let mut h = ExtHost::new();
    h.add(manifest::parse(MANIFEST).unwrap(), CODE, HashMap::new(), false, None, None);
    assert_eq!(draw(&mut h)["children"][0]["label"], json!("打开文件夹"));
    assert!(!h.translating());
}
