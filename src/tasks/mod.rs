//! Tarefas dos agentes: os passos que cada um diz que vai dar e em qual está.
//! Chegam pelo servidor MCP (`ced --mcp`) ou, em scripts, por `ced --task`; o painel Agents mostra.

pub mod cli;
pub mod door;
pub mod editor_tools;
pub mod estimate;
pub mod finish;
pub mod mcp;
pub mod picture;
pub mod step;
mod names;
pub mod owner;
pub mod store;

#[cfg(test)]
mod tests;
