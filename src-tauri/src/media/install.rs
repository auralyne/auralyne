//! Lazy installation of media engines and models.
//!
//! Nothing is downloaded at app install time. On first use the manager
//! calls `ensure_installed`, which:
//!   1. preflights disk space,
//!   2. downloads each file to `<dir>/<rel_path>.part` with HTTP Range
//!      resume (same pattern as the marketplace downloader),
//!   3. verifies size (+ SHA-256 when the catalog pins one),
//!   4. atomically renames .part → final,
//!   5. for the engine zip: extracts `sd-server` (+ extra members) and
//!      runs a smoke test (`sd-server --help` must exit 0).
//!
//! Progress is reported through the job's byte counters; cancellation
//! is honoured between chunks and between files. `.part` files are
//! resumed on the next attempt — an interrupted install never restarts
//! from zero.

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use super::types::{CatalogModel, EngineAsset, MediaFile};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Download `files` into `root` (each `rel_path` is preserved).
/// `on_progress(done,total)` is invoked ~4x/second.
#[allow(clippy::too_many_arguments)]
pub async fn download_files(
    root: &Path,
    files: &[MediaFile],
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(u64, u64) + Send + Sync),
    on_verify: &(dyn Fn() + Send + Sync),
) -> MediaResult<()> {
    let total: u64 = files.iter().map(|f| f.size_bytes).sum();
    // Preflight: need total + 5% margin on the target volume.
    let need = (total as f64 * 1.05) as u64;
    if let Some((avail, _)) = crate::core::free_space_for_path(root) {
        if avail < need {
            return Err(MediaError::new(
                MediaErrorCode::InsufficientDisk,
                format!(
                    "need {} MB, {} MB free",
                    need / (1024 * 1024),
                    avail / (1024 * 1024)
                ),
            ));
        }
    }

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;

    let mut done: u64 = files
        .iter()
        .map(|f| part_size(root, f))
        .sum();
    on_progress(done, total);

    for file in files {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::cancelled());
        }
        download_one(&client, root, file, cancel, &mut done, total, on_progress, on_verify).await?;
    }
    Ok(())
}

fn part_path(root: &Path, rel: &str) -> PathBuf {
    root.join(format!("{}.part", rel))
}

fn final_path(root: &Path, rel: &str) -> PathBuf {
    root.join(rel)
}

fn part_size(root: &Path, f: &MediaFile) -> u64 {
    std::fs::metadata(part_path(root, &f.rel_path))
        .map(|m| m.len())
        .unwrap_or(0)
}

/// True when the final file exists with the expected size (or any size
/// when the catalog doesn't pin one).
pub fn file_ready(root: &Path, f: &MediaFile) -> bool {
    let p = final_path(root, &f.rel_path);
    match std::fs::metadata(&p) {
        Ok(m) => f.size_bytes == 0 || m.len() == f.size_bytes,
        Err(_) => false,
    }
}

/// True when every file of the set is present and correctly sized.
pub fn all_ready(root: &Path, files: &[MediaFile]) -> bool {
    files.iter().all(|f| file_ready(root, f))
}

#[allow(clippy::too_many_arguments)]
async fn download_one(
    client: &reqwest::Client,
    root: &Path,
    file: &MediaFile,
    cancel: &AtomicBool,
    done: &mut u64,
    total: u64,
    on_progress: &(dyn Fn(u64, u64) + Send + Sync),
    on_verify: &(dyn Fn() + Send + Sync),
) -> MediaResult<()> {
    let dest = final_path(root, &file.rel_path);
    let part = part_path(root, &file.rel_path);

    // Already complete?
    if file_ready(root, file) {
        return Ok(());
    }
    // A .part holding the full file just needs the rename.
    if file.size_bytes > 0 && part_size(root, file) >= file.size_bytes {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::rename(&part, &dest).map_err(|e| {
            MediaError::new(MediaErrorCode::DownloadFailed, format!("rename: {}", e))
        })?;
        return Ok(());
    }

    if let Some(parent) = part.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            MediaError::new(MediaErrorCode::Internal, format!("mkdir: {}", e))
        })?;
    }

    let existing = part_size(root, file);
    let mut req = client.get(&file.url);
    if existing > 0 && (file.size_bytes == 0 || existing < file.size_bytes) {
        req = req.header("Range", format!("bytes={}-", existing));
    }
    let resp = req.send().await.map_err(|e| {
        MediaError::new(MediaErrorCode::NetworkError, format!("{}: {}", file.rel_path, e))
    })?;
    if !resp.status().is_success() && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(MediaError::new(
            MediaErrorCode::DownloadFailed,
            format!("{}: HTTP {}", file.rel_path, resp.status()),
        ));
    }
    let resume_ok = existing > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if existing > 0 && !resume_ok {
        let _ = std::fs::remove_file(&part);
        *done = done.saturating_sub(existing);
    }

    let mut out = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resume_ok)
        .truncate(!resume_ok)
        .open(&part)
        .await
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;

    let mut stream = resp.bytes_stream();
    let mut last_emit = Instant::now() - std::time::Duration::from_millis(250);
    let file_start_done = *done;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::cancelled());
        }
        // Per-chunk read timeout: connect_timeout only covers the
        // handshake — a stalled HF stream would otherwise hang the job
        // forever while the UI bar looks frozen. 120 s without a single
        // byte is a dead connection, not a slow one; the .part file is
        // kept so the next attempt resumes where it stopped.
        let chunk = match tokio::time::timeout(
            std::time::Duration::from_secs(120),
            stream.next(),
        )
        .await
        {
            Err(_) => {
                return Err(MediaError::new(
                    MediaErrorCode::NetworkError,
                    format!("{}: download stalled (no data for 120s)", file.rel_path),
                ))
            }
            Ok(Some(Ok(c))) => c,
            Ok(Some(Err(e))) => {
                return Err(MediaError::new(
                    MediaErrorCode::DownloadFailed,
                    format!("{}: stream {}", file.rel_path, e),
                ))
            }
            Ok(None) => break,
        };
        tokio::io::AsyncWriteExt::write_all(&mut out, &chunk)
            .await
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        *done += chunk.len() as u64;
        if last_emit.elapsed() >= std::time::Duration::from_millis(250) {
            last_emit = Instant::now();
            on_progress(*done, total);
        }
    }
    drop(out);
    let _ = file_start_done;

    // Completeness check: short file = failure (kept .part for resume).
    let final_size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if file.size_bytes > 0 && final_size < file.size_bytes {
        return Err(MediaError::new(
            MediaErrorCode::DownloadFailed,
            format!(
                "{}: incomplete ({} / {} bytes)",
                file.rel_path, final_size, file.size_bytes
            ),
        ));
    }

    // SHA-256 verification when the catalog pins one. Runs on a blocking
    // thread: hashing multi-GB files in debug builds takes minutes and
    // must not stall the async runtime (UI progress, llama streaming…).
    if let Some(expected) = &file.sha256 {
        on_verify();
        let part_for_hash = part.clone();
        let actual = tokio::task::spawn_blocking(move || sha256_file(&part_for_hash))
            .await
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))??;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&part);
            return Err(MediaError::new(
                MediaErrorCode::CorruptFile,
                format!("{}: sha256 mismatch", file.rel_path),
            ));
        }
    }

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::rename(&part, &dest).map_err(|e| {
        MediaError::new(MediaErrorCode::DownloadFailed, format!("rename: {}", e))
    })?;
    on_progress(*done, total);
    Ok(())
}

fn sha256_file(path: &Path) -> MediaResult<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    Ok(format!("{:x}", h.finalize()))
}

/// Download + extract the sd.cpp engine zip for `asset` into `dest_dir`.
/// Returns the absolute path of the server binary.
/// `cudart` companion zips (extra_members on OTHER assets — the CUDA
/// runtime zip is a separate release asset) are downloaded alongside.
pub async fn install_engine_zip(
    dest_dir: &Path,
    asset: &EngineAsset,
    release_base: &str,
    release_tag: &str,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> MediaResult<PathBuf> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;

    // Companion zips named in extra_members are separate release assets.
    let mut zips = vec![asset.url.clone()];
    for extra in &asset.extra_members {
        zips.push(format!("{}/{}/{}", release_base, release_tag, extra));
    }

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;

    let zip_dir = dest_dir.join("_dl");
    std::fs::create_dir_all(&zip_dir).ok();
    let mut total = 0u64;
    // Resume-aware: bytes already sitting in .part files count as done.
    let mut downloaded: u64 = zips
        .iter()
        .map(|u| {
            let fname = u.rsplit('/').next().unwrap_or("engine.zip");
            std::fs::metadata(zip_dir.join(format!("{}.part", fname)))
                .map(|m| m.len())
                .unwrap_or(0)
        })
        .sum();

    for (i, url) in zips.iter().enumerate() {
        let fname = url.rsplit('/').next().unwrap_or("engine.zip").to_string();
        let zpath = zip_dir.join(&fname);
        let part = zip_dir.join(format!("{}.part", fname));
        // Size via HEAD (assets report 0).
        let head = client.head(url).send().await.ok();
        let size = head
            .and_then(|r| r.headers().get(reqwest::header::CONTENT_LENGTH).cloned())
            .and_then(|v| v.to_str().ok().map(|s| s.to_string()))
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        total += size;

        if !(zpath.exists() && size > 0 && std::fs::metadata(&zpath).map(|m| m.len()).unwrap_or(0) == size)
        {
            let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let mut req = client.get(url);
            if existing > 0 && (size == 0 || existing < size) {
                req = req.header("Range", format!("bytes={}-", existing));
            }
            let resp = req.send().await.map_err(|e| {
                MediaError::new(MediaErrorCode::NetworkError, e.to_string())
            })?;
            if !resp.status().is_success() && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(MediaError::new(
                    MediaErrorCode::DownloadFailed,
                    format!("engine zip: HTTP {}", resp.status()),
                ));
            }
            let resume_ok = existing > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
            if existing > 0 && !resume_ok {
                let _ = std::fs::remove_file(&part);
                downloaded = downloaded.saturating_sub(existing);
            }
            let mut out = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(resume_ok)
                .truncate(!resume_ok)
                .open(&part)
                .await
                .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
            let mut stream = resp.bytes_stream();
            let mut last = Instant::now() - std::time::Duration::from_millis(250);
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(MediaError::cancelled());
                }
                match stream.next().await {
                    Some(Ok(c)) => {
                        tokio::io::AsyncWriteExt::write_all(&mut out, &c)
                            .await
                            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
                        downloaded += c.len() as u64;
                        if last.elapsed() >= std::time::Duration::from_millis(250) {
                            last = Instant::now();
                            on_progress(downloaded, total.max(1));
                        }
                    }
                    Some(Err(e)) => {
                        return Err(MediaError::new(
                            MediaErrorCode::DownloadFailed,
                            format!("engine zip stream: {}", e),
                        ))
                    }
                    None => break,
                }
            }
            drop(out);
            std::fs::rename(&part, &zpath).map_err(|e| {
                MediaError::new(MediaErrorCode::DownloadFailed, e.to_string())
            })?;
        } else {
            downloaded += size;
        }
        on_progress(downloaded, total.max(1));
        let _ = i;
    }

    // Extract every downloaded zip into dest_dir (flattened: sd.cpp
    // zips contain a top-level folder we strip).
    for url in &zips {
        let fname = url.rsplit('/').next().unwrap_or("engine.zip");
        let zpath = zip_dir.join(fname);
        extract_zip_flat(&zpath, dest_dir)?;
    }
    let _ = std::fs::remove_dir_all(&zip_dir);

    // Locate the server binary: prefer the declared name, else any
    // member ending in sd-server(.exe), else the first .exe on Windows
    // / first executable-looking file elsewhere.
    let bin = find_binary(dest_dir, &asset.binary_in_zip)
        .ok_or_else(|| {
            MediaError::new(
                MediaErrorCode::RuntimeUnavailable,
                format!("sd-server binary not found in {}", dest_dir.display()),
            )
        })?;
    Ok(bin)
}

fn extract_zip_flat(zip_path: &Path, dest: &Path) -> MediaResult<()> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| MediaError::new(MediaErrorCode::CorruptFile, e.to_string()))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| MediaError::new(MediaErrorCode::CorruptFile, e.to_string()))?;
        let name = entry
            .name()
            .map(|n| n.into_owned())
            .map_err(|e| MediaError::new(MediaErrorCode::CorruptFile, e.to_string()))?;
        if name.ends_with('/') {
            continue;
        }
        // Strip the first path component (release zips nest under
        // e.g. "sd-master-...-bin-win-vulkan-x64/").
        let rel = name.split_once('/').map(|(_, r)| r).unwrap_or(&name);
        if rel.is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let mut w = std::fs::File::create(&out)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        std::io::copy(&mut entry, &mut w)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

fn find_binary(dir: &Path, preferred: &str) -> Option<PathBuf> {
    // Direct hit first.
    let direct = dir.join(preferred);
    if direct.is_file() {
        return Some(direct);
    }
    // Search recursively (release zips may nest differently).
    let mut stack = vec![dir.to_path_buf()];
    let pref_name = Path::new(preferred)
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let fname = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if fname == pref_name || fname.contains("sd-server") || fname.contains("sd_server") {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Marker file recording that the engine finished its smoke test.
pub fn engine_ready_marker(engine_dir: &Path) -> PathBuf {
    engine_dir.join(".auralyne-ready")
}

pub fn mark_engine_ready(engine_dir: &Path) {
    let _ = std::fs::write(engine_ready_marker(engine_dir), "ok");
}

pub fn engine_is_ready(engine_dir: &Path) -> bool {
    if !engine_ready_marker(engine_dir).is_file() {
        return false;
    }
    find_binary(engine_dir, "sd-server").is_some()
        || find_binary(engine_dir, "sd-server.exe").is_some()
}

/// Shared cancel flag helper for callers holding Arc<AtomicBool>.
pub fn cancel_flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

/// Bytes still needed for `files` under `root`: zero for verified
/// finals, otherwise the declared size minus whatever the `.part`
/// resume file already holds.
pub fn missing_bytes(root: &Path, files: &[MediaFile]) -> u64 {
    files
        .iter()
        .map(|f| {
            if file_ready(root, f) {
                0
            } else {
                f.size_bytes.saturating_sub(part_size(root, f))
            }
        })
        .sum()
}

/// Delete a catalog model's payload files (final + `.part` partials)
/// under `root`. Files still referenced by OTHER catalog models —
/// shared text encoders/VAEs — are kept. Returns the paths that could
/// not be removed (e.g. locked by a running engine).
pub fn remove_model_files(root: &Path, model: &CatalogModel) -> Vec<PathBuf> {
    let all = super::catalog::catalog_models();
    let shared: std::collections::HashSet<&str> = all
        .iter()
        .filter(|m| m.id != model.id)
        .flat_map(|m| m.files.iter().map(|f| f.rel_path.as_str()))
        .collect();
    let mut failed = Vec::new();
    for f in &model.files {
        if shared.contains(f.rel_path.as_str()) {
            continue;
        }
        for suffix in ["", ".part"] {
            let p = root.join(format!("{}{}", f.rel_path, suffix));
            if p.exists() && std::fs::remove_file(&p).is_err() {
                failed.push(p);
            }
        }
        // Prune emptied type folders (checkpoints/, vae/, …) — remove_dir
        // only succeeds on empty dirs, so shared leftovers are safe.
        let file_path = root.join(&f.rel_path);
        let mut dir = file_path.parent().map(Path::to_path_buf);
        while let Some(d) = dir {
            if d == root || std::fs::remove_dir(&d).is_err() {
                break;
            }
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    failed
}
