//! MCP (Model Context Protocol) client runtime.
//!
//! Connectors are configured through `McpManager` (persisted in
//! `mcp_connectors.json`); this module owns the live sessions: spawned
//! stdio processes and HTTP endpoints, the initialize handshake,
//! `tools/list` caching and `tools/call` dispatch.
//!
//! Exposed to the model under the `mcp__<connector>__<tool>` namespace
//! via `sync_registry`, and executed through `maybe_execute` from
//! `ToolExecutor::execute_by_name`.

pub mod blender_bootstrap;
pub mod blender_repair;
pub mod meta;
pub mod oauth;
pub mod rea_bootstrap;
pub mod runtime;
