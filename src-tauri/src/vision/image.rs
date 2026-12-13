// Image attachment validation and data-URL encoding for mtmd.
//
// llama.cpp's mtmd decoder accepts PNG, JPEG, WebP, GIF and BMP.
// We validate extension AND magic bytes (cheap corruption sniff),
// enforce a size cap, then hand llama-server a base64 data-URL inside a
// `{"type":"image_url"}` content part — never raw paths or text.

use std::path::Path;

use base64::Engine;

use crate::vision::error::{
    image_format_unsupported, image_invalid, image_too_large, VisionError,
    VISION_IMAGE_TOO_LARGE,
};

/// Hard cap per image. mtmd re-encodes server-side; 20 MB covers
/// phone photos while keeping request bodies sane.
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
/// llama-server accepts several images per request; keep a sane bound.
pub const MAX_IMAGES_PER_MESSAGE: usize = 4;

#[derive(Debug, Clone)]
pub struct PreparedImage {
    pub file_name: String,
    /// e.g. "image/png"
    pub mime: &'static str,
    /// "data:image/png;base64,..."
    pub data_url: String,
    pub size_bytes: u64,
}

fn mime_for_ext(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

pub fn is_image_extension(ext: &str) -> bool {
    mime_for_ext(ext).is_some()
}

/// Sniff the real format from magic bytes — extensions lie.
fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

/// Validate `path` and produce the mtmd-ready data URL.
pub fn prepare_image(path: &Path, max_dimension: u32) -> Result<PreparedImage, VisionError> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image")
        .to_string();

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let declared_mime = mime_for_ext(ext)
        .ok_or_else(|| image_format_unsupported(&file_name, ext))?;

    let meta = std::fs::metadata(path)
        .map_err(|e| image_invalid(&file_name, &format!("unreadable: {e}")))?;
    if !meta.is_file() {
        return Err(image_invalid(&file_name, "not a regular file"));
    }
    if meta.len() == 0 {
        return Err(image_invalid(&file_name, "empty file"));
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(VisionError::new(
            VISION_IMAGE_TOO_LARGE,
            image_too_large(
                &file_name,
                meta.len() as f64 / 1_000_000.0,
                (MAX_IMAGE_BYTES / 1_000_000) as u64,
            )
            .message,
            format!("file={} size={} max={}", file_name, meta.len(), MAX_IMAGE_BYTES),
        ));
    }

    // Read at most a header for sniffing + full body for base64.
    let bytes = std::fs::read(path)
        .map_err(|e| image_invalid(&file_name, &format!("read failed: {e}")))?;
    let sniffed = sniff_mime(&bytes)
        .ok_or_else(|| image_invalid(&file_name, "unrecognized image magic bytes"))?;
    // Extension and content must agree — a .png that's really a .txt
    // must not reach the decoder.
    if sniffed != declared_mime {
        return Err(image_invalid(
            &file_name,
            &format!("extension .{} but content is {}", ext, sniffed),
        ));
    }

    // Check image dimensions if we can parse them
    if let Ok((width, height)) = get_image_dimensions(&bytes) {
        if width > max_dimension || height > max_dimension {
            return Err(VisionError::new(
                VISION_IMAGE_TOO_LARGE,
                format!(
                    "Image '{}' dimensions {}x{} exceed max {}px. Please resize or compress the image.",
                    file_name, width, height, max_dimension
                ),
                format!("file={} dims={}x{} max={}", file_name, width, height, max_dimension),
            ));
        }
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(PreparedImage {
        file_name,
        mime: declared_mime,
        data_url: format!("data:{};base64,{}", declared_mime, b64),
        size_bytes: meta.len(),
    })
}

/// Build the OpenAI-style content part llama-server expects.
pub fn image_url_part(img: &PreparedImage) -> serde_json::Value {
    serde_json::json!({
        "type": "image_url",
        "image_url": { "url": img.data_url }
    })
}

/// Text marker persisted in the message body so history stays readable
/// even though images are only sent on the current turn.
/// The AI response will be appended after this marker in the assistant message.
pub fn history_marker(img: &PreparedImage) -> String {
    format!(
        "\n\n--- Image: {} ({:.1} Mo, {}) ---\n",
        img.file_name,
        img.size_bytes as f64 / 1_000_000.0,
        img.mime
    )
}

/// Extract image dimensions from raw bytes for common formats
fn get_image_dimensions(bytes: &[u8]) -> Result<(u32, u32), ()> {
    // PNG: dimensions are at offset 16-24 (IHDR chunk)
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) && bytes.len() >= 24 {
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Ok((width, height));
    }
    
    // JPEG: need to parse SOF markers
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            // SOF0-SOF15 markers (excluding DHT, JPG, DAC)
            if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
                let height = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let width = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Ok((width, height));
            }
            // Skip to next marker
            if i + 3 < bytes.len() {
                let segment_len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
                i += 2 + segment_len;
            } else {
                break;
            }
        }
    }
    
    // BMP: dimensions are at offset 18-26
    if bytes.starts_with(b"BM") && bytes.len() >= 26 {
        let width = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as u32;
        let height = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).abs() as u32;
        return Ok((width, height));
    }
    
    // GIF: dimensions are at offset 6-10
    if (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) && bytes.len() >= 10 {
        let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return Ok((width, height));
    }
    
    // WebP: complex parsing, skip for now
    
    Err(())
}
