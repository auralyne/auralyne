//! The Auralyne Flow overlay window: transparent, always-on-top, draggable,
//! skip-taskbar. Loads `freefall-overlay.html` from the frontend dist —
//! same mechanism as the startup splash (`launcher.rs`).

use anyhow::Result;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};

pub const OVERLAY_LABEL: &str = "freefall-overlay";

/// Compact ("waiting") height in physical px — a slim bar, not a window.
const COMPACT_H: u32 = 64;
/// Expanded fallback when nothing was saved yet.
const DEFAULT_W: u32 = 400;
const DEFAULT_H: u32 = 600;

/// Geometry to restore when leaving compact mode.
struct SavedRect {
    pos: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
}

static SAVED: Mutex<Option<SavedRect>> = Mutex::new(None);
/// User clicked the compact bar to expand manually — don't snap back
/// until the session state changes (task resumes / resets).
static MANUAL_EXPAND: Mutex<bool> = Mutex::new(false);
/// Last compact value applied, to make set_compact idempotent.
static LAST: Mutex<Option<bool>> = Mutex::new(None);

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
    .title("Auralyne Flow")
    .inner_size(DEFAULT_W as f64, DEFAULT_H as f64)
    .min_inner_size(300.0, COMPACT_H as f64 + 8.0)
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

/// Auto-collapse: while a task runs the overlay shrinks to a slim bar
/// carrying the live state; it expands back to full size as soon as the
/// task reaches a terminal state. The bar's bottom edge stays anchored
/// so the window doesn't jump around the screen corner.
pub fn set_compact(app: &AppHandle, compact: bool) {
    // Any request to leave compact mode clears the manual-expand hold —
    // even when the idempotent check below would return early, otherwise
    // a hand-expanded bar would stay expanded across later tasks.
    if !compact {
        *MANUAL_EXPAND.lock().unwrap_or_else(|e| e.into_inner()) = false;
    }
    if *LAST.lock().unwrap_or_else(|e| e.into_inner()) == Some(compact) {
        return;
    }
    let Some(w) = app.get_window(OVERLAY_LABEL) else { return };
    if compact {
        if *MANUAL_EXPAND.lock().unwrap_or_else(|e| e.into_inner()) {
            return; // user expanded it by hand — respect that
        }
        let size = w.inner_size().unwrap_or(PhysicalSize::new(DEFAULT_W, DEFAULT_H));
        if size.height <= COMPACT_H + 8 {
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(true);
            return;
        }
        let pos = w.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
        *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(SavedRect {
            pos,
            size,
        });
        // Keep the bottom edge where it was: shrink upward.
        let _ = w.set_size(PhysicalSize::new(size.width, COMPACT_H));
        let _ = w.set_position(PhysicalPosition::new(
            pos.x,
            pos.y + (size.height as i32 - COMPACT_H as i32),
        ));
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(true);
    } else {
        let saved = SAVED.lock().unwrap_or_else(|e| e.into_inner()).take();
        let (w_px, h_px) = saved
            .as_ref()
            .map(|r| (r.size.width, r.size.height))
            .unwrap_or((DEFAULT_W, DEFAULT_H));
        let _ = w.set_size(PhysicalSize::new(w_px, h_px));
        if let Some(r) = saved {
            let _ = w.set_position(r.pos);
        }
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(false);
    }
}

/// Grow/shrink the window for the compose input — the task textarea
/// asks for more room as the user types multi-line instructions. The
/// bottom edge stays anchored so the bar doesn't jump around the corner.
pub fn resize_height(app: &AppHandle, height: f64) {
    let Some(w) = app.get_window(OVERLAY_LABEL) else { return };
    // The webview reports CSS pixels; window APIs want physical ones.
    let scale = w.scale_factor().unwrap_or(1.0);
    let h = (height * scale).round().clamp(420.0, 920.0 * scale) as u32;
    let size = w.inner_size().unwrap_or(PhysicalSize::new(DEFAULT_W, DEFAULT_H));
    if (size.height as i32 - h as i32).abs() <= 4 {
        return;
    }
    let pos = w.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
    let _ = w.set_size(PhysicalSize::new(size.width, h));
    let _ = w.set_position(PhysicalPosition::new(
        pos.x,
        pos.y + (size.height as i32 - h as i32),
    ));
}

/// Compact-bar click: expand now and stay expanded until the session
/// state next changes (new task / stop / reset).
pub fn expand(app: &AppHandle) {
    *MANUAL_EXPAND.lock().unwrap_or_else(|e| e.into_inner()) = true;
    let Some(w) = app.get_window(OVERLAY_LABEL) else { return };
    let size = w.inner_size().unwrap_or(PhysicalSize::new(DEFAULT_W, DEFAULT_H));
    if size.height > COMPACT_H + 8 {
        return; // already expanded
    }
    let saved = SAVED.lock().unwrap_or_else(|e| e.into_inner()).take();
    let (w_px, h_px) = saved
        .as_ref()
        .map(|r| (r.size.width, r.size.height))
        .unwrap_or((DEFAULT_W, DEFAULT_H));
    let _ = w.set_size(PhysicalSize::new(w_px, h_px));
    if saved.is_some() {
        // Re-anchor the bottom edge where the bar was sitting.
        let pos = w.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
        let _ = w.set_position(PhysicalPosition::new(
            pos.x,
            pos.y - (h_px as i32 - COMPACT_H as i32),
        ));
    }
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(false);
}

/// Ensure the window exists — used by `freefall_open_overlay` so the user
/// can reopen a running session's overlay after closing it.
pub fn ensure(app: &AppHandle) -> Result<()> {
    show(app)
}
