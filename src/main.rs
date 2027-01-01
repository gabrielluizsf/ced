//! Ced — editor de código com LSP, terminal embutido e temas. 100% Rust: `cargo run` e pronto,
//! sem GTK/VTE/GtkSourceView nem qualquer biblioteca gráfica de desenvolvimento.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agents; mod app; mod big; mod binfile; mod dialogs; mod doc; mod edit; mod editor; mod encoding; mod fonts; mod fsops; mod highlight; mod highlight_bg; mod i18n; mod icons; mod install; mod keymap; mod lang; mod lsp; mod lsp_install_win;
mod lsp_java; mod lsp_launch; mod lsp_report; mod lsp_state; mod lsp_typescript; mod toolpath;
mod ext; mod ext_live;
mod ext_open_file; mod file_icons; mod picker; mod topbar; mod tree_drag; mod update; mod file_drop; mod move_far; mod ext_tabs; mod image_file; mod image_view; mod remote; mod remote_panel; mod remote_screen; mod remote_term; mod remote_text; mod remote_files; mod remote_find; mod remote_settings; mod remote_dialog; mod tasks;
mod machine; mod ext_ui; mod ext_manager; mod licenses; mod md; mod md_table; mod orb; mod platform; mod search; mod settings;
mod soft; mod suites; mod svgicons; mod term_cells; mod term_layout; mod terminal; mod theme; mod translate; mod ui;
mod titlebar; mod window_edges; mod fullscreen; mod theme_list; mod brand; mod tags; mod own; mod motion; mod resume; mod crisp; mod claude_skill; mod search_ui; mod term_pick; mod lsp_script; mod ps_colors;
#[cfg(windows)]
mod dll_search;
#[cfg(windows)]
mod bare_window;
#[cfg(windows)]
mod win_apps;
#[cfg(windows)]
mod win_menu;
#[cfg(windows)]
mod win_path;
#[cfg(windows)]
mod winreg;
#[cfg(windows)]
mod win_remove;
#[cfg(windows)]
mod winproc;
#[cfg(test)]
#[path = "../build/winres.rs"]
mod winres;
#[cfg(test)]
mod winres_tests;
#[cfg(test)]
mod tree_drag_tests;
#[cfg(test)]
mod md_table_tests;
#[cfg(test)]
mod claude_skill_tests;
#[cfg(all(test, not(target_os = "macos")))]
mod titlebar_tests;
#[cfg(test)]
mod ui_welcome_test;
#[cfg(test)]
mod shot_tests;
#[cfg(test)]
mod remote_tests;
#[cfg(test)]
mod remote_all_tests;
#[cfg(test)]
mod i18n_scan_test;
#[cfg(test)]
mod lsp_e2e_tests;
#[cfg(test)]
mod terminal_typing_tests;
#[cfg(test)]
mod lsp_state_tests;

use eframe::egui;

fn main() -> eframe::Result {
    #[cfg(windows)]
    dll_search::harden();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // comandos de linha de comando (não abrem a janela)
    if matches!(args.first().map(String::as_str), Some("--write-icon" | "--write-ico" | "--write-types" | "--mcp" | "--task" | "--extension" | "--install" | "--uninstall" | "--version" | "--is-version" | "--help" | "-h")) {
        // o MCP conversa pela entrada e saída que recebeu
        if !matches!(args[0].as_str(), "--mcp" | "--is-version") { attach_console(); }
        std::process::exit(cli(&args));
    }
    platform::ensure_local_bin_in_path();
    toolpath::start_login_path();
    let settings = settings::Settings::load(&settings::default_file());
    let asked = args.iter().any(|a| a == soft::choose::FLAG);
    let args: Vec<String> = args.into_iter().filter(|a| a != soft::choose::FLAG).collect();
    let start = args.first().cloned();
    #[cfg(windows)]
    let start = start.map(win_menu::argument);
    let software = soft::choose::at_start(asked, &settings);

    let icon = egui::IconData { rgba: orb::raster(128, 0.9, theme::theme_find("phosphor"), 8.0), width: 128, height: 128 };
    let view = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0]).with_min_inner_size([640.0, 400.0])
        .with_title("ced").with_app_id("ced").with_icon(icon)
        .with_decorations(titlebar::NATIVE_FRAME);
    let make = move |ctx: &egui::Context| {
        egui_extras::install_image_loaders(ctx); // carrega os ícones SVG embutidos
        let mut app = app::App::new(ctx.clone(), settings);
        app.load_extensions();
        app.listen_agents();
        app.start_updates();
        if let Some(a) = start {
            let p = std::path::PathBuf::from(&a);
            if p.is_dir() { app.set_root(&p.to_string_lossy()); }
            else if p.is_file() {
                let full = settings::canonical(&p.to_string_lossy());
                app.set_root(&platform::dir_name(&full));
                app.open_doc(&full);
            }
        }
        app
    };
    let closed = if software {
        soft::window::run(view, Box::new(move |ctx| Box::new(make(ctx)))).map_err(|e| eframe::Error::AppCreation(e.to_string().into()))
    } else {
        let options = eframe::NativeOptions { viewport: view, ..Default::default() };
        let again = args.clone();
        soft::watch::run(args, move || eframe::run_native("ced", options, Box::new(move |cc| Ok(Box::new(soft::watch::Watched::new(make(&cc.egui_ctx), again))))))
    };
    update::restart::run();
    closed
}

/// No Windows o binário de release é "windows subsystem" (sem console): liga ao console de quem chamou para os comandos imprimirem.
#[cfg(windows)]
fn attach_console() {
    extern "system" { fn AttachConsole(pid: u32) -> i32; }
    unsafe { AttachConsole(0xFFFF_FFFF); } // ATTACH_PARENT_PROCESS
}
#[cfg(not(windows))]
fn attach_console() {}

fn cli(args: &[String]) -> i32 {
    let report = |r: Result<install::Report, String>, ok: &str| match r {
        Ok(r) => { for l in r.lines { println!("{l}"); } println!("{ok}"); 0 }
        Err(e) => { eprintln!("error: {e}"); 1 }
    };
    match args[0].as_str() {
        "--install" => report(install::install(), "Done: search for \"Ced\" in your system search."),
        "--uninstall" => report(install::uninstall(), "Uninstalled."),
        "--write-icon" | "--write-ico" => {
            let Some(out) = args.get(1) else { eprintln!("usage: ced {} <file>", args[0]); return 2 };
            let path = std::path::Path::new(out);
            let r = if args[0] == "--write-ico" { orb::write_ico(path) } else { orb::write_icon(path) };
            match r { Ok(()) => 0, Err(e) => { eprintln!("error: {e}"); 1 } }
        }
        "--version" => { println!("ced {}", env!("CARGO_PKG_VERSION")); 0 }
        // a atualização confere assim se o programa baixado abre aqui e é o esperado
        "--is-version" => i32::from(args.get(1).map(String::as_str) != Some(env!("CARGO_PKG_VERSION"))),
        "--mcp" => tasks::mcp::run(),
        "--task" => match tasks::cli::run(&args[1..]) { Ok(()) => 0, Err(e) => { eprintln!("ced: {e}"); 1 } },
        "--extension" => match ext::cli::run(&args[1..]) { Ok(s) => { println!("{s}"); 0 } Err(e) => { eprintln!("{e}"); 1 } },
        "--write-types" => {
            // tipos da API de extensões (para o autor ter autocompletar no editor)
            let out = args.get(1).map(String::as_str).unwrap_or("ced.d.ts");
            match fsops::write_text(std::path::Path::new(out), ext::bundled::TYPES) { Ok(()) => { println!("written: {out}"); 0 } Err(e) => { eprintln!("error: {e}"); 1 } }
        }
        _ => {
            println!("ced --write-types [file] writes ced.d.ts (extension API types)\nced --extension check|install FOLDER   checks an extension or offers it for installation\nced --mcp                MCP server: lets AI agents show their tasks and use the editor\nced --task ...           the same task steps, for scripts\nced [FOLDER|FILE]        opens the editor\nced --version            shows the version\nced --install            adds Ced to the system search/menu (no sudo/admin)\nced --uninstall          removes that entry\nced --write-icon <png>   writes the icon (128x128 PNG)\nced --write-ico <ico>    writes the icon (Windows .ico)");
            0
        }
    }
}
