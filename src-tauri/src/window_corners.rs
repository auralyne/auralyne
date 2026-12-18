//! Rounded corners for borderless windows.
//!
//! Tauri windows are created without native decorations, which on
//! Windows 11 leaves them square-cornered. The DWM attribute
//! `DWMWA_WINDOW_CORNER_PREFERENCE` lets any top-level HWND opt into
//! the system round rect — the same rounding every normal window gets.
//!
//! Maximized and fullscreen windows deliberately go back to square:
//! rounding a maximized window looks broken and fights the snap
//! layouts. `apply` is called on creation and on every resize so the
//! preference always matches the current window state.
//!
//! No-op on Windows 10 (the attribute needs build 22000+) and on
//! non-Windows platforms.

use tauri::Window;

/// Apply the corner preference matching the window's current state:
/// round when windowed, square when maximized or fullscreen.
pub fn apply(window: &Window) {
    #[cfg(windows)]
    {
        let maximized = window.is_maximized().unwrap_or(false);
        let fullscreen = window.is_fullscreen().unwrap_or(false);
        let round = !(maximized || fullscreen);
        if let Ok(hwnd) = window.hwnd() {
            set_corner(hwnd.0 as usize, round);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

#[cfg(windows)]
fn set_corner(hwnd: usize, round: bool) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dwAttribute: u32,
            pvAttribute: *const std::ffi::c_void,
            cbAttribute: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;

    let pref = if round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    // HRESULT is ignored on purpose: on Windows 10 (or any failure)
    // the window simply keeps its default square corners.
    unsafe {
        DwmSetWindowAttribute(
            hwnd as isize,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}
