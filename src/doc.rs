//! Documento aberto + operações de texto puras (índices em *caracteres*, linhas/colunas em base 0).
use crate::encoding::{self, Kind, TextEnc};
use crate::lsp::{self, Diag};
use crate::md::Block;
use eframe::egui::Color32;
use std::time::Instant;

pub fn is_markdown(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown") || l.ends_with(".mdown")
}

pub fn is_readme(path: &str) -> bool {
    crate::platform::file_name(path).to_ascii_lowercase().starts_with("readme") && is_markdown(path)
}

pub fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() { h ^= *b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

pub fn char_to_byte(text: &str, idx: usize) -> usize {
    text.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(text.len())
}

/// Seguro para offsets no meio de um caractere (conta os caracteres que começam antes do byte).
#[allow(dead_code)]
#[cfg(test)]
pub fn byte_to_char(text: &str, byte: usize) -> usize { text.char_indices().take_while(|(b, _)| *b < byte).count() }

/// (linha, coluna) de um índice de caractere.
pub fn line_col(text: &str, idx: usize) -> (usize, usize) {
    let (mut line, mut col) = (0, 0);
    for (i, c) in text.chars().enumerate() {
        if i == idx { return (line, col); }
        if c == '\n' { line += 1; col = 0; } else { col += 1; }
    }
    (line, col)
}

/// Texto da linha (sem o \n; sem \r final).
pub fn line_text(text: &str, line: usize) -> &str {
    text.split('\n').nth(line).map(|l| l.strip_suffix('\r').unwrap_or(l)).unwrap_or("")
}

pub fn line_count(text: &str) -> usize { text.split('\n').count() }

/// Índice de caractere de (linha, coluna), com a coluna limitada ao fim da linha.
pub fn char_idx(text: &str, line: usize, col: usize) -> usize {
    let mut idx = 0;
    for (i, l) in text.split('\n').enumerate() {
        let n = l.chars().count();
        if i == line { return idx + col.min(n); }
        idx += n + 1;
    }
    text.chars().count()
}

pub fn leading_ws(line: &str) -> &str { &line[..line.len() - line.trim_start_matches([' ', '\t']).len()] }

/// Auto-indent: "\n" + a indentação da linha do cursor (limitada ao que está antes dele).
pub fn newline_with_indent(text: &str, idx: usize) -> String {
    let (line, col) = line_col(text, idx);
    let l = line_text(text, line);
    let ws = leading_ws(l);
    let keep = ws.chars().count().min(col);
    format!("\n{}", ws.chars().take(keep).collect::<String>())
}

pub fn replace_chars(text: &mut String, c0: usize, c1: usize, with: &str) {
    let (b0, b1) = (char_to_byte(text, c0), char_to_byte(text, c1.max(c0)));
    text.replace_range(b0..b1, with);
}

pub fn is_ident(c: char) -> bool { c.is_alphanumeric() || c == '_' }

/// Intervalo (em caracteres) do identificador sob/ao lado do índice.
pub fn ident_range(text: &str, idx: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut a = idx.min(n);
    if a == n || !is_ident(chars[a]) { if a > 0 && is_ident(chars[a - 1]) { a -= 1; } else { return None; } }
    let mut b = a;
    while a > 0 && is_ident(chars[a - 1]) { a -= 1; }
    while b < n && is_ident(chars[b]) { b += 1; }
    Some((a, b))
}

/// Cadeia qualificada sob o índice ("os.path.join" ao apontar para "join"): identificadores ligados por '.' ou '::'.
pub fn chain_at(text: &str, idx: usize) -> String {
    let Some((a, b)) = ident_range(text, idx) else { return String::new() };
    let chars: Vec<char> = text.chars().collect();
    let mut start = a;
    loop {
        if start >= 1 && chars[start - 1] == '.' && start >= 2 && is_ident(chars[start - 2]) {
            let mut s = start - 1;
            while s > 0 && is_ident(chars[s - 1]) { s -= 1; }
            start = s;
        } else { break; }
    }
    chars[start..b].iter().collect()
}

/// Indenta/desindenta as linhas tocadas por [c0, c1]. Devolve a nova seleção.
pub fn indent_lines(text: &mut String, c0: usize, c1: usize, unit: &str, dedent: bool) -> (usize, usize) {
    let (lo, hi) = (c0.min(c1), c0.max(c1));
    let (l0, _) = line_col(text, lo);
    let (mut l1, col1) = line_col(text, hi);
    if hi > lo && col1 == 0 && l1 > l0 { l1 -= 1; } // seleção que termina no início de uma linha não a inclui
    let mut out = String::with_capacity(text.len() + 16);
    let (mut new_lo, mut new_hi) = (lo as isize, hi as isize);
    let mut pos = 0isize; // índice (em chars) do início da linha na versão original
    for (i, l) in text.split('\n').enumerate() {
        let len = l.chars().count() as isize;
        if i >= l0 && i <= l1 {
            if dedent {
                let ws = leading_ws(l);
                let remove = if ws.starts_with('\t') { 1 } else { ws.chars().take(unit.chars().count()).take_while(|c| *c == ' ').count() };
                out.extend(l.chars().skip(remove));
                let r = remove as isize;
                for (p, orig) in [(&mut new_lo, lo as isize), (&mut new_hi, hi as isize)] {
                    if orig > pos { *p -= r.min(orig - pos); }
                }
            } else {
                out.push_str(unit);
                out.push_str(l);
                let u = unit.chars().count() as isize;
                if lo as isize >= pos { new_lo += u; }
                if hi as isize >= pos && (hi as isize > pos || hi == lo) { new_hi += u; }
            }
        } else { out.push_str(l); }
        out.push('\n');
        pos += len + 1;
    }
    out.pop();
    *text = out;
    (new_lo.max(0) as usize, new_hi.max(0) as usize)
}

/// Faixa (em caracteres) de um diagnóstico do LSP (colunas em UTF-16).
pub fn diag_char_range(text: &str, d: &Diag) -> (usize, usize) {
    let c = |line: usize, u16col: usize| char_idx(text, line, lsp::char_col(line_text(text, line), u16col));
    let a = c(d.l1, d.c1);
    let mut b = c(d.l2, d.c2);
    if b <= a { b = a + 1; }
    (a, b)
}

/// Por quanto tempo depois de salvar um aviso do observador de arquivos é tratado como eco do próprio Ced.
const SELF_SAVE: std::time::Duration = std::time::Duration::from_millis(600);

pub struct Doc {
    pub path: String,
    pub uri: String,
    pub text: String,
    /// Codificação do arquivo no disco: salvar usa a mesma.
    pub enc: TextEnc,
    /// Aviso do último salvar (ex.: a codificação mudou).
    pub notice: Option<String>,
    /// Já perguntou se pode gravar por cima do arquivo somente leitura.
    pub ro_asked: bool,
    pub big: crate::highlight_bg::BigHighlight,
    pub version: i64,
    pub dirty: bool,
    pub last_edit: Option<Instant>,
    pub change_at: Option<Instant>,
    pub self_save_until: Option<Instant>,
    pub reload_at: Option<Instant>,
    pub diags: Vec<Diag>,
    pub server: Option<u64>,
    pub opened: bool,
    pub md: bool,
    /// Imagem: desenhada em vez do texto (num SVG, dá para ver o código também).
    pub image: Option<crate::image_view::ImageView>,
    /// Arquivo enorme, só para leitura: `text` fica vazio.
    pub huge: Option<crate::big::view::BigView>,
    pub preview: bool,
    pub md_cache: Option<(u64, Vec<Block>)>,
    pub hl_cache: Option<(u64, Vec<(usize, usize, Color32)>)>,
    pub galley_cache: Option<(u64, std::sync::Arc<eframe::egui::Galley>)>,
    pub goto: Option<(usize, usize)>,
    pub cursor: (usize, usize),
    pub anchor: Option<String>,
    pub use_tabs: bool,
    pub focus_editor: bool,
    pub salt: u64,
}

impl Doc {
    /// Só para leitura e em pedaços: nada do texto fica no `Doc`.
    pub fn open_huge(path: &str, ctx: &eframe::egui::Context) -> Result<Doc, String> {
        let view = crate::big::view::BigView::open(path, ctx)?;
        let mut d = Doc::with(path, String::new(), TextEnc::UTF8, None);
        (d.huge, d.md, d.preview) = (Some(view), false, false);
        Ok(d)
    }

    pub fn open(path: &str) -> Result<Doc, String> {
        let image = crate::image_view::ImageView::open(path);
        // os bytes de uma foto não são texto: a aba lê a imagem por conta própria
        let read = if image.as_ref().is_some_and(|i| i.raster()) { std::fs::metadata(path).map(|_| (String::new(), TextEnc::UTF8)) } else { crate::fsops::read_any(std::path::Path::new(path)) };
        let (text, enc) = read.map_err(|e| crate::i18n::tr_args("Error: {e}", &[("e", &e)]))?;
        Ok(Doc::with(path, text, enc, image))
    }

    fn with(path: &str, text: String, enc: TextEnc, image: Option<crate::image_view::ImageView>) -> Doc {
        let md = is_markdown(path);
        Doc {
            path: path.to_string(), uri: lsp::path_to_uri(path), text, enc, notice: None, ro_asked: false, big: Default::default(), version: 1, dirty: false,
            last_edit: None, change_at: None, self_save_until: None, reload_at: None, diags: Vec::new(),
            server: None, opened: false, md, preview: image.is_some() || (md && is_readme(path)), image, huge: None, md_cache: None, hl_cache: None, galley_cache: None,
            goto: None, cursor: (0, 0), anchor: None,
            use_tabs: crate::lang::detect(path).is_some_and(|l| l.id == crate::lang::LangId::Go),
            focus_editor: true, salt: fnv(path),
        }
    }

    /// Imagem sem texto (PNG, JPEG…).
    pub fn is_picture(&self) -> bool { self.image.as_ref().is_some_and(|i| i.raster()) }
    /// Tem as duas vistas: código e resultado.
    pub fn two_views(&self) -> bool { self.md || (self.image.is_some() && !self.is_picture()) }

    pub fn name(&self) -> String { crate::platform::file_name(&self.path) }

    pub fn counts(&self) -> (usize, usize) {
        (self.diags.iter().filter(|d| d.sev == 1).count(), self.diags.iter().filter(|d| d.sev == 2).count())
    }

    pub fn indent_unit(&self) -> &'static str { if self.use_tabs { "\t" } else { "    " } }

    pub fn set_path(&mut self, path: &str) {
        self.path = path.to_string();
        self.uri = lsp::path_to_uri(path);
        self.use_tabs = crate::lang::detect(path).is_some_and(|l| l.id == crate::lang::LangId::Go);
        self.md = is_markdown(path);
        self.big = Default::default();
        self.hl_cache = None;
        self.galley_cache = None;
    }

    /// Salva (substitui o conteúdo). Marca `self_save_until` para o observador de arquivos ignorar o eco.
    #[cfg(test)]
    pub fn save(&mut self) -> Result<(), String> { self.save_with(false) }

    /// `force`: grava também em arquivo somente leitura.
    pub fn save_with(&mut self, force: bool) -> Result<(), String> {
        // o texto de uma foto ou de um arquivo enorme é vazio: gravar apagaria o arquivo
        if self.is_picture() || self.huge.is_some() { self.dirty = false; self.last_edit = None; return Ok(()); }
        let data = match encoding::encode(&self.text, self.enc) {
            Some(d) => d,
            // num binário, trocar a codificação estragaria os outros bytes
            None if self.enc.kind == Kind::Bytes => { self.last_edit = None; return Err(crate::i18n::tr_args("Not saved {path}: it is a binary file and only accepts characters from U+0000 to U+00FF", &[("path", &self.path)])); }
            None => {
                self.notice = Some(crate::i18n::tr_args("Saved as UTF-8: the text has characters that do not exist in {name}", &[("name", &crate::i18n::tr(self.enc.name()))]));
                self.enc = TextEnc::UTF8;
                self.text.clone().into_bytes()
            }
        };
        self.self_save_until = Some(Instant::now() + SELF_SAVE);
        match crate::fsops::write_bytes(std::path::Path::new(&self.path), &data, force) {
            Ok(()) => {
                // conta de novo a partir do fim da gravação: num disco lento ela pode passar do prazo sozinha
                self.self_save_until = Some(Instant::now() + SELF_SAVE);
                self.dirty = false;
                self.last_edit = None;
                Ok(())
            }
            Err(e) => { self.self_save_until = None; self.last_edit = None; self.notice = None; Err(crate::i18n::tr_args("Error saving {path}: {e}", &[("path", &self.path), ("e", &e)])) }
        }
    }

    pub fn is_self_save(&self) -> bool { self.self_save_until.is_some_and(|t| Instant::now() < t) }

    /// Aplica texto vindo do disco preservando (linha, coluna) do cursor. Devolve a nova posição do cursor.
    pub fn apply_external(&mut self, new_text: String) {
        self.text = new_text;
        self.dirty = false;
        self.last_edit = None;
        self.version += 1;
        self.hl_cache = None;
        self.md_cache = None;
        self.goto = Some(self.cursor);
    }

    pub fn touch(&mut self) {
        self.version += 1;
        self.dirty = true;
        let now = Instant::now();
        self.last_edit = Some(now);
        self.change_at = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_paths() {
        assert!(is_markdown("a/B.MD") && is_markdown("x.markdown") && !is_markdown("x.mdx"));
        assert!(is_readme("/p/README.md") && is_readme("/p/readme.markdown") && !is_readme("/p/NOTAS.md") && !is_readme("/p/README.txt"));
    }

    #[test]
    fn positions_roundtrip_with_multibyte() {
        let t = "ação\nb😀c\n\nfim";
        assert_eq!(line_col(t, 0), (0, 0));
        assert_eq!(line_col(t, 4), (0, 4));
        assert_eq!(line_col(t, 5), (1, 0));
        assert_eq!(line_col(t, 7), (1, 2));
        for idx in 0..=t.chars().count() { let (l, c) = line_col(t, idx); assert_eq!(char_idx(t, l, c), idx, "idx {idx}"); }
        assert_eq!(char_idx(t, 0, 99), 4, "coluna limitada ao fim da linha");
        assert_eq!(char_idx(t, 99, 0), t.chars().count());
        assert_eq!(line_count(t), 4);
        assert_eq!(line_text(t, 1), "b😀c");
        assert_eq!(line_text("a\r\nb", 0), "a");
        assert_eq!(char_to_byte("ação", 3), 5);
        assert_eq!(byte_to_char("ação", 5), 3);
        assert_eq!(byte_to_char("ação", 4), 3, "byte no meio do ã: não dá panic");
    }

    #[test]
    fn auto_indent() {
        assert_eq!(newline_with_indent("    foo", 7), "\n    ");
        assert_eq!(newline_with_indent("    foo", 2), "\n  ", "cursor dentro da indentação");
        assert_eq!(newline_with_indent("\tx", 2), "\n\t");
        assert_eq!(newline_with_indent("foo", 3), "\n");
        assert_eq!(newline_with_indent("a\n  b", 5), "\n  ");
    }

    #[test]
    fn replace_and_idents() {
        let mut t = "ação = 1".to_string();
        replace_chars(&mut t, 0, 4, "x");
        assert_eq!(t, "x = 1");
        assert_eq!(ident_range("foo.bar(1)", 5), Some((4, 7)));
        assert_eq!(ident_range("foo.bar(1)", 7), Some((4, 7)), "logo depois do fim ainda pega a palavra");
        assert_eq!(ident_range("a + b", 2), None);
        assert_eq!(chain_at("x = os.path.join(a)", 14), "os.path.join");
        assert_eq!(chain_at("x = os.path.join(a)", 5), "os");
        assert_eq!(chain_at("   ", 1), "");
    }

    #[test]
    fn indent_and_dedent_lines() {
        let mut t = "a\nb\nc".to_string();
        let sel = indent_lines(&mut t, 0, 3, "    ", false);
        assert_eq!(t, "    a\n    b\nc");
        assert_eq!(sel, (4, 11));
        let sel = indent_lines(&mut t, sel.0, sel.1, "    ", true);
        assert_eq!(t, "a\nb\nc");
        assert_eq!(sel, (0, 3));
        let mut t = "a\nb".to_string();
        assert_eq!(indent_lines(&mut t, 0, 0, "    ", false), (4, 4));
        assert_eq!(t, "    a\nb");
        let mut t = "\tx\n  y\n z".to_string();
        indent_lines(&mut t, 0, 100, "    ", true);
        assert_eq!(t, "x\ny\nz");
        let mut t = "a\nb\nc".to_string();
        indent_lines(&mut t, 0, 2, "  ", false); // termina no início de "b": só a 1ª linha
        assert_eq!(t, "  a\nb\nc");
    }

    #[test]
    fn diagnostic_ranges() {
        let t = "int x;\nint 😀y = 1;\n";
        let d = |l1, c1, l2, c2| Diag { l1, c1, l2, c2, sev: 1, msg: String::new(), src: String::new(), code: String::new() };
        assert_eq!(diag_char_range(t, &d(0, 4, 0, 5)), (4, 5));
        assert_eq!(diag_char_range(t, &d(1, 4, 1, 6)), (11, 12), "😀 ocupa 2 unidades UTF-16");
        assert_eq!(diag_char_range(t, &d(0, 2, 0, 2)), (2, 3), "faixa vazia vira 1 caractere");
    }

    #[test]
    fn open_save_and_reload() {
        let dir = std::env::temp_dir().join(format!("ced-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("main.go");
        std::fs::write(&f, "package main\n").unwrap();
        let p = f.to_str().unwrap();
        let mut d = Doc::open(p).unwrap();
        assert!(d.use_tabs && d.indent_unit() == "\t" && !d.md && d.name() == "main.go");
        d.text.push_str("// x\n");
        d.touch();
        assert!(d.dirty && d.version == 2);
        d.save().unwrap();
        assert!(!d.dirty && d.is_self_save());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "package main\n// x\n");
        d.cursor = (1, 2);
        d.apply_external("novo\ntexto\n".into());
        assert_eq!((d.text.as_str(), d.goto, d.dirty), ("novo\ntexto\n", Some((1, 2)), false));
        std::fs::write(dir.join("bin.dat"), [0xff, 0xfe, 0xfd]).unwrap();
        let mut b = Doc::open(dir.join("bin.dat").to_str().unwrap()).unwrap();
        b.save().unwrap();
        assert_eq!(std::fs::read(dir.join("bin.dat")).unwrap(), [0xff, 0xfe, 0xfd], "abrir e salvar não muda os bytes");
        b.enc = TextEnc { kind: Kind::Bytes, bom: false };
        b.text = "日".into();
        assert!(b.save().is_err(), "binário: não troca a codificação");
        assert_eq!(std::fs::read(dir.join("bin.dat")).unwrap(), [0xff, 0xfe, 0xfd]);
        // Latin-1: salva na mesma codificação; com caractere que não cabe nela, passa para UTF-8 e avisa
        let pt = "A configuração não está disponível; verifique a instalação e a opção.\n";
        let l1: Vec<u8> = pt.chars().map(|c| c as u8).collect();
        std::fs::write(dir.join("l1.txt"), &l1).unwrap();
        let mut l = Doc::open(dir.join("l1.txt").to_str().unwrap()).unwrap();
        assert_eq!(l.text, pt);
        l.text.push('é');
        l.save().unwrap();
        assert_eq!(std::fs::read(dir.join("l1.txt")).unwrap(), [l1.as_slice(), &[0xe9]].concat());
        l.text.push('日');
        l.save().unwrap();
        assert!(l.notice.take().unwrap().contains("UTF-8"));
        assert_eq!(std::fs::read_to_string(dir.join("l1.txt")).unwrap(), format!("{pt}é日"));
        assert!(Doc::open(dir.join("nao-existe").to_str().unwrap()).is_err());
        let r = Doc::open(dir.join("README.md").to_str().unwrap_or("")).is_err();
        assert!(r);
        std::fs::write(dir.join("README.md"), "# oi").unwrap();
        let rd = Doc::open(dir.join("README.md").to_str().unwrap()).unwrap();
        assert!(rd.md && rd.preview, "README abre renderizado");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
