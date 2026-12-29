//! Tela cheia. O tamanho anterior quem devolve é o gerenciador de janelas: nada de geometria guardada.
use eframe::egui::{self, ViewportCommand};

pub fn is_on(ctx: &egui::Context) -> bool { ctx.input(|i| i.viewport().fullscreen == Some(true)) }

pub fn set(ctx: &egui::Context, on: bool) { ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on)); }

pub fn toggle(ctx: &egui::Context) { set(ctx, !is_on(ctx)); }
