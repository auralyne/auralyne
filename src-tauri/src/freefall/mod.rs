//! Auralyne Free Fall — desktop agent extension ("observe, understand, act").
//!
//! Integrates the MIT-licensed Freefall project
//! (github.com/walidboulanouar/freefall) as a marketplace extension:
//!
//!   * The Rust client side is the vendored `freefall-windows` /
//!     `freefall-client-core` / `freefall-protocol` crates under
//!     `src-tauri/vendor/freefall/` — screen capture
//!     (Windows.Graphics.Capture), UI Automation, tagged SendInput and
//!     low-level user-input hooks, all upstream-tested.
//!   * The "brain" (planner + decider + providers) is the Python package
//!     shipped inside the extension payload and provisioned into a venv
//!     by `uv` on first use — same pattern as the Blender MCP bootstrap.
//!   * Brain and client talk the freefall v1 WebSocket protocol on
//!     loopback; the owner-token handshake proves the brain is ours.
//!   * The overlay is a dedicated transparent always-on-top Tauri window
//!     (`public/freefall-overlay.html`) driven by `freefall-event`
//!     emissions — objective, steps, current action, pause/stop state.
//!
//! User priority is structural: the OS hooks NACK in-flight commands and
//! release held input on any real user activity (agent input is tagged
//! and never triggers it), Esc twice kills the session, and the overlay
//! STOP button does the same on demand.

// The agent stack is Windows-only (vendored client backends are
// Windows.Graphics.Capture / SendInput / UIA). `commands` stays compiled
// on every platform and exposes stubs off-Windows so the frontend gets a
// clean "requires Windows" error instead of an unknown-command failure.
#[cfg(windows)]
pub mod agent;
pub mod commands;
#[cfg(windows)]
pub mod history;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod provision;
#[cfg(windows)]
mod state;

#[cfg(windows)]
pub use state::FreefallManager;
