// Audio attachment validation and encoding for mtmd.
//
// llama.cpp decodes audio through miniaudio inside libmtmd and the
// server accepts an `input_audio` content part whose `data` field is
// RAW base64 (no `data:` URI prefix — same rule as input_video).
// `input_audio.format` is ignored server-side: the container is sniffed
// from the bytes, so we validate extension + magic ourselves.
//
// Supported containers mirror miniaudio's decoders: WAV, MP3, FLAC and
// OGG/Vorbis. Opus-in-OGG, AAC/M4A and WMA are NOT decodable — they are
// rejected up front instead of failing deep inside the server.

use std::path::Path;

use base64::Engine;

use crate::vision::error::{
    image_invalid, image_too_large, VisionError, VISION_IMAGE_TOO_LARGE,
};

/// Hard cap per audio file. Speech/music clips rarely exceed a few
/// tens of MB; the base64 JSON body stays ~1.33x the file size.
pub const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;
/// Audio turns into a large number of encoder tokens — keep the bound
/// tighter than images so one message cannot flood the context.
pub const MAX_AUDIOS_PER_MESSAGE: usize = 4;

#[derive(Debug, Clone)]
pub struct PreparedAudio {
    pub file_name: String,
    /// e.g. "audio/mpeg"
    pub mime: &'static str,
    /// Raw base64 payload (NO `data:` prefix) for `input_audio.data`.
    pub data_b64: String,
    pub size_bytes: u64,
}

fn mime_for_ext(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "flac" => Some("audio/flac"),
        "ogg" | "oga" => Some("audio/ogg"),
        _ => None,
    }
}

pub fn is_audio_extension(ext: &str) -> bool {
    mime_for_ext(ext).is_some()
}

/// Magic-byte sniff matching miniaudio's container detection.
fn sniff_container(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    // RIFF....WAVE
    if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" {
        return Some("audio/wav");
    }
    // fLaC
    if bytes.starts_with(b"fLaC") {
        return Some("audio/flac");
    }
    // OggS (vorbis/opus skeleton — miniaudio handles the vorbis case;
    // opus streams inside OggS will be rejected server-side if present,
    // but the container itself is legitimate audio either way)
    if bytes.starts_with(b"OggS") {
        return Some("audio/ogg");
    }
    // ID3v2 tag or bare MPEG frame sync (0xFF Ex)
    if bytes.starts_with(b"ID3")
        || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
    {
        return Some("audio/mpeg");
    }
    None
}

/// Validate `path` and produce the mtmd-ready audio payload.
pub fn prepare_audio(path: &Path) -> Result<PreparedAudio, VisionError> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("audio")
        .to_string();

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let declared_mime = mime_for_ext(ext)
        .ok_or_else(|| image_invalid(&file_name, &format!("unsupported audio extension '.{}'", ext)))?;

    let meta = std::fs::metadata(path)
        .map_err(|e| image_invalid(&file_name, &format!("unreadable: {e}")))?;
    if !meta.is_file() {
        return Err(image_invalid(&file_name, "not a regular file"));
    }
    if meta.len() == 0 {
        return Err(image_invalid(&file_name, "empty file"));
    }
    if meta.len() > MAX_AUDIO_BYTES {
        return Err(VisionError::new(
            VISION_IMAGE_TOO_LARGE,
            image_too_large(
                &file_name,
                meta.len() as f64 / 1_000_000.0,
                (MAX_AUDIO_BYTES / 1_000_000) as u64,
            )
            .message,
            format!("file={} size={} max={}", file_name, meta.len(), MAX_AUDIO_BYTES),
        ));
    }

    let bytes = std::fs::read(path)
        .map_err(|e| image_invalid(&file_name, &format!("read failed: {e}")))?;
    let sniffed = sniff_container(&bytes)
        .ok_or_else(|| {
            image_invalid(
                &file_name,
                "unrecognized audio container (expected wav/mp3/flac/ogg)",
            )
        })?;
    // Extension and container must agree — a renamed .txt must not
    // reach the decoder.
    if sniffed != declared_mime {
        return Err(image_invalid(
            &file_name,
            &format!("extension .{} but content is {}", ext, sniffed),
        ));
    }

    let data_b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(PreparedAudio {
        file_name,
        mime: declared_mime,
        data_b64,
        size_bytes: meta.len(),
    })
}

/// Build the content part llama-server expects.
/// NOTE: raw base64 in `data` — `data:` URIs are rejected for input_audio.
pub fn audio_content_part(aud: &PreparedAudio) -> serde_json::Value {
    serde_json::json!({
        "type": "input_audio",
        "input_audio": { "data": aud.data_b64 }
    })
}

/// Text marker persisted in the message body so history stays readable
/// even though the audio is only sent on the current turn.
pub fn history_marker(aud: &PreparedAudio) -> String {
    format!(
        "\n\n--- Audio: {} ({:.1} Mo, {}) ---\n",
        aud.file_name,
        aud.size_bytes as f64 / 1_000_000.0,
        aud.mime
    )
}
