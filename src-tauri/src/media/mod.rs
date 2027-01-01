//! Media generation subsystem — lazy-installed image/video engines.
//!
//! Layout:
//!   types.rs     — shared data model (jobs, catalog entries, capabilities)
//!   errors.rs    — error taxonomy (stable codes, user messages, recovery)
//!   catalog.rs   — curated model/engine catalog (verified metadata only)
//!   hardware.rs  — hardware probing + engine asset pick
//!   scoring.rs   — hardware-aware model selection
//!   intent.rs    — request → MediaIntent resolution + capability checks
//!   install.rs   — lazy downloads (engine zips, model files, .part resume)
//!   sdcpp.rs     — sd.cpp sd-server process manager + HTTP client
//!   api.rs       — external API providers (OpenAI-compatible images/video)
//!   manager.rs   — orchestrator: jobs, installs, VRAM arbitration, fallback
//!   safety.rs    — content guardrails (prompt screening before any provider)
//!
//! Nothing in this module downloads anything at install time — engines
//! and models are fetched on first use after explicit user approval.

pub mod api;
pub mod catalog;
pub mod errors;
pub mod hardware;
pub mod install;
pub mod intent;
pub mod manager;
pub mod scoring;
pub mod sdcpp;
pub mod safety;
pub mod types;
