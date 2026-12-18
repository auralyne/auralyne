//! BYOK (Bring Your Own Key) provider system.
//!
//! `types`   — connections, models, engine selection
//! `catalog` — built-in provider presets (adding one = one constant)
//! `store`   — DB persistence (sealed keys, cached catalogs, selection)
//! `stream`  — protocol-agnostic SSE accumulator
//! `openai` / `anthropic` / `gemini` — wire protocols
//! `client`  — ApiClient: cloud engine with the LlamaClient contract
//! `commands`— Tauri commands (registered in commands/mod.rs)

pub mod anthropic;
pub mod catalog;
pub mod client;
pub mod commands;
pub mod gemini;
pub mod openai;
pub mod store;
pub mod stream;
pub mod types;

#[cfg(test)]
mod tests;

pub use client::ApiClient;
pub use types::*;
