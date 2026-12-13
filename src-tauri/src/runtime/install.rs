// Staging + installation: download → verify → extract → metadata → PENDING.
use super::assets::{self, SelectedAsset};
use super::download;
use super::github::GithubRelease;
use super::hardware::HardwareProfile;
use super::paths::RuntimePaths;
use super::state::{ManagerMeta, RuntimeMeta};
use std::path::{Path, PathBuf};

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn load_meta(paths: &RuntimePaths) -> ManagerMeta {
    std::fs::read_to_string(paths.meta_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_meta(paths: &RuntimePaths, meta: &ManagerMeta) -> std::io::Result<()> {
    std::fs::create_dir_all(&paths.metadata)?;
    std::fs::write(paths.meta_file(), serde_json::to_string_pretty(meta)?)
}

/// Locate the llama-server binary inside an extracted tree (handles both
/// flat archives and archives with a single top-level folder).
pub fn find_server_in(dir: &Path) -> Option<PathBuf> {
    crate::core::find_llama_server(dir).or_else(|| {
        // One level of nesting: <dir>/<something>/llama-server[.exe]
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(found) = crate::core::find_llama_server(&p) {
                        return Some(found);
                    }
                }
            }
        }
        None
    })
}

/// Download + verify + extract + stage a selected asset. Returns the staged
/// version dir (still under versions/, NOT yet pending).
/// `on_state`/`on_progress` let the manager update status and emit events.
pub async fn stage_update(
    paths: &RuntimePaths,
    release: &GithubRelease,
    selected: &SelectedAsset,
    profile: &HardwareProfile,
    on_progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<(PathBuf, RuntimeMeta), String> {
    paths.ensure_dirs().map_err(|e| e.to_string())?;

    let asset = &selected.asset;
    // Filename-derived staging id keeps downloads idempotent per asset.
    // backend_version distinguishes e.g. cuda-12.4 from cuda-13.1 builds.
    let backend_key = if selected.class.backend_version.is_empty() {
        selected.class.backend.clone()
    } else {
        format!("{}-{}", selected.class.backend, selected.class.backend_version)
    };
    let stage_id = format!(
        "{}-{}-{}-{}",
        sanitize(&release.tag_name),
        profile.platform,
        profile.architecture,
        backend_key
    );
    let stage_dir = paths.versions.join(&stage_id);
    // Keep the archive's real extension: Linux llama.cpp assets are
    // .tar.gz and need the tar extractor, not the zip one.
    let lower_name = asset.name.to_lowercase();
    let archive_ext = if lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz") {
        "tar.gz"
    } else {
        "zip"
    };
    let archive_path = paths.downloads.join(format!("{}.{}", stage_id, archive_ext));

    // Download (resumable via .part).
    let outcome = download::download_archive(
        &asset.browser_download_url,
        &archive_path,
        asset.size,
        on_progress,
    )
    .await?;
    crate::logging::log_info_backend(&format!(
        "[RUNTIME] downloaded {} -> {} bytes, sha256 {}",
        outcome.path.display(),
        outcome.bytes,
        outcome.sha256
    ));

    // Integrity: official digest when present.
    download::verify_digest(&archive_path, asset.digest.as_deref())?;

    // Extract into a fresh staging dir.
    if stage_dir.exists() {
        std::fs::remove_dir_all(&stage_dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&stage_dir).map_err(|e| e.to_string())?;
    download::extract_archive_safe(&archive_path, &stage_dir)?;

    // CUDA runtimes ship a separate cudart-* companion archive that must be
    // extracted into the same directory (provides cudart64_*.dll etc.).
    if let Some(companion) = assets::find_companion(&release.assets, selected) {
        let comp_path = paths
            .downloads
            .join(format!("companion-{}.zip", sanitize(&companion.name)));
        let comp_outcome = download::download_archive(
            &companion.browser_download_url,
            &comp_path,
            companion.size,
            on_progress,
        )
        .await?;
        crate::logging::log_info_backend(&format!(
            "[RUNTIME] downloaded companion {} -> {} bytes",
            comp_outcome.path.display(),
            comp_outcome.bytes
        ));
        download::verify_digest(&comp_path, companion.digest.as_deref())?;
        download::extract_archive_safe(&comp_path, &stage_dir)?;
    }

    // Verify the expected executable exists.
    let server = find_server_in(&stage_dir)
        .ok_or_else(|| "staged runtime has no llama-server binary".to_string())?;
    if !server.is_file() {
        return Err("llama-server path is not a file".to_string());
    }

    let meta = RuntimeMeta {
        repository: super::github::REPOSITORY.to_string(),
        tag: release.tag_name.clone(),
        asset_id: asset.id,
        asset_name: asset.name.clone(),
        backend: selected.class.backend.clone(),
        platform: profile.platform.clone(),
        architecture: profile.architecture.clone(),
        digest: asset.digest.clone(),
        installed_at: now_iso(),
        status: "pending".to_string(),
    };
    Ok((stage_dir, meta))
}

/// Move a staged version to `pending/` and record it in manager.json.
pub fn mark_pending(paths: &RuntimePaths, stage_dir: &Path, meta: &RuntimeMeta) -> Result<(), String> {
    if paths.pending.exists() {
        std::fs::remove_dir_all(&paths.pending).map_err(|e| e.to_string())?;
    }
    if paths.pending.exists() {
        std::fs::remove_dir(&paths.pending).map_err(|e| e.to_string())?;
    }
    std::fs::rename(stage_dir, &paths.pending).map_err(|e| e.to_string())?;

    let mut m = load_meta(paths);
    m.pending = Some(meta.clone());
    save_meta(paths, &m).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_state_error(paths: &RuntimePaths, msg: &str) {
    let mut m = load_meta(paths);
    m.last_error = Some(msg.to_string());
    let _ = save_meta(paths, &m);
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect()
}
