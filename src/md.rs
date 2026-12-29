//! Markdown: converte para um modelo de blocos (pulldown-cmark) e desenha no egui.
//! Usado na visualização de README/.md e na documentação de hover do LSP.
use crate::theme::{mixc, Theme};
use eframe::egui::{self, Align, Color32, FontId, RichText, Ui};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item { pub task: Option<bool>, pub blocks: Vec<Block> }

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading { level: u8, spans: Vec<Span> },
    Para(Vec<Span>),
    Code { lang: String, text: String },
    Quote(Vec<Block>),
    List { start: Option<u64>, items: Vec<Item> },
    Rule,
    Table { head: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>> },
}

pub fn plain(spans: &[Span]) -> String { spans.iter().map(|s| s.text.as_str()).collect() }

fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a', 'ç' => 'c', 'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i', 'ñ' => 'n', 'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u', 'ý' | 'ÿ' => 'y', c => c,
    }
}

/// "Instalação & Uso!" -> "instalacao--uso", no estilo das âncoras do GitHub.
pub fn slug(heading: &str) -> String {
    heading.to_lowercase().chars().map(fold)
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

struct Builder {
    stack: Vec<Vec<Block>>,
    inline: Vec<Span>,
    bold: u32, italic: u32, strike: u32,
    links: Vec<String>,
    lists: Vec<(Option<u64>, Vec<Item>)>,
    pending_task: Option<bool>,
    code: Option<(String, String)>,
    table: Option<(Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>)>,
    row: Vec<Vec<Span>>,
    in_head: bool,
}

impl Builder {
    fn push_text(&mut self, t: &str, code: bool) {
        if t.is_empty() { return; }
        self.inline.push(Span { text: t.to_string(), bold: self.bold > 0, italic: self.italic > 0, code, strike: self.strike > 0, link: self.links.last().cloned() });
    }
    fn add(&mut self, b: Block) { if let Some(top) = self.stack.last_mut() { top.push(b); } }
    fn flush_para(&mut self) {
        if !self.inline.is_empty() && self.table.is_none() {
            let spans = std::mem::take(&mut self.inline);
            self.add(Block::Para(spans));
        }
    }
}

pub fn parse(src: &str) -> Vec<Block> {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut b = Builder { stack: vec![Vec::new()], inline: Vec::new(), bold: 0, italic: 0, strike: 0, links: Vec::new(),
                          lists: Vec::new(), pending_task: None, code: None, table: None, row: Vec::new(), in_head: false };
    for ev in Parser::new_ext(src, opts) {
        match ev {
            Event::Start(tag) => match tag {
                Tag::Paragraph | Tag::Heading { .. } => {}
                Tag::BlockQuote(_) => { b.flush_para(); b.stack.push(Vec::new()); }
                Tag::CodeBlock(kind) => {
                    b.flush_para();
                    let lang = match kind { CodeBlockKind::Fenced(l) => l.to_string(), _ => String::new() };
                    b.code = Some((lang, String::new()));
                }
                Tag::List(start) => { b.flush_para(); b.lists.push((start, Vec::new())); }
                Tag::Item => { b.flush_para(); b.stack.push(Vec::new()); b.pending_task = None; }
                Tag::Emphasis => b.italic += 1,
                Tag::Strong => b.bold += 1,
                Tag::Strikethrough => b.strike += 1,
                Tag::Link { dest_url, .. } => b.links.push(dest_url.to_string()),
                Tag::Image { dest_url, .. } => b.links.push(dest_url.to_string()),
                Tag::Table(_) => { b.flush_para(); b.table = Some((Vec::new(), Vec::new())); }
                Tag::TableHead => { b.in_head = true; b.row.clear(); }
                Tag::TableRow => b.row.clear(),
                Tag::TableCell => b.inline.clear(),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => b.flush_para(),
                TagEnd::Heading(level) => {
                    let spans = std::mem::take(&mut b.inline);
                    let lv = match level { HeadingLevel::H1 => 1, HeadingLevel::H2 => 2, HeadingLevel::H3 => 3, HeadingLevel::H4 => 4, HeadingLevel::H5 => 5, HeadingLevel::H6 => 6 };
                    b.add(Block::Heading { level: lv, spans });
                }
                TagEnd::BlockQuote(_) => { b.flush_para(); let inner = b.stack.pop().unwrap_or_default(); b.add(Block::Quote(inner)); }
                TagEnd::CodeBlock => {
                    if let Some((lang, text)) = b.code.take() { b.add(Block::Code { lang, text }); }
                }
                TagEnd::List(_) => {
                    if let Some((start, items)) = b.lists.pop() { b.add(Block::List { start, items }); }
                }
                TagEnd::Item => {
                    b.flush_para();
                    let blocks = b.stack.pop().unwrap_or_default();
                    let task = b.pending_task.take();
                    if let Some(l) = b.lists.last_mut() { l.1.push(Item { task, blocks }); }
                }
                TagEnd::Emphasis => b.italic = b.italic.saturating_sub(1),
                TagEnd::Strong => b.bold = b.bold.saturating_sub(1),
                TagEnd::Strikethrough => b.strike = b.strike.saturating_sub(1),
                TagEnd::Link | TagEnd::Image => { b.links.pop(); }
                TagEnd::TableCell => { let c = std::mem::take(&mut b.inline); b.row.push(c); }
                TagEnd::TableHead => { b.in_head = false; let r = std::mem::take(&mut b.row); if let Some(t) = b.table.as_mut() { t.0 = r; } }
                TagEnd::TableRow => { let r = std::mem::take(&mut b.row); if let Some(t) = b.table.as_mut() { t.1.push(r); } }
                TagEnd::Table => { if let Some((head, rows)) = b.table.take() { b.add(Block::Table { head, rows }); } }
                _ => {}
            },
            Event::Text(t) => { if let Some((_, c)) = b.code.as_mut() { c.push_str(&t); } else { b.push_text(&t, false); } }
            Event::Code(t) => b.push_text(&t, true),
            Event::SoftBreak => b.push_text(" ", false),
            Event::HardBreak => b.push_text("\n", false),
            Event::Rule => { b.flush_para(); b.add(Block::Rule); }
            Event::TaskListMarker(done) => b.pending_task = Some(done),
            _ => {} // HTML (badges etc.) é ignorado
        }
    }
    b.flush_para();
    b.stack.into_iter().next().unwrap_or_default()
}

/// Resultado de interação com a visualização.
#[derive(Debug, Clone, PartialEq)]
pub enum Action { Link(String) }

pub struct View<'a> {
    pub theme: &'a Theme,
    /// Se `Some`, rola até o título com esse slug.
    pub scroll_to: Option<&'a str>,
    /// Tamanho base do texto.
    pub size: f32,
}

fn rich(s: &Span, v: &View, size: f32, color: Color32) -> RichText {
    let mut r = RichText::new(&s.text).size(size).color(color);
    if s.bold { r = r.strong().color(mixc(v.theme.fg, v.theme.accent, 0.45)); }
    if s.italic { r = r.italics(); }
    if s.strike { r = r.strikethrough(); }
    if s.code {
        r = r.monospace().background_color(mixc(v.theme.bg, v.theme.fg, 0.10)).color(v.theme.c_accent2());
    }
    r
}

fn spans_ui(ui: &mut Ui, spans: &[Span], v: &View, size: f32, color: Color32, act: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for s in spans {
            if s.text == "\n" { ui.end_row(); continue; }
            let text = rich(s, v, size, color);
            if let Some(url) = &s.link {
                let r = ui.add(egui::Label::new(text.color(v.theme.c_accent2()).underline()).sense(egui::Sense::click()));
                let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(url);
                if r.clicked() { *act = Some(Action::Link(url.clone())); }
            } else {
                ui.add(egui::Label::new(text));
            }
        }
    });
}

fn block_ui(ui: &mut Ui, b: &Block, v: &View, act: &mut Option<Action>) {
    let t = v.theme;
    match b {
        Block::Heading { level, spans } => {
            let size = v.size * match level { 1 => 1.9, 2 => 1.5, 3 => 1.25, 4 => 1.1, _ => 1.0 };
            ui.add_space(if *level <= 2 { 10.0 } else { 6.0 });
            let top = ui.cursor().min;
            let color = if *level <= 2 { t.c_accent() } else { t.c_fg() };
            let heading: Vec<Span> = spans.iter().cloned().map(|mut s| { s.bold = true; s }).collect();
            spans_ui(ui, &heading, v, size, color, act);
            if v.scroll_to.is_some_and(|s| s == slug(&plain(spans))) {
                ui.scroll_to_rect(egui::Rect::from_min_size(top, egui::vec2(10.0, size + 8.0)), Some(Align::TOP));
            }
            if *level <= 2 {
                let y = ui.cursor().min.y;
                let x0 = ui.min_rect().left();
                ui.painter().hline(x0..=x0 + ui.available_width(), y + 1.0, egui::Stroke::new(1.0_f32, t.c_line()));
                ui.add_space(4.0);
            }
            ui.add_space(2.0);
        }
        Block::Para(spans) => { spans_ui(ui, spans, v, v.size, t.c_fg(), act); ui.add_space(4.0); }
        Block::Code { text, .. } => {
            egui::Frame::new().fill(mixc(t.bg, t.fg, 0.07)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::horizontal().id_salt(text.as_ptr() as usize).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text.trim_end_matches('\n')).font(FontId::monospace(v.size - 1.0)).color(t.c_fg())).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            ui.add_space(6.0);
        }
        Block::Quote(inner) => {
            let r = ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| { for b in inner { block_ui(ui, b, v, act); } });
            });
            let rect = r.response.rect;
            ui.painter().vline(rect.left() + 3.0, rect.y_range(), egui::Stroke::new(3.0_f32, t.c_accent2()));
        }
        Block::List { start, items } => {
            for (i, it) in items.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.add_space(8.0);
                    let marker = match (it.task, start) {
                        (Some(true), _) => "[x]".to_string(),
                        (Some(false), _) => "[ ]".to_string(),
                        (None, Some(n)) => format!("{}.", n + i as u64),
                        (None, None) => "•".to_string(),
                    };
                    ui.add(egui::Label::new(RichText::new(marker).color(t.c_accent()).monospace()));
                    ui.vertical(|ui| { for b in &it.blocks { block_ui(ui, b, v, act); } });
                });
            }
            ui.add_space(2.0);
        }
        Block::Rule => {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, t.c_line());
            ui.add_space(6.0);
        }
        Block::Table { head, rows } => {
            egui::Grid::new(("md-table", head.len(), rows.len(), plain(head.first().map(Vec::as_slice).unwrap_or(&[])))).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                for c in head {
                    let bold: Vec<Span> = c.iter().cloned().map(|mut s| { s.bold = true; s }).collect();
                    spans_ui(ui, &bold, v, v.size, t.c_accent(), act);
                }
                ui.end_row();
                for r in rows {
                    for c in r { spans_ui(ui, c, v, v.size, t.c_fg(), act); }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
        }
    }
}

/// Desenha os blocos. Devolve o link clicado, se houver.
pub fn show(ui: &mut Ui, blocks: &[Block], v: &View) -> Option<Action> {
    let mut act = None;
    for b in blocks { block_ui(ui, b, v, &mut act); }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_like_github() {
        assert_eq!(slug("Instalação & Uso!"), "instalacao--uso");
        assert_eq!(slug("Hello World"), "hello-world");
        assert_eq!(slug("snake_case-ok"), "snake_case-ok");
        assert_eq!(slug("API (v2)"), "api-v2");
    }

    #[test]
    fn heading_and_paragraph_styles() {
        let b = parse("# Título\n\nUm **forte** e *ênfase* com `código` e ~~riscado~~.\n");
        assert_eq!(b.len(), 2);
        assert!(matches!(&b[0], Block::Heading { level: 1, spans } if plain(spans) == "Título"));
        let Block::Para(sp) = &b[1] else { panic!() };
        assert!(sp.iter().any(|s| s.text == "forte" && s.bold));
        assert!(sp.iter().any(|s| s.text == "ênfase" && s.italic));
        assert!(sp.iter().any(|s| s.text == "código" && s.code));
        assert!(sp.iter().any(|s| s.text == "riscado" && s.strike));
    }

    #[test]
    fn links_and_images() {
        let b = parse("veja [o site](https://x.org) e ![logo](a.png)");
        let Block::Para(sp) = &b[0] else { panic!() };
        assert!(sp.iter().any(|s| s.text == "o site" && s.link.as_deref() == Some("https://x.org")));
        assert!(sp.iter().any(|s| s.text == "logo" && s.link.as_deref() == Some("a.png")));
    }

    #[test]
    fn lists_nested_numbered_and_tasks() {
        let b = parse("- a\n  - b\n- c\n\n3. x\n4. y\n\n- [x] feito\n- [ ] falta\n");
        let Block::List { start: None, items } = &b[0] else { panic!("{b:?}") };
        assert_eq!(items.len(), 2);
        assert!(items[0].blocks.iter().any(|x| matches!(x, Block::List { .. })), "lista aninhada");
        let Block::List { start: Some(3), items } = &b[1] else { panic!() };
        assert_eq!(items.len(), 2);
        let Block::List { items, .. } = &b[2] else { panic!() };
        assert_eq!((items[0].task, items[1].task), (Some(true), Some(false)));
    }

    #[test]
    fn code_quote_rule_table() {
        let b = parse("```rust\nfn x() {}\n```\n\n> citado\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
        assert!(matches!(&b[0], Block::Code { lang, text } if lang == "rust" && text == "fn x() {}\n"));
        assert!(matches!(&b[1], Block::Quote(i) if matches!(&i[0], Block::Para(_))));
        assert!(matches!(&b[2], Block::Rule));
        let Block::Table { head, rows } = &b[3] else { panic!() };
        assert_eq!((head.len(), rows.len(), plain(&rows[0][1])), (2, 1, "2".to_string()));
    }

    #[test]
    fn html_badges_are_ignored_and_empty_ok() {
        assert!(parse("<img src=x>\n").is_empty());
        assert!(parse("").is_empty());
        let b = parse("linha um  \nlinha dois");
        let Block::Para(sp) = &b[0] else { panic!() };
        assert!(sp.iter().any(|s| s.text == "\n"));
    }
}
