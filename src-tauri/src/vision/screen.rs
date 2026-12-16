// Screen capture for vision-capable models.
//
// Two independent mechanisms live here:
//   - Dynamic tool availability: `screen_tool_definitions()` are appended to
//     the request's tool list ONLY when the loaded model accepts image input
//     AND the user enabled Vision (see LlamaClient::screen_tools_enabled).
//   - Deterministic resolution: the output height depends EXCLUSIVELY on the
//     configured context window (see target_height_for_context) — never on
//     the model, encoder, runtime or native monitor resolution.
//
// Capture itself is delegated to the `screenshots` crate (GDI/Win32,
// Desktop Duplication on macOS, X11/Wayland on Linux), which already
// handles multi-monitor virtual-desktop coordinates, per-monitor DPI
// scaling and portrait/landscape orientation. The result is downscaled
// with Lanczos3 and PNG-encoded in memory — no temporary files, nothing
// retained after the data URL is built.

use std::io::Cursor;

use base64::Engine;
use screenshots::{display_info::DisplayInfo, Screen};

use crate::core::ToolDefinition;

/// Context-window -> maximum screenshot height, per spec. Mandatory
/// thresholds: <12k -> 480px, 12k-23,999 -> 720px, >=24k -> 1080px.
pub fn target_height_for_context(context_tokens: usize) -> u32 {
    if context_tokens < 12_000 {
        480
    } else if context_tokens < 24_000 {
        720
    } else {
        1080
    }
}

/// Output dimensions for a source screenshot of `src_w`x`src_h` pixels.
/// Height comes from the context rule, width follows the source aspect
/// ratio. Never upscales: a source smaller than the target keeps its
/// native dimensions.
pub fn target_size_for_context(context_tokens: usize, src_w: u32, src_h: u32) -> (u32, u32) {
    let target_h = target_height_for_context(context_tokens);
    if src_h <= target_h || src_h == 0 {
        return (src_w, src_h);
    }
    // Ceil so the width never falls below the aspect-exact value
    // (3840x2160 -> 853.33 -> spec requires 854).
    let target_w = ((src_w as f64 * target_h as f64) / src_h as f64).ceil() as u32;
    (target_w.max(1), target_h)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MonitorInfo {
    /// Stable identifier accepted by capture_screen's monitor_id arg.
    pub id: String,
    /// Human-readable name (device name on Windows).
    pub name: String,
    /// Position in the virtual desktop — may be negative.
    pub x: i32,
    pub y: i32,
    /// Native pixel dimensions of the captured image.
    pub width: u32,
    pub height: u32,
    /// Clock-wise rotation in degrees (0/90/180/270).
    pub rotation: f32,
    pub is_primary: bool,
    /// True when the monitor could be enumerated and captured this call.
    pub available: bool,
}

fn display_info_to_monitor(d: &DisplayInfo, name: String) -> MonitorInfo {
    // Native pixel size matches what Screen::capture() produces: the
    // crate multiplies logical size by the per-monitor scale factor.
    let native_w = ((d.width as f64) * (d.scale_factor as f64)).round().max(1.0) as u32;
    let native_h = ((d.height as f64) * (d.scale_factor as f64)).round().max(1.0) as u32;
    MonitorInfo {
        id: monitor_id_for(d),
        name,
        x: d.x,
        y: d.y,
        width: native_w,
        height: native_h,
        rotation: d.rotation,
        is_primary: d.is_primary,
        available: true,
    }
}

fn monitor_id_for(d: &DisplayInfo) -> String {
    #[cfg(windows)]
    {
        // The display-info id is a hash of the device name; the real
        // "\\.\DISPLAYn" string is more useful to the model and stable
        // across re-enumeration, so prefer it when we can resolve it.
        if let Some(name) = windows_device_name(d) {
            return name;
        }
    }
    format!("monitor-{}", d.id)
}

/// Enumerate all connected monitors. Fresh enumeration on every call, so
/// disconnects disappear and reconnects reappear automatically.
pub fn list_monitors() -> Result<Vec<MonitorInfo>, String> {
    let screens = Screen::all().map_err(|e| format!("Failed to enumerate monitors: {}", e))?;
    Ok(screens
        .iter()
        .map(|s| display_info_to_monitor(&s.display_info, monitor_name_for(&s.display_info)))
        .collect())
}

fn monitor_name_for(d: &DisplayInfo) -> String {
    #[cfg(windows)]
    if let Some(name) = windows_device_name(d) {
        return name;
    }
    if d.is_primary {
        "Primary monitor".to_string()
    } else {
        format!("Monitor {}", d.id)
    }
}

/// Resolve the Win32 device name ("\\.\DISPLAYn") for a DisplayInfo by
/// matching its virtual-desktop rect against a fresh EnumDisplayMonitors
/// pass. DisplayInfo::raw_handle belongs to display-info's own `windows`
/// crate version and cannot be passed to ours, hence the rect match.
#[cfg(windows)]
fn windows_device_name(d: &DisplayInfo) -> Option<String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, MONITORINFOEXW,
    };

    struct Ctx {
        rect: (i32, i32, i32, i32),
        name: Option<String>,
    }
    let mut ctx = Ctx {
        rect: (d.x, d.y, d.x + d.width as i32, d.y + d.height as i32),
        name: None,
    };
    // NB: display-info's width/height are logical (pre-scale-factor);
    // EnumDisplayMonitors reports the same space GetMonitorInfoW used, so
    // compare against the raw rect — same source, same units.
    unsafe extern "system" fn cb(
        hmon: windows::Win32::Graphics::Gdi::HMONITOR,
        _hdc: HDC,
        lprc: *mut windows::Win32::Foundation::RECT,
        data: LPARAM,
    ) -> windows::Win32::Foundation::BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        if ctx.name.is_some() || lprc.is_null() {
            return true.into();
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // GetMonitorInfoW takes *mut MONITORINFO; MONITORINFOEXW has it as
        // its first field, so the pointer cast is layout-safe.
        let ok = GetMonitorInfoW(
            hmon,
            &mut info as *mut MONITORINFOEXW as *mut windows::Win32::Graphics::Gdi::MONITORINFO,
        );
        if ok.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let key = (r.left, r.top, r.right, r.bottom);
            if key == ctx.rect {
                let name = info
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .map(|n| String::from_utf16_lossy(&info.szDevice[..n]))
                    .unwrap_or_default();
                if !name.is_empty() {
                    ctx.name = Some(name);
                }
            }
        }
        true.into()
    }
    let _ = unsafe {
        EnumDisplayMonitors(HDC::default(), None, Some(cb), LPARAM(&mut ctx as *mut Ctx as isize))
    };
    ctx.name
}

/// Monitor ids come from list_monitors as e.g. `\\.\DISPLAY1`, but
/// models frequently emit variants: the JSON-escaped form copied
/// verbatim (`\\\\.\\DISPLAY1`), a bare device name (`DISPLAY1`), or a
/// different case. Compare on the final path segment so all of those
/// resolve to the same monitor.
fn monitor_id_matches(given: &str, canonical: &str) -> bool {
    let g = given.trim();
    if g.eq_ignore_ascii_case(canonical) {
        return true;
    }
    fn tail(s: &str) -> &str {
        s.rsplit(|c| c == '\\' || c == '/')
            .find(|p| !p.is_empty())
            .unwrap_or(s)
    }
    let (gt, ct) = (tail(g), tail(canonical));
    !gt.is_empty() && gt.eq_ignore_ascii_case(ct)
}

pub struct CapturedScreen {
    /// JSON-serializable metadata describing the capture (no image data).
    pub info: serde_json::Value,
    /// "data:image/png;base64,..." — attach as an image_url content part.
    pub data_url: String,
}

/// Capture one monitor, resize per the context-window policy and PNG-encode.
/// `context_tokens` is the configured model context window — the ONLY
/// input to resolution selection.
pub fn capture_monitor(
    monitor_id: &str,
    include_cursor: bool,
    context_tokens: usize,
) -> Result<CapturedScreen, String> {
    if monitor_id.trim().is_empty() {
        return Err("Error: monitor_id is required - call list_monitors first".to_string());
    }
    let screens = Screen::all().map_err(|e| format!("Failed to enumerate monitors: {}", e))?;
    let screen = screens
        .iter()
        .find(|s| monitor_id_matches(monitor_id, &monitor_id_for(&s.display_info)))
        .ok_or_else(|| {
            format!(
                "Error: monitor '{}' not found or disconnected - call list_monitors for current ids",
                monitor_id
            )
        })?;
    let d = screen.display_info;

    // Re-resolve through Screen::from_point so the capture uses the exact
    // screen object for the monitor's center (handles rotated/scaled setups).
    let cx = d.x + (d.width as i32) / 2;
    let cy = d.y + (d.height as i32) / 2;
    let capture_screen = Screen::from_point(cx, cy)
        .map_err(|e| format!("Failed to resolve monitor for capture: {}", e))?;
    let mut img = capture_screen
        .capture()
        .map_err(|e| format!("Failed to capture monitor '{}': {}", monitor_id, e))?;
    let src_w = img.width();
    let src_h = img.height();

    let mut cursor_note = String::new();
    if include_cursor {
        match composite_cursor(&mut img, &capture_screen.display_info) {
            Ok(true) => {}
            Ok(false) => cursor_note = " (cursor not visible)".to_string(),
            Err(e) => cursor_note = format!(" (cursor not included: {})", e),
        }
    }

    let (out_w, out_h) = target_size_for_context(context_tokens, src_w, src_h);
    let resized = if (out_w, out_h) == (src_w, src_h) {
        img
    } else {
        image::imageops::resize(&img, out_w, out_h, image::imageops::FilterType::Lanczos3)
    };

    let mut png: Vec<u8> = Vec::new();
    image::DynamicImage::ImageRgba8(resized)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to PNG-encode screenshot: {}", e))?;
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    );

    let target_h = target_height_for_context(context_tokens);
    let info = serde_json::json!({
        "monitor_id": monitor_id,
        "monitor_name": monitor_name_for(&d),
        "position": { "x": d.x, "y": d.y },
        "native_size": { "width": src_w, "height": src_h },
        "output_size": { "width": out_w, "height": out_h },
        "context_tokens": context_tokens,
        "target_height_px": target_h,
        "cursor_included": include_cursor && cursor_note.is_empty(),
        "png_bytes": png.len(),
        "note": format!("Screenshot attached as a multimodal image{}.", cursor_note),
    });
    Ok(CapturedScreen { info, data_url })
}

/// Registration matrix: screen tools are exposed only when the model
/// verifiably accepts image input AND the user enabled Vision.
/// Pure function so the full 2x2 matrix is unit-testable.
pub fn screen_tools_allowed(vision_enabled: bool, state: crate::vision::VisionState) -> bool {
    vision_enabled && matches!(state, crate::vision::VisionState::VisionExternal)
}

/// Tool definitions exposed to the model ONLY when screen capture is
/// available (vision model + Vision setting). Kept out of the permanent
/// tool registry — the inference layer injects them per request.
pub fn screen_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "list_monitors".to_string(),
            description: "List the monitors connected to this computer: identifier, name, native resolution, position in the virtual desktop, rotation and primary status. Call this before capture_screen to pick a monitor_id.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {},
                "required": []
            }),
        },
        ToolDefinition {
            name: "capture_screen".to_string(),
            description: "Capture a screenshot of one monitor and attach it to the conversation as an image you can see. The output resolution is chosen automatically from the model context window - you cannot override it. Call list_monitors first to get a valid monitor_id.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "monitor_id": {
                        "type": "string",
                        "description": "Monitor identifier from list_monitors"
                    },
                    "include_cursor": {
                        "type": "boolean",
                        "description": "Include the mouse cursor in the capture (default false)"
                    }
                },
                "required": ["monitor_id"]
            }),
        },
    ]
}

/// Composite the OS cursor onto the captured image (Windows only).
/// Returns Ok(true) when drawn, Ok(false) when the cursor is hidden.
#[cfg(windows)]
fn composite_cursor(
    img: &mut image::RgbaImage,
    d: &DisplayInfo,
) -> Result<bool, String> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DrawIconEx, GetCursorInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL,
    };

    unsafe {
        let mut ci = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut ci).is_err() || (ci.flags.0 & CURSOR_SHOWING.0) == 0 {
            return Ok(false);
        }
        let cursor_pos: POINT = ci.ptScreenPos;

        // Is the cursor over THIS monitor? Monitor rect in the same
        // virtual-desktop space GetCursorInfo reports.
        let mon_rect = RECT {
            left: d.x,
            top: d.y,
            right: d.x + d.width as i32,
            bottom: d.y + d.height as i32,
        };
        if cursor_pos.x < mon_rect.left
            || cursor_pos.x >= mon_rect.right
            || cursor_pos.y < mon_rect.top
            || cursor_pos.y >= mon_rect.bottom
        {
            return Ok(false);
        }

        let w = img.width() as i32;
        let h = img.height() as i32;
        if w <= 0 || h <= 0 {
            return Err("empty capture".to_string());
        }

        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            return Err("GetDC failed".to_string());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(
            screen_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
        .unwrap_or_default();
        if dib.is_invalid() || bits.is_null() {
            let _ = ReleaseDC(HWND::default(), screen_dc);
            let _ = DeleteDC(mem_dc);
            return Err("CreateDIBSection failed".to_string());
        }
        let old = SelectObject(mem_dc, dib);

        // Upload RGBA -> BGRA (top-down rows already match img order).
        let buf = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for (px, src) in buf.chunks_exact_mut(4).zip(img.pixels()) {
            px[0] = src[2];
            px[1] = src[1];
            px[2] = src[0];
            px[3] = src[3];
        }

        // Draw the cursor at its position relative to this monitor,
        // scaled into captured-image pixels (logical -> physical via sf).
        let sf = d.scale_factor.max(0.01) as f64;
        let dx = (((cursor_pos.x - d.x) as f64) * sf).round() as i32;
        let dy = (((cursor_pos.y - d.y) as f64) * sf).round() as i32;
        let _ = DrawIconEx(mem_dc, dx, dy, ci.hCursor, 0, 0, 0, None, DI_NORMAL);

        // Read back BGRA -> RGBA.
        for (px, dst) in buf.chunks_exact(4).zip(img.pixels_mut()) {
            dst[0] = px[2];
            dst[1] = px[1];
            dst[2] = px[0];
            dst[3] = px[3];
        }

        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND::default(), screen_dc);
        Ok(true)
    }
}

#[cfg(not(windows))]
fn composite_cursor(
    _img: &mut image::RgbaImage,
    _d: &DisplayInfo,
) -> Result<bool, String> {
    Err("cursor capture is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_thresholds() {
        assert_eq!(target_height_for_context(11_999), 480);
        assert_eq!(target_height_for_context(12_000), 720);
        assert_eq!(target_height_for_context(23_999), 720);
        assert_eq!(target_height_for_context(24_000), 1080);
        assert_eq!(target_height_for_context(0), 480);
        assert_eq!(target_height_for_context(131_072), 1080);
    }

    #[test]
    fn aspect_ratio_preserved() {
        // 3840x2160 (16:9) examples from the spec.
        assert_eq!(target_size_for_context(8_000, 3840, 2160), (854, 480));
        assert_eq!(target_size_for_context(16_000, 3840, 2160), (1280, 720));
        assert_eq!(target_size_for_context(32_000, 3840, 2160), (1920, 1080));
    }

    #[test]
    fn portrait_and_no_upscale() {
        // Portrait 1080x1920 at 720p target -> 405x720.
        assert_eq!(target_size_for_context(16_000, 1080, 1920), (405, 720));
        // Source smaller than target: keep native, never upscale.
        assert_eq!(target_size_for_context(32_000, 640, 480), (640, 480));
        assert_eq!(target_size_for_context(8_000, 400, 300), (400, 300));
        // Degenerate inputs.
        assert_eq!(target_size_for_context(16_000, 0, 0), (0, 0));
    }

    #[test]
    fn registration_matrix() {
        use crate::vision::VisionState as VS;
        // Vision model + setting on -> exposed.
        assert!(screen_tools_allowed(true, VS::VisionExternal));
        // Vision model + setting off -> hidden.
        assert!(!screen_tools_allowed(false, VS::VisionExternal));
        // Text-only model + setting on -> hidden.
        assert!(!screen_tools_allowed(true, VS::TextOnly));
        // Text-only model + setting off -> hidden.
        assert!(!screen_tools_allowed(false, VS::TextOnly));
        // Unverified/missing projector states never expose the tools.
        assert!(!screen_tools_allowed(true, VS::VisionUnknown));
        assert!(!screen_tools_allowed(true, VS::VisionExternalMissing));
    }

    #[test]
    fn monitor_id_matching_is_lenient() {
        let canonical = "\\\\.\\DISPLAY1";
        // Exact and case variants.
        assert!(monitor_id_matches("\\\\.\\DISPLAY1", canonical));
        assert!(monitor_id_matches("\\\\.\\display1", canonical));
        // JSON-escaped form copied verbatim by the model.
        assert!(monitor_id_matches("\\\\\\\\.\\\\DISPLAY1", canonical));
        assert!(monitor_id_matches("\\\\.\\\\DISPLAY1", canonical));
        // Bare device name.
        assert!(monitor_id_matches("DISPLAY1", canonical));
        // monitor-N style ids still work.
        assert!(monitor_id_matches("monitor-2", "monitor-2"));
        assert!(!monitor_id_matches("monitor-2", "monitor-3"));
        // Different device must not match.
        assert!(!monitor_id_matches("DISPLAY2", canonical));
        assert!(!monitor_id_matches("\\\\.\\DISPLAY2", canonical));
        assert!(!monitor_id_matches("", canonical));
    }

    #[test]
    fn monitor_ids_are_unique() {
        // Live check on the dev machine: enumeration must produce stable,
        // non-empty, unique ids (disconnects simply vanish on re-list).
        if let Ok(monitors) = list_monitors() {
            let ids: std::collections::HashSet<&str> =
                monitors.iter().map(|m| m.id.as_str()).collect();
            assert_eq!(ids.len(), monitors.len(), "duplicate monitor ids");
            for m in &monitors {
                assert!(!m.id.is_empty());
                assert!(m.width > 0 && m.height > 0);
            }
        }
    }
}
