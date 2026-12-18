// Marketplace module — intelligent model discovery, compatibility,
// recommendation and installation. Integrates with the existing
// model/download/hardware infrastructure; does not replace it.

pub mod catalog;
pub mod commands;
pub mod compatibility;
pub mod dedupe;
pub mod download;
pub mod favorites;
pub mod family;
pub mod hardware;
pub mod huggingface;
pub mod quantization;
pub mod recommendation;
pub mod state;
pub mod types;
