// Video attachment validation and staging for mtmd.
//
// llama.cpp decodes video through an ffmpeg subprocess (libmtmd) and
// samples frames at --video-fps. The server accepts an `input_video`
// content part whose `url` field is a `file://<name>` URL resolved
// against --media-path (raw base64 in `data` also works but inflates the
// request body ~33% and caps file size — file:// has neither limit).
//
// We validate extension + size + container sniff, then stage the file
// into the media dir (hardlink) and hand llama-server the file:// URL.

use std::path::Path;

use crate::vision::error::{
    image_invalid, image_too_large, VisionError, VISION_IMAGE_TOO_LARGE,
};
use crate::vision::stage::stage_media;

/// Hard cap per video. The file is streamed from disk by the server, so
/// the ceiling only guards against absurd inputs — ffmpeg decode time
/// and the sampled-frame token count are the real costs. 512 MiB covers
/// long screen recordings while staying sane on 16 GB machines.
pub const MAX_VIDEO_BYTES: u64 = 512 * 1024 * 1024;
/// Videos are far heavier than images (each yields dozens-hundreds of
/// visual tokens). One per message keeps the context budget predictable.
pub const MAX_VIDEOS_PER_MESSAGE: usize = 1;

#[derive(Debug, Clone)]
pub struct PreparedVideo {
    pub file_name: String,
    /// e.g. "video/mp4"
    pub mime: &'static str,
    /// `file://<staged-name>` URL for `input_video.url` (--media-path).
    pub url: String,
    pub size_bytes: u64,
}

fn mime_for_ext(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        "mkv" => Some("video/x-matroska"),
        "webm" => Some("video/webm"),
        "avi" => Some("video/x-msvideo"),
        "wmv" => Some("video/x-ms-wmv"),
        "flv" => Some("video/x-flv"),
        "mpg" | "mpeg" => Some("video/mpeg"),
        "3gp" | "3g2" => Some("video/3gpp"),
        "ts" | "mts" | "m2ts" => Some("video/mp2t"),
        _ => None,
    }
}

pub fn is_video_extension(ext: &str) -> bool {
    mime_for_ext(ext).is_some()
}

/// Cheap container sniff — ffmpeg does the real probing, this only stops
/// a renamed .txt from reaching the server.
fn sniff_container(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    // ISO BMFF (mp4/mov/m4v): "....ftyp"
    if &bytes[4..8] == b"ftyp" {
        return true;
    }
    // EBML (mkv/webm)
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return true;
    }
    // AVI: "RIFF....AVI "
    if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"AVI " {
        return true;
    }
    // FLV
    if bytes.starts_with(b"FLV") {
        return true;
    }
    // MPEG-PS/TS-ish and raw H264 start codes
    if bytes.starts_with(&[0x00, 0x00, 0x01]) || bytes.starts_with(&[0x00, 0x00, 0x00, 0x01]) {
        return true;
    }
    // WMV/ASF header GUID starts with 30 26 B2 75
    if bytes.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        return true;
    }
    false
}

/// Validate `path` and produce the mtmd-ready video payload.
pub fn prepare_video(path: &Path) -> Result<PreparedVideo, VisionError> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video")
        .to_string();

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let declared_mime = mime_for_ext(ext)
        .ok_or_else(|| image_invalid(&file_name, &format!("unsupported video extension '.{}'", ext)))?;

    let meta = std::fs::metadata(path)
        .map_err(|e| image_invalid(&file_name, &format!("unreadable: {e}")))?;
    if !meta.is_file() {
        return Err(image_invalid(&file_name, "not a regular file"));
    }
    if meta.len() == 0 {
        return Err(image_invalid(&file_name, "empty file"));
    }
    if meta.len() > MAX_VIDEO_BYTES {
        return Err(VisionError::new(
            VISION_IMAGE_TOO_LARGE,
            image_too_large(
                &file_name,
                meta.len() as f64 / 1_000_000.0,
                (MAX_VIDEO_BYTES / 1_000_000) as u64,
            )
            .message,
            format!("file={} size={} max={}", file_name, meta.len(), MAX_VIDEO_BYTES),
        ));
    }

    // Header sniff on the first bytes only — don't read the whole file twice.
    let head = {
        use std::io::Read;
        let mut f = std::fs::File::open(path)
            .map_err(|e| image_invalid(&file_name, &format!("read failed: {e}")))?;
        let mut buf = [0u8; 64];
        let n = f.read(&mut buf).map_err(|e| image_invalid(&file_name, &format!("read failed: {e}")))?;
        buf[..n].to_vec()
    };
    if !sniff_container(&head) {
        return Err(image_invalid(
            &file_name,
            "unrecognized video container (expected mp4/mov/mkv/webm/avi/...)",
        ));
    }

    let url = stage_media(path, &file_name, ext)?;
    Ok(PreparedVideo {
        file_name,
        mime: declared_mime,
        url,
        size_bytes: meta.len(),
    })
}

/// Build the content part llama-server expects.
/// `url` is a `file://` URL resolved against the server's --media-path.
pub fn video_content_part(vid: &PreparedVideo) -> serde_json::Value {
    serde_json::json!({
        "type": "input_video",
        "input_video": { "url": vid.url }
    })
}

/// Text marker persisted in the message body so history stays readable
/// even though the video is only sent on the current turn.
pub fn history_marker(vid: &PreparedVideo) -> String {
    format!(
        "\n\n--- Video: {} ({:.1} Mo, {}) ---\n",
        vid.file_name,
        vid.size_bytes as f64 / 1_000_000.0,
        vid.mime
    )
}
