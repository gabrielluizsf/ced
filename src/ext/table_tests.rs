//! `ced.table` desenhada sem janela: clique copia a célula, NULL não, dados estranhos não derrubam.

use super::render::render;
use eframe::egui::{self, Event, Modifiers, OutputCommand, PointerButton, Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Clica em `p` e devolve o que foi copiado e quantas formas o último quadro desenhou.
fn click(tree: &Value, p: Pos2) -> (Vec<String>, usize) {
    let ctx = egui::Context::default();
    let press = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let (mut copied, mut shapes) = (Vec::new(), 0);
    for events in [vec![], vec![Event::PointerMoved(p)], vec![press(true)], vec![press(false)]] {
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))), ..Default::default() };
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| render(ui, tree, &mut HashMap::new(), crate::theme::theme_at(0), &mut Vec::new())); });
        copied.extend(out.platform_output.commands.into_iter().filter_map(|c| match c { OutputCommand::CopyText(t) => Some(t), _ => None }));
        shapes = out.shapes.len();
    }
    (copied, shapes)
}

#[test]
fn a_click_copies_the_whole_cell() {
    let long = "x".repeat(300) + "\nend";
    let tree = json!({"t": "table", "id": "a", "columns": ["id", "note"], "rows": [["1", long], ["2", null]], "height": "fill"});
    // primeira linha começa abaixo do cabeçalho de 24 pontos
    assert_eq!(click(&tree, Pos2::new(10.0, 34.0)).0, ["1"]);
    assert_eq!(click(&tree, Pos2::new(100.0, 34.0)).0, [long.as_str()]);
    assert!(click(&tree, Pos2::new(100.0, 56.0)).0.is_empty(), "NULL não copia");
    assert!(click(&tree, Pos2::new(10.0, 10.0)).0.is_empty(), "cabeçalho não copia");
}

#[test]
fn a_huge_table_draws_only_what_fits() {
    let rows: Vec<Value> = (0..5000).map(|i| json!([i.to_string(), "v"])).collect();
    let (_, shapes) = click(&json!({"t": "table", "id": "a", "columns": ["a", "b"], "rows": rows, "height": "fill"}), Pos2::new(1.0, 1.0));
    assert!(shapes < 200, "{shapes}");
}

#[test]
fn broken_tables_do_not_panic() {
    for bad in [json!({"t": "table"}), json!({"t": "table", "columns": [], "rows": [[1]]}), json!({"t": "table", "columns": [null, 3], "rows": [7, [], [{}, true, "extra"]], "height": -1})] {
        click(&bad, Pos2::new(20.0, 40.0));
    }
}
