// Bundled ffmpeg/ffprobe provisioning for mtmd video decoding.
//
// llama.cpp's mtmd video pipeline shells out to `ffprobe`/`ffmpeg`
// found via the server process PATH. Two failure modes follow:
//   - no ffmpeg at all            -> "ffprobe failed" 400s
//   - an ancient ffmpeg (e.g. a
//     2013 build pulled in by an old Python package) -> the modern
//     probe arguments (`-show_program_version`, `stream_side_data`,
//     `cache:pipe:0`, `-read_ahead_limit`) are rejected and the probe
//     returns nothing, producing the same opaque 400.
//
// To make video input deterministic we ship our own static build:
// downloaded once into <app-data>/ffmpeg/ and prepended to the
// llama-server child's PATH, so mtmd always resolves a compatible
// pair regardless of what the user has installed.

use std::io::Write;
use std::path::{Path, PathBuf};

/// gyan.dev "release essentials" — fully static win64 build, redistributable.
/// The URL redirects to the current release package.
#[cfg(windows)]
const FFMPEG_ARCHIVE_URL: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

/// Directory holding the bundled binaries, next to the rest of app data.
pub fn ffmpeg_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    crate::bootstrap::resolve_app_data_dir(&cwd).join("ffmpeg")
}

/// Returns the directory to prepend to the llama-server PATH, downloading
/// and extracting the bundled build on first use. Returns None on
/// non-Windows targets (PATH left untouched — distro ffmpeg expected) or
/// when provisioning fails; callers then keep the inherited PATH.
#[cfg(windows)]
pub async fn ensure_ffmpeg_dir() -> Option<PathBuf> {
    // Serialize provisioning: the startup prefetch and the first video
    // attach can race — without this both would download the archive.
    static IN_FLIGHT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = IN_FLIGHT.lock().await;
    let dir = ffmpeg_dir();
    if has_binaries(&dir) {
        return Some(dir);
    }
    match provision(&dir).await {
        Ok(()) => {
            if has_binaries(&dir) {
                println!("[FFMPEG] bundled ffmpeg ready at {}", dir.display());
                Some(dir)
            } else {
                eprintln!("[FFMPEG] archive extracted but binaries missing");
                None
            }
        }
        Err(e) => {
            eprintln!("[FFMPEG] provisioning failed: {e}");
            None
        }
    }
}

#[cfg(not(windows))]
pub async fn ensure_ffmpeg_dir() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn has_binaries(dir: &Path) -> bool {
    ["ffmpeg.exe", "ffprobe.exe"]
        .iter()
        .all(|n| dir.join(n).is_file())
}

#[cfg(windows)]
async fn provision(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;

    let zip_path = dir.join("ffmpeg-essentials.zip");
    let part_path = dir.join("ffmpeg-essentials.zip.part");

    // Resume-capable streaming download. No total timeout: the archive is
    // ~115 MB and slow links must not abort it mid-flight.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let existing = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    let mut req = client.get(FFMPEG_ARCHIVE_URL);
    if existing > 0 {
        req = req.header("Range", format!("bytes={}-", existing));
    }
    let resp = req.send().await.map_err(|e| format!("download: {e}"))?;
    if existing > 0 && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        // Server ignored Range — restart cleanly.
        let _ = std::fs::remove_file(&part_path);
    }
    if resp.status() != reqwest::StatusCode::OK
        && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT
    {
        return Err(format!("download http {}", resp.status()));
    }

    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(existing > 0)
        .write(true)
        .truncate(existing == 0)
        .open(&part_path)
        .map_err(|e| e.to_string())?;

    let total = resp.content_length().unwrap_or(0) + existing;
    let mut downloaded = existing;
    let mut stream = resp.bytes_stream();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("download stream: {e}"))?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        if downloaded % (10 * 1024 * 1024) < chunk.len() as u64 {
            println!(
                "[FFMPEG] downloading ffmpeg essentials: {:.0} MB",
                downloaded as f64 / 1048576.0
            );
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    let _ = total;

    std::fs::rename(&part_path, &zip_path).map_err(|e| e.to_string())?;
    extract_essentials(&zip_path, dir)?;
    let _ = std::fs::remove_file(&zip_path);
    Ok(())
}

/// Extract only `bin/ffmpeg.exe` and `bin/ffprobe.exe` from the gyan
/// essentials archive — the rest (docs, presets, extra tools) is dead
/// weight on disk.
#[cfg(windows)]
fn extract_essentials(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {e}"))?;

    let wanted = ["ffmpeg.exe", "ffprobe.exe"];
    let mut found = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        // Entries look like `ffmpeg-9.1-essentials_build/bin/ffmpeg.exe`.
        let base = name.rsplit(['/', '\\']).next().unwrap_or("");
        let in_bin = name
            .rsplit(['/', '\\'])
            .nth(1)
            .map(|d| d.eq_ignore_ascii_case("bin"))
            .unwrap_or(false);
        if !in_bin || !wanted.iter().any(|w| base.eq_ignore_ascii_case(w)) {
            continue;
        }
        let out = dest.join(base);
        let mut out_file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        found += 1;
    }
    if found != wanted.len() {
        return Err(format!("expected {} binaries, found {}", wanted.len(), found));
    }
    Ok(())
}
