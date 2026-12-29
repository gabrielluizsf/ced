//! Ferramentas MCP que veem e comandam o editor. Quem cumpre é o Ced aberto (`remote.rs`).

use serde_json::{json, Value};

/// (ferramenta, pedido, só lê, título, descrição)
const TOOLS: [(&str, &str, bool, &str, &str); 10] = [
    ("editor_state", "state", true, "See the editor", "What the user is looking at in Ced: project folder, open files, the active file with cursor line and selected text, theme, error counts, and this PC's CPU use, CPU temperature and free memory."),
    ("editor_problems", "problems", true, "Read the problems", "Errors and warnings from the language servers in the files open in Ced (or in one file)."),
    ("editor_open", "open", false, "Open a file", "Opens a file in Ced for the user to see: code (optionally at a line) or a picture (PNG, JPEG, WebP, GIF, BMP, ICO, TGA, SVG)."),
    ("editor_close", "close", false, "Close a file", "Saves and closes a file open in Ced."),
    ("editor_folder", "folder", false, "Open a project", "Opens a project folder in Ced."),
    ("editor_search", "search", false, "Search in the project", "Opens Ced's project search with a text, for the user to see the results."),
    ("editor_theme", "theme", false, "Change the theme", "Changes Ced's color theme."),
    ("editor_message", "message", false, "Show a message", "Writes a short message in Ced's status bar."),
    ("editor_install_extension", "extension", false, "Offer an extension", "Shows the user the review screen of a Ced extension in a local folder. Only the user can accept and install it. Check it first with: ced --extension check FOLDER."),
    ("editor_run", "run", false, "Run or test", "Runs the active file or the project's tests in a free Ced terminal, for the user to watch. The output is not returned."),
];

pub fn op(tool: &str) -> Option<&'static str> { TOOLS.iter().find(|t| t.0 == tool).map(|t| t.1) }

fn input(op: &str) -> Value {
    let path = json!({ "type": "string", "description": "Absolute path, or relative to the open folder" });
    let (props, required) = match op {
        "problems" => (json!({ "path": path }), vec![]),
        "open" => (json!({ "path": path, "line": { "type": "integer", "minimum": 1 }, "column": { "type": "integer", "minimum": 1 } }), vec!["path"]),
        "close" | "folder" | "extension" => (json!({ "path": path }), vec!["path"]),
        "search" | "message" => (json!({ "text": { "type": "string" } }), vec!["text"]),
        "theme" => (json!({ "name": { "type": "string", "description": format!("Theme id: {}, or one from an installed extension (extension/theme). A wrong id answers with the full list.", crate::theme::THEMES.iter().map(|t| t.id).collect::<Vec<_>>().join(", ")) } }), vec!["name"]),
        "run" => (json!({ "what": { "type": "string", "enum": ["file", "tests"] } }), vec!["what"]),
        _ => (json!({}), vec![]),
    };
    json!({ "type": "object", "properties": props, "required": required })
}

pub fn list() -> Vec<Value> {
    TOOLS.iter().map(|(name, op, read, title, about)| json!({ "name": name, "title": title, "description": about, "inputSchema": input(op),
        "annotations": { "readOnlyHint": read, "destructiveHint": *op == "run", "idempotentHint": *op != "run", "openWorldHint": *op == "run" } })).collect()
}
