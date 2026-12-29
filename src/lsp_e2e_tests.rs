//! Testes de ponta a ponta do "ir para definição" com os servidores REAIS (achados no PATH de quem roda).
//! Cada um abre um projeto pequeno no App de verdade, sem janela, e dá Ctrl+clique com o ponteiro sintético.
//! Rodar um de cada vez: `cargo test lsp_e2e_tests::rust -- --ignored --nocapture`.
use crate::app::{App, Modal};
use crate::doc;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Um Ctrl+clique: `from` tem `§` antes do caractere clicado; o destino é o `¤` do arquivo `to`
/// (ou só o fim do caminho, para a biblioteca padrão). `None` = o servidor não suporta (só informa).
struct Case { name: &'static str, from: &'static str, mark: &'static str, to: Option<&'static str>, right: bool }

const fn case(name: &'static str, from: &'static str, mark: &'static str, to: &'static str) -> Case { Case { name, from, mark, to: Some(to), right: false } }

pub struct Rig { pub app: App, ctx: egui::Context, dir: PathBuf, clock: f64, started: Instant }

impl Rig {
    /// App de verdade, sem janela, com a pasta `dir` aberta e nada gravado na configuração do usuário.
    pub fn new(dir: &Path) -> Rig {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { file: dir.join(".ced-settings.ini"), theme: "phosphor".into(), ..Default::default() };
        Rig { app: App::new(ctx.clone(), settings), ctx, dir: dir.to_path_buf(), clock: 0.0, started: Instant::now() }
    }

    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.clock = self.started.elapsed().as_secs_f64();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1400.0, 900.0))),
            time: Some(self.clock), modifiers, events, focused: true, ..Default::default()
        };
        let app = &mut self.app;
        let _ = self.ctx.run(input, |ctx| {
            app.tick();
            egui::CentralPanel::default().show(ctx, |ui| if !app.docs.is_empty() { app.editor_ui(ui) });
        });
    }

    pub fn pump(&mut self, secs: f32, mut done: impl FnMut(&App) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f32(secs);
        loop {
            self.frame(vec![], Modifiers::NONE);
            if done(&self.app) { return true; }
            if Instant::now() > end { return false; }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    pub fn click(&mut self, path: &str, line: usize, col: usize, right: bool) {
        let i = self.app.open_doc(path).expect("abre o arquivo");
        self.app.docs[i].goto = Some((line, col));
        for _ in 0..3 { self.frame(vec![], Modifiers::NONE); }
        let p = self.app.last_cursor_pos.expect("cursor na tela");
        let font = egui::FontId::monospace(self.app.font_size);
        let (w, h) = self.ctx.fonts(|f| (f.glyph_width(&font, '0'), f.row_height(&font)));
        let at = Pos2::new(p.x + w * if right { 0.8 } else { 0.25 }, p.y - 2.0 - h / 2.0);
        // o cursor de texto vai para outro lugar, para não parecer que o salto aconteceu
        self.app.docs[i].goto = Some((0, 0));
        self.frame(vec![], Modifiers::NONE);
        std::thread::sleep(Duration::from_millis(400)); // não vira duplo clique
        let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: ctrl };
        self.frame(vec![Event::PointerMoved(at)], ctrl);
        self.frame(vec![button(true)], ctrl);
        self.frame(vec![button(false)], ctrl);
        self.frame(vec![Event::PointerGone], Modifiers::NONE);
    }
}

/// (texto sem a marca, linha, coluna em caracteres) da marca.
fn mark(text: &str, m: &str) -> Option<(usize, usize)> {
    let at = text.find(m)?;
    let before = &text[..at];
    Some((before.matches('\n').count(), before.rsplit('\n').next().unwrap_or("").chars().count()))
}

fn clean(t: &str) -> String { t.replace(['§', '¤', '£', '¢', '¥'], "") }

fn run(lang: &str, files: &[(&str, &str)], cases: &[Case]) {
    let dir = std::env::temp_dir().join(format!("ced-e2e-{lang}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (name, text) in files {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, clean(text)).unwrap();
    }
    let dir = dir.canonicalize().unwrap();
    let mut rig = Rig::new(&dir);
    rig.app.set_root(dir.to_str().unwrap());
    let env_secs = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (settle, limit) = (env_secs("CED_E2E_SETTLE", 3.0), env_secs("CED_E2E_LIMIT", 60.0));
    let mut bad = 0;
    for c in cases {
        let text = files.iter().find(|f| f.0 == c.from).unwrap().1;
        let (line, col) = mark(text, c.mark).expect("marca no arquivo");
        // a coluna conta as marcas anteriores na mesma linha
        let col = col - text.split('\n').nth(line).unwrap().chars().take(col).filter(|c| "§¤£¢¥".contains(*c)).count();
        let from = rig.dir.join(c.from).to_string_lossy().into_owned();
        rig.app.modal = None;
        let i = rig.app.open_doc(&from).expect("abre");
        let first = rig.pump(20.0, |a| a.docs[i].opened || a.docs[i].server.is_none());
        if first { rig.pump(settle, |a| a.docs[i].server.is_none()); }
        rig.app.status = String::new();
        rig.click(&from, line, col, c.right);
        let want: Option<(String, Option<(usize, usize)>)> = c.to.map(|to| match to.split_once(':') {
            Some((file, m)) => {
                let t = files.iter().find(|f| f.0 == file).unwrap().1;
                let (l, col) = mark(t, m).expect("marca de destino");
                let col = col - t.split('\n').nth(l).unwrap().chars().take(col).filter(|c| "§¤£¢¥".contains(*c)).count();
                (rig.dir.join(file).to_string_lossy().into_owned(), Some((l, col)))
            }
            None => (to.to_string(), None),
        });
        let t0 = Instant::now();
        let moved = |a: &App| {
            // o próprio clique deixa o cursor na linha clicada: saltar é sair dela (ou do arquivo)
            let d = &a.docs[a.active];
            d.path != from || d.cursor.0 != line || matches!(a.modal, Some(Modal::Targets(_)))
        };
        let limit = if c.to.is_some() { limit } else { 8.0 };
        rig.pump(limit, |a| moved(a) || (a.status.contains("Definition not found") || a.status.contains("No definition")));
        rig.pump(0.3, |_| false);
        let d = &rig.app.docs[rig.app.active];
        let got = if let Some(Modal::Targets(t)) = &rig.app.modal {
            format!("lista de {}: {}", t.len(), t.iter().map(|t| format!("{}:{}:{}", t.path, t.line + 1, t.col + 1)).collect::<Vec<_>>().join(", "))
        } else if moved(&rig.app) { format!("{}:{}:{}", d.path, d.cursor.0 + 1, d.cursor.1 + 1) } else { "nada".into() };
        let ok = match &want {
            Some((f, Some(pos))) => moved(&rig.app) && d.path == *f && d.cursor == *pos,
            Some((suffix, None)) => match &rig.app.modal {
                Some(Modal::Targets(t)) => t.iter().all(|t| t.path.ends_with(suffix.as_str())),
                _ => moved(&rig.app) && d.path.ends_with(suffix.as_str()) && d.path != from,
            },
            None => true,
        };
        if !ok { bad += 1; }
        let modal = match &rig.app.modal { Some(Modal::Confirm { msg, .. }) | Some(Modal::Error(msg)) => msg.replace('\n', " "), _ => String::new() };
        let at = d.path.ends_with(".java") || d.cursor != (0, 0);
        let line_txt = if moved(&rig.app) && at { doc::line_text(&d.text, d.cursor.0).trim().chars().take(70).collect() } else { String::new() };
        println!("E2E {lang} [{}] {} em {:.1}s -> {got} | linha={line_txt:?} status={:?} modal={modal:?}",
            c.name, if c.to.is_none() { "INFO" } else if ok { "OK" } else { "FALHOU" }, t0.elapsed().as_secs_f32(), rig.app.status);
    }
    rig.app.servers.clear();
    drop(rig);
    let _ = std::fs::remove_dir_all(Path::new(&dir));
    assert_eq!(bad, 0, "{lang}: {bad} caso(s) falharam");
}

macro_rules! e2e {
    ($name:ident, $files:expr, $cases:expr) => {
        #[test]
        #[ignore = "usa o servidor de linguagem real do PATH; rode um de cada vez com --ignored"]
        fn $name() { run(stringify!($name), $files, $cases) }
    };
}

e2e!(c, &[
    ("main.c", "#include \"util.h\"\n#include <stdio.h>\nint main(void) {\n    /* ação 😀 */ int r = §add(1, 2) + £add(3, 4);\n    ¢printf(\"%d\\n\", r);\n    return 0;\n}\n"),
    ("util.h", "#pragma once\nstatic inline int ¤add(int a, int b) { return a + b; }\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.c", "§", "util.h:¤"),
    Case { right: true, ..case("último caractere", "main.c", "d(1", "util.h:¤") },
    case("biblioteca padrão", "main.c", "¢", "stdio.h"),
]);

e2e!(cpp, &[
    ("main.cpp", "#include \"util.hpp\"\n#include <string>\nint main() {\n    Util u; /* ção 😀 */ int r = u.§add(1);\n    std::¢string s;\n    return r;\n}\n"),
    ("util.hpp", "#pragma once\nstruct Util {\n    int ¤add(int a) { return a + 1; }\n};\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.cpp", "§", "util.hpp:¤"),
    case("biblioteca padrão", "main.cpp", "¢", "stringfwd.h"),
]);

e2e!(rust, &[
    ("Cargo.toml", "[package]\nname = \"e2e\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    ("src/main.rs", "mod util;\nfn main() {\n    let _s = /* é 😀 */ util::§add(1);\n    let _v: ¢String = Default::default();\n}\n"),
    ("src/util.rs", "pub fn ¤add(a: i32) -> i32 {\n    a + 1\n}\n"),
], &[
    case("outro arquivo, após acento/emoji", "src/main.rs", "§", "src/util.rs:¤"),
    case("biblioteca padrão", "src/main.rs", "¢", "string.rs"),
]);

e2e!(zig, &[
    ("main.zig", "const std = @import(\"std\");\nconst util = @import(\"util.zig\");\npub fn main() void {\n    const x = \"é😀\"; _ = util.§add(x.len);\n    std.debug.¢print(\"a\", .{});\n}\n"),
    ("util.zig", "pub fn ¤add(a: usize) usize {\n    return a + 1;\n}\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.zig", "§", "util.zig:¤"),
    case("biblioteca padrão", "main.zig", "¢", "debug.zig"),
]);

e2e!(python, &[
    ("main.py", "from util import add\nimport os\n\n\nx = \"é😀\"; print(§add(x, 2))\nprint(os.path.¢join(\"a\"))\n"),
    ("util.py", "def ¤add(a, b):\n    return (a, b)\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.py", "§", "util.py:¤"),
    case("biblioteca padrão", "main.py", "¢", "path.py"),
]);

e2e!(java, &[
    ("Main.java", "public class Main {\n    public static void main(String[] args) {\n        String s = \"é😀\"; int r = Util.§add(s.length());\n        ¢String t = s;\n    }\n}\n"),
    ("Util.java", "public class Util {\n    public static int ¤add(int a) {\n        return a + 1;\n    }\n}\n"),
], &[
    case("outro arquivo, após acento/emoji", "Main.java", "§", "Util.java:¤"),
    case("biblioteca padrão (JDK)", "Main.java", "¢", "String.java"),
]);

e2e!(go, &[
    ("go.mod", "module e2e\n\ngo 1.22\n"),
    ("main.go", "package main\n\nimport \"fmt\"\n\nfunc main() {\n\ts := \"é😀\"; fmt.¢Println(§add(len(s)))\n}\n"),
    ("util.go", "package main\n\nfunc ¤add(a int) int {\n\treturn a + 1\n}\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.go", "§", "util.go:¤"),
    case("biblioteca padrão", "main.go", "¢", "print.go"),
]);

e2e!(typescript, &[
    ("main.ts", "import { add } from \"./util\";\nconst s = \"é😀\"; console.log(§add(s.length));\nconst m: ¢Map<string, number> = new Map();\n"),
    ("util.ts", "export function ¤add(a: number): number {\n    return a + 1;\n}\n"),
    ("App.tsx", "import { Box } from \"./Box\";\nexport const App = () => <div title=\"é😀\"><§Box /></div>;\n"),
    ("Box.tsx", "export function ¤Box() {\n    return <span />;\n}\n"),
], &[
    case("outro arquivo, após acento/emoji", "main.ts", "§", "util.ts:¤"),
    case("biblioteca padrão", "main.ts", "¢", ".d.ts"),
    case("TSX", "App.tsx", "§", "Box.tsx:¤"),
]);

// sem tsconfig/jsconfig nem node_modules; módulos ES (.js e .mjs) e CommonJS (.cjs)
e2e!(javascript, &[
    ("main.js", "import { add } from \"./util.js\";\nfunction ¤local() {}\n£local();\nconst s = \"é😀\"; console.log(§add(s.length));\n"),
    ("util.js", "export function ¤add(a) {\n    return a + 1;\n}\n"),
    ("main.mjs", "import { twice } from \"./lib.mjs\";\nconsole.log(\"é😀\", §twice(2));\n"),
    ("lib.mjs", "export function ¤twice(a) {\n    return a * 2;\n}\n"),
    ("main.cjs", "const { half } = require(\"./lib.cjs\");\nconsole.log(\"é😀\", §half(2));\n"),
    ("lib.cjs", "function ¤half(a) {\n    return a / 2;\n}\nmodule.exports = { half };\n"),
], &[
    case(".js import, após acento/emoji", "main.js", "§", "util.js:¤"),
    case(".js mesmo arquivo", "main.js", "£", "main.js:¤"),
    case(".mjs import", "main.mjs", "§", "lib.mjs:¤"),
    case(".cjs require", "main.cjs", "§", "lib.cjs:¤"),
]);

e2e!(jsx, &[
    ("App.jsx", "import { Box } from \"./Box.jsx\";\nexport const App = () => <div title=\"é😀\"><§Box /></div>;\n"),
    ("Box.jsx", "export function ¤Box() {\n    return <span />;\n}\n"),
], &[case("outro arquivo, após acento/emoji", "App.jsx", "§", "Box.jsx:¤")]);

e2e!(html, &[
    ("index.html", "<!DOCTYPE html>\n<html>\n<head>\n<link rel=\"stylesheet\" href=\"¢style.css\">\n<script src=\"£app.js\"></script>\n</head>\n<body class=\"¥box\">\n<script>\nfunction ¤hello() {}\n/* é😀 */ §hello();\n</script>\n</body>\n</html>\n"),
    ("style.css", ".box { color: red; }\n"),
    ("app.js", "function run() {}\n"),
], &[
    case("JS embutido no <script>", "index.html", "§", "index.html:¤"),
    case("href para o CSS", "index.html", "¢", "style.css"),
    case("src para o JS", "index.html", "£", "app.js"),
    Case { name: "class -> regra CSS de outro arquivo", from: "index.html", mark: "¥", to: None, right: false },
]);

e2e!(css, &[
    ("style.css", "@import \"¢other.css\";\n:root { ¤--main: red; }\n/* é😀 */ a { color: var(§--main); }\nb { color: var(£--other); }\n"),
    ("other.css", ":root { --other: blue; }\n"),
], &[
    case("variável no mesmo arquivo", "style.css", "§", "style.css:¤"),
    case("@import para outro arquivo", "style.css", "¢", "other.css"),
    Case { name: "variável definida em outro arquivo", from: "style.css", mark: "£", to: None, right: false },
]);
