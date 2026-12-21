//! The Free Fall overlay window: transparent, always-on-top, draggable,
//! skip-taskbar. Loads `freefall-overlay.html` from the frontend dist —
//! same mechanism as the startup splash (`launcher.rs`).

use anyhow::Result;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};

pub const OVERLAY_LABEL: &str = "freefall-overlay";

/// Create (or focus) the overlay window. Idempotent.
pub fn show(app: &AppHandle) -> Result<()> {
    if let Some(w) = app.get_window(OVERLAY_LABEL) {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let window = tauri::WindowBuilder::new(
        app,
        OVERLAY_LABEL,
        tauri::WindowUrl::App("freefall-overlay.html".into()),
    )
    .title("Auralyne Free Fall")
    .inner_size(400.0, 600.0)
    .min_inner_size(320.0, 420.0)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(true)
    .maximizable(false)
    .minimizable(false)
    .visible(true)
    .build()?;
    crate::window_corners::apply(&window);
    place_bottom_right(&window);
    Ok(())
}

/// Bottom-right corner of the monitor the window landed on, 24 px margins.
/// Falls back to center when monitor info is unavailable.
fn place_bottom_right(window: &tauri::Window) {
    let Some(mon) = window.current_monitor().ok().flatten() else {
        let _ = window.center();
        return;
    };
    let scale = mon.scale_factor();
    let mpos = mon.position();
    let msize = mon.size();
    let wsize = window
        .outer_size()
        .unwrap_or_else(|_| PhysicalSize::new(400, 600));
    // Keep the window fully inside the monitor when it fits; otherwise
    // pin its top-left near the corner so it stays reachable.
    let margin = (24.0 * scale) as i32;
    let mw = msize.width as i32;
    let mh = msize.height as i32;
    let x = (mpos.x + mw - wsize.width as i32 - margin).max(mpos.x + margin);
    let y = (mpos.y + mh - wsize.height as i32 - margin).max(mpos.y + margin);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Close the overlay if it exists.
pub fn hide(app: &AppHandle) {
    if let Some(w) = app.get_window(OVERLAY_LABEL) {
        let _ = w.close();
    }
}

/// Ensure the window exists — used by `freefall_open_overlay` so the user
/// can reopen a running session's overlay after closing it.
pub fn ensure(app: &AppHandle) -> Result<()> {
    show(app)
}
