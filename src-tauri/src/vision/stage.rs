// Media staging for llama-server's --media-path file:// loading.
//
// Sending media as base64 inflates the JSON body by ~33% and forces a
// hard size ceiling. llama-server (build >= ~13300) accepts
// `input_video.url` / `input_audio.url` as `file://<name>` URLs resolved
// against --media-path, with path-traversal validation server-side.
// We stage each attachment into <app-data>/media/ via hardlink (copy
// fallback) under an opaque ASCII name — no URL encoding needed — and
// the staged name is what goes into the content part.
//
// Staged entries are transient: they are rebuilt from the original path
// on every send, and the whole directory is wiped at app startup.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::vision::error::{image_invalid, VisionError};

/// Directory llama-server is allowed to read media from. Created lazily
/// by stage_media and eagerly at startup so --media-path always sees a
/// valid directory (arg.cpp rejects non-directories).
pub fn media_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    crate::bootstrap::resolve_app_data_dir(&cwd).join("media")
}

/// Wipe staged media leftovers from previous sessions. Called once at
/// startup — no send can be in flight that early.
pub fn cleanup_staging() {
    let dir = media_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Stage `src` into the media dir and return its `file://` URL.
/// The returned URL is a bare `file://<name>` — llama-server resolves it
/// relative to --media-path.
pub fn stage_media(src: &Path, file_name: &str, ext: &str) -> Result<String, VisionError> {
    let dir = media_dir();
    std::fs::create_dir_all(&dir).map_err(|e| {
        image_invalid(file_name, &format!("media staging dir unavailable: {e}"))
    })?;

    // Opaque unique name: timestamp + hash of path+size+mtime keeps it
    // ASCII-safe (file:// URLs are not percent-decoded server-side) and
    // collision-free even for same-named files edited between sends.
    let meta = std::fs::metadata(src)
        .map_err(|e| image_invalid(file_name, &format!("unreadable: {e}")))?;
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    meta.len().hash(&mut h);
    if let Ok(mtime) = meta.modified() {
        if let Ok(d) = mtime.duration_since(UNIX_EPOCH) {
            d.as_nanos().hash(&mut h);
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staged_name = format!("m{:x}{:016x}.{}", nanos, h.finish(), ext);
    let dst = dir.join(&staged_name);

    if !dst.exists() {
        // Hardlink first: instant and zero extra disk. Falls back to a
        // real copy across volumes (different drive letters).
        if std::fs::hard_link(src, &dst).is_err() {
            std::fs::copy(src, &dst).map_err(|e| {
                image_invalid(file_name, &format!("media staging failed: {e}"))
            })?;
        }
    }

    Ok(format!("file://{}", staged_name))
}
