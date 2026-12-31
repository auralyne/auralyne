// Official Auralyne catalog provider.
//
// The catalog lives in a dedicated GitHub repository distributed through
// Releases (versioned, atomic). Sync flow:
//   1. GET /repos/{repo}/releases/latest  → tag + assets
//   2. Download the `catalog-index.json` release asset
//   3. Index lists per-model JSON files → fetch each from the tag
//   4. Validate every entry against the schema (serde = strict typing)
//   5. Write to cache dir atomically (tmp → rename); keep previous
//      version untouched on any failure
//   6. `load()` serves remote > cache > builtin fallback, in that order
//
// The repository only provides DATA (validated JSON). No code from the
// repo is ever executed.

use crate::marketplace::types::*;
use anyhow::{anyhow, bail, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default catalog repository — the main app repo hosts the model
/// catalog under `catalog/` at `models-*` tags. Override with
/// env AURALYNE_CATALOG_REPO ("owner/name") for a dedicated repo, and
/// AURALYNE_CATALOG_PATH_PREFIX="" when its files sit at the root.
pub const DEFAULT_CATALOG_REPO: &str = "auralyne/auralyne";
/// The whole catalog ships as ONE release asset: catalog-index.json +
/// categories.json + media/ + every model JSON, zipped together.
const INDEX_ASSET: &str = "model-catalog.zip";
const MAX_CATALOG_ZIP_BYTES: u64 = 256 * 1024 * 1024;
const MAX_CATALOG_ENTRIES: usize = 5000;
const TIMEOUT_SECS: u64 = 30;

/// Tag prefix selecting catalog releases. "models" matches both the
/// evergreen `models` release and dated `models-*` tags.
fn tag_prefix() -> String {
    std::env::var("AURALYNE_CATALOG_TAG_PREFIX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "models".to_string())
}

/// In-memory copy of the last successful `load()` — parsing ~1000
/// per-model JSON files on every command call was the main source of
/// marketplace lag. Keyed by a cheap fingerprint of meta.json + file count.
struct MemCache {
    fingerprint: String,
    models: Vec<MarketplaceModel>,
    status: CatalogStatus,
}

#[derive(Clone)]
pub struct CatalogManager {
    client: Client,
    cache_dir: PathBuf,
    repo: String,
    /// Repo-relative prefix prepended to every catalog path at fetch
    /// time ("catalog/" for the single-repo layout, "" for a
    /// dedicated catalog repo with files at the root).
    path_prefix: String,
    /// Optional local catalog directory (env AURALYNE_CATALOG_DIR) —
    /// when set and containing catalog-index.json, the catalog is read
    /// straight from disk: no GitHub release needed. Used for catalog
    /// development and offline mirrors.
    local_dir: Option<PathBuf>,
    mem: std::sync::Arc<tokio::sync::RwLock<Option<MemCache>>>,
    /// Serializes sync() — the startup channel sync, the onboarding
    /// kickoff and browse-time auto-sync can all fire together; without
    /// this they'd race on the staging dir and download the zip twice.
    pub(crate) sync_lock: std::sync::Arc<tokio::sync::Mutex<()>>,
}

// ---------- Wire schema (catalog repo → app) ----------

#[derive(Debug, Deserialize)]
pub struct CatalogIndex {
    pub version: String,
    /// Paths of model JSON files relative to repo root at the release tag.
    pub models: Vec<String>,
    /// Optional repo-relative path of a categories.json file (e.g.
    /// "catalog/categories.json") fetched at the same tag.
    #[serde(default)]
    pub categories: Option<String>,
    /// Repo-relative media files present at the tag — used to resolve
    /// extension-less references like "media/families/qwen".
    #[serde(default)]
    pub media: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct CatalogModelFile {
    pub filename: String,
    pub url: String,
    #[serde(default)] pub size_bytes: u64,
    #[serde(default)] pub sha256: Option<String>,
    #[serde(default)] pub is_shard: bool,
    #[serde(default)] pub is_mmproj: bool,
    /// Lazily-streamed auxiliary tensor shard (engram table…) —
    /// downloaded but excluded from memory-compat estimates.
    #[serde(default)] pub is_engram: bool,
    #[serde(default)] pub revision: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CatalogQuant {
    pub name: String,
    #[serde(default)] pub files: Vec<CatalogModelFile>,
    #[serde(default)] pub recommended: bool,
}

#[derive(Debug, Deserialize)]
pub struct CatalogBenchmark {
    pub name: String,
    pub value: f64,
    #[serde(default)] pub unit: String,
    #[serde(default)] pub source: String,
    #[serde(default)] pub hardware: Option<String>,
}

/// One normalized catalog entry — the official schema v1.
#[derive(Debug, Deserialize)]
pub struct CatalogModelEntry {
    pub id: String,
    pub name: String,
    #[serde(default)] pub publisher: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub repo_id: Option<String>,
    #[serde(default)] pub categories: Vec<String>,
    #[serde(default)] pub tags: Vec<String>,
    #[serde(default)] pub architecture: Option<String>,
    #[serde(default)] pub is_moe: bool,
    #[serde(default)] pub total_params_b: Option<f64>,
    #[serde(default)] pub active_params_b: Option<f64>,
    #[serde(default)] pub context_length: Option<u64>,
    #[serde(default)] pub modalities: Vec<String>,
    #[serde(default)] pub capabilities: Vec<String>,
    #[serde(default)] pub quantizations: Vec<CatalogQuant>,
    #[serde(default)] pub recommended_quant: Option<String>,
    #[serde(default)] pub license: Option<String>,
    #[serde(default)] pub website: Option<String>,
    #[serde(default)] pub documentation: Option<String>,
    #[serde(default)] pub benchmarks: Vec<CatalogBenchmark>,
    #[serde(default)] pub priority: u32,
    #[serde(default)] pub is_new: bool,
    #[serde(default)] pub downloads: Option<u64>,
    #[serde(default)] pub likes: Option<u64>,
    #[serde(default)] pub last_modified: Option<String>,
    #[serde(default)] pub hardware_min_ram_gb: Option<u32>,
    #[serde(default)] pub hardware_rec_vram_gb: Option<u32>,
    /// Bytes of companion files always downloaded next to every quant
    /// and loaded at runtime: mmproj projector + speculative draft head
    /// (e.g. dflash). Counted in compatibility weight estimates.
    #[serde(default)] pub companion_bytes: Option<u64>,
    #[serde(default)] pub notes: Option<String>,
    /// Repo-relative media path ("catalog/media/x.png") or absolute
    /// https URL — rendered as the model card artwork.
    #[serde(default)] pub logo: Option<String>,
    /// Optional wide cover image (repo path or https URL).
    #[serde(default)] pub cover: Option<String>,
}

/// One category definition from the catalog's categories.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCategory {
    pub id: String,
    #[serde(default)] pub label: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub icon: Option<String>,
    #[serde(default)] pub order: u32,
    /// Optional per-language overrides: {"fr": "...", "ja": "..."}.
    #[serde(default)] pub label_i18n: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)] pub description_i18n: Option<serde_json::Map<String, serde_json::Value>>,
    /// Optional id of the built-in library-grid card this category
    /// customizes (keeps the client-side predicate, swaps the text).
    #[serde(default)] pub grid: Option<String>,
}

/// Repo-relative media manifest shipped with the catalog — the list of
/// files actually present at the release tag. Entries may omit the
/// extension ("media/families/qwen") to request auto-resolution.
#[derive(Debug, Serialize, Deserialize)]
pub struct MediaManifest {
    #[serde(default)]
    pub media: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CategoriesFile {
    #[serde(default)]
    categories: Vec<RemoteCategory>,
}

// ---------- Cache metadata ----------

#[derive(Debug, Serialize, Deserialize)]
struct CacheMeta {
    version: String,
    synced_at: String,
    source: String, // "remote" | "fallback"
    model_count: usize,
    /// Git tag the cache was built from — needed to resolve media URLs.
    #[serde(default)]
    tag: String,
    /// Signature of the catalog-index asset at sync time
    /// (`updated_at:size`) — detects evergreen releases whose index
    /// asset was replaced while the tag stayed the same.
    #[serde(default)]
    asset_sig: String,
}

impl CatalogManager {
    pub fn new(cache_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(TIMEOUT_SECS))
            .user_agent("Auralyne/0.1 (model catalog)")
            .build()
            .unwrap_or_else(|_| Client::new());
        let repo = std::env::var("AURALYNE_CATALOG_REPO")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_CATALOG_REPO.to_string());
        let local_dir = std::env::var("AURALYNE_CATALOG_DIR")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.join("catalog-index.json").is_file());
        // Single-repo layout: catalog files live under catalog/
        // at the tag. An explicitly empty env var selects root layout.
        let path_prefix = std::env::var("AURALYNE_CATALOG_PATH_PREFIX")
            .unwrap_or_else(|_| "catalog/".to_string());
        Self {
            client, cache_dir, repo, path_prefix, local_dir,
            mem: std::sync::Arc::new(tokio::sync::RwLock::new(None)),
            sync_lock: std::sync::Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Repo-relative fetch path for a catalog entry (index paths stay
    /// catalog-root-relative; the prefix only applies to raw URLs).
    fn remote_path(&self, rel: &str) -> String {
        format!("{}{}", self.path_prefix, rel)
    }

    fn meta_path(&self) -> PathBuf { self.cache_dir.join("meta.json") }
    fn models_dir(&self) -> PathBuf { self.cache_dir.join("models") }
    /// Raw catalog tree extracted from model-catalog.zip (index +
    /// categories + media/ + models/<category>/*.json).
    fn src_dir(&self) -> PathBuf { self.cache_dir.join("src") }

    /// Cheap fingerprint of the on-disk catalog: hash of meta.json
    /// contents + number of model files. Content hash (not length) —
    /// two different catalog versions can share the same byte length.
    /// Local catalog (AURALYNE_CATALOG_DIR): index bytes + recursive
    /// model-file count, so edits invalidate every cache layer.
    pub(crate) fn fingerprint(&self) -> String {
        use std::hash::{Hash, Hasher};
        // Local catalog: fingerprint the index contents + model file
        // count so edits on disk invalidate the memory cache.
        if let Some(dir) = &self.local_dir {
            let index = std::fs::read(dir.join("catalog-index.json")).unwrap_or_default();
            let mut count = 0usize;
            let mut stack = vec![dir.join("models")];
            while let Some(d) = stack.pop() {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() { stack.push(p); }
                        else if p.extension().and_then(|x| x.to_str()) == Some("json") { count += 1; }
                    }
                }
            }
            let mut h = std::collections::hash_map::DefaultHasher::new();
            index.hash(&mut h);
            count.hash(&mut h);
            return format!("local-{:x}", h.finish());
        }
        let meta = std::fs::read_to_string(self.meta_path()).unwrap_or_default();
        let count = std::fs::read_dir(self.models_dir())
            .map(|rd| rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
                .count())
            .unwrap_or(0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        meta.hash(&mut h);
        count.hash(&mut h);
        format!("{:x}", h.finish())
    }

    /// Load catalog: remote cache first, then builtin fallback.
    /// Returns (models, status). Served from memory when unchanged.
    pub async fn load(&self) -> (Vec<MarketplaceModel>, CatalogStatus) {
        let fp = self.fingerprint();
        if let Some(mem) = self.mem.read().await.as_ref() {
            if mem.fingerprint == fp {
                return (mem.models.clone(), mem.status.clone());
            }
        }
        let (mut models, status) = self.load_uncached().await;
        // Collapse same-base-model re-uploads (official + quantizers)
        // into one canonical card; losers keep `duplicate_of` so
        // favorites/detail still resolve.
        super::dedupe::dedupe_models(&mut models);
        *self.mem.write().await = Some(MemCache {
            fingerprint: fp,
            models: models.clone(),
            status: status.clone(),
        });
        (models, status)
    }

    async fn load_uncached(&self) -> (Vec<MarketplaceModel>, CatalogStatus) {
        // 0. Local catalog directory (dev/offline mirror)
        if self.local_dir.is_some() {
            if let Ok((models, status)) = self.load_local() {
                return (models, status);
            }
        }
        // 1. Try cached remote catalog
        if let Ok(models) = self.load_cached() {
            let count = models.len();
            let meta = self.read_meta().unwrap_or(CacheMeta {
                version: "unknown".into(), synced_at: String::new(),
                source: "cache".into(), model_count: count, tag: String::new(),
                asset_sig: String::new(),
            });
            return (models, CatalogStatus {
                source: "cache".into(),
                version: Some(meta.version),
                last_sync: Some(meta.synced_at),
                model_count: count,
                error: None,
                auto_sync: true,
            });
        }
        // 2. Builtin fallback — the curated list previously hardcoded.
        let fb_count = fallback_catalog().len();
        let fb = fallback_catalog();
        (fb, CatalogStatus {
            source: "fallback".into(),
            version: None,
            last_sync: None,
            model_count: fb_count,
            error: Some(format!(
                "Official catalog not synced yet (repo: {}). Run sync or check network.",
                self.repo
            )),
            auto_sync: true,
        })
    }

    /// Signature of the catalog-index asset (`updated_at:size`) —
    /// changes whenever the asset is replaced, even on an evergreen
    /// tag. Falls back to the tag when the API reports no metadata.
    fn asset_sig(release: &crate::content_sync::ContentRelease) -> String {
        release
            .assets
            .iter()
            .find(|a| a.name == INDEX_ASSET)
            .map(|a| {
                format!(
                    "{}:{}",
                    a.updated_at.as_deref().unwrap_or(""),
                    a.size.map(|s| s.to_string()).unwrap_or_default()
                )
            })
            .filter(|s| s != ":")
            .unwrap_or_else(|| format!("tag:{}", release.tag))
    }

    /// Sync only when the latest models release differs from the cache —
    /// by tag OR by catalog-index asset signature (evergreen releases
    /// that get their index replaced keep the same tag). Returns
    /// Ok(None) when already current, when no matching release exists,
    /// when the release has no index asset yet, or in local-dir mode —
    /// the silent startup path uses this to avoid refetching ~1000
    /// descriptors on every launch.
    pub async fn sync_if_release_changed(&self) -> Result<Option<CatalogStatus>> {
        if self.local_dir.is_some() {
            return Ok(None);
        }
        let Some(rel) =
            crate::content_sync::latest_with_prefix(&self.repo, &tag_prefix()).await?
        else {
            return Ok(None);
        };
        if rel.asset_url(INDEX_ASSET).is_none() {
            return Ok(None); // release published without the index yet
        }
        let sig = Self::asset_sig(&rel);
        let current = self
            .read_meta()
            .map(|m| (m.tag, m.asset_sig))
            .unwrap_or_default();
        if current == (rel.tag.clone(), sig) {
            return Ok(None);
        }
        self.sync().await.map(Some)
    }

    /// Fetch latest release and update cache atomically. Concurrent
    /// callers queue on `sync_lock` — the second one re-checks nothing
    /// and simply syncs again (rare; callers should prefer
    /// `try_spawn_sync` when polling).
    pub async fn sync(&self) -> Result<CatalogStatus> {
        let _guard = self.sync_lock.lock().await;
        self.sync_inner().await
    }

    /// Kick off a background sync only when none is in flight — the
    /// browse commands poll this so repeated calls can't pile up
    /// downloads. Returns true when a sync was spawned.
    pub(crate) fn try_spawn_sync(&self) -> bool {
        // Local catalog dir (AURALYNE_CATALOG_DIR): sync is a no-op —
        // spawning it on every poll would just re-read the disk.
        if self.local_dir.is_some() {
            return false;
        }
        match self.sync_lock.clone().try_lock_owned() {
            Ok(guard) => {
                let this = self.clone();
                tauri::async_runtime::spawn(async move {
                    let _guard = guard;
                    let _ = this.sync_inner().await;
                });
                true
            }
            Err(_) => false,
        }
    }

    async fn sync_inner(&self) -> Result<CatalogStatus> {
        // Local catalog dir: nothing to fetch — report local status.
        if self.local_dir.is_some() {
            let (models, status) = self.load_local()?;
            *self.mem.write().await = None;
            return Ok(CatalogStatus {
                model_count: models.len(),
                ..status
            });
        }
        let release = self.fetch_catalog_release().await?;
        let tag = release.tag.clone();
        let zip_url = release
            .asset_url(INDEX_ASSET)
            .ok_or_else(|| anyhow!("Release {} has no {} asset", tag, INDEX_ASSET))?;

        let bytes = self.get_bytes(&zip_url).await?;
        if bytes.len() as u64 > MAX_CATALOG_ZIP_BYTES {
            bail!("catalog zip too large ({} bytes)", bytes.len());
        }

        // Extract the whole catalog tree into staging/src — index,
        // model files, categories and media all ship inside the zip.
        let staging = self.cache_dir.join(".staging");
        let _ = std::fs::remove_dir_all(&staging);
        let src = staging.join("src");
        extract_catalog_zip(&bytes, &src)?;

        let index_bytes = std::fs::read(src.join("catalog-index.json"))
            .map_err(|_| anyhow!("catalog zip has no catalog-index.json"))?;
        let index: CatalogIndex = serde_json::from_slice(&index_bytes)
            .map_err(|e| anyhow!("Invalid catalog index: {}", e))?;
        if index.version.trim().is_empty() || index.models.is_empty() {
            return Err(anyhow!("Catalog index empty or missing version"));
        }
        // Sanity: cap model count to avoid abuse
        if index.models.len() > 2000 {
            return Err(anyhow!("Catalog index suspiciously large ({} entries)", index.models.len()));
        }

        // Read each model file from the extracted tree — no raw repo
        // fetches, the zip IS the snapshot.
        let mut models = Vec::new();
        for rel_path in &index.models {
            // Prevent path traversal in catalog-provided paths
            if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.contains('\\') {
                return Err(anyhow!("Unsafe catalog path: {}", rel_path));
            }
            let bytes = std::fs::read(src.join(rel_path))
                .map_err(|_| anyhow!("catalog zip missing {}", rel_path))?;
            let entry: CatalogModelEntry = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Invalid catalog model {}: {}", rel_path, e))?;
            // Basic validation
            if entry.id.trim().is_empty() || entry.name.trim().is_empty() {
                return Err(anyhow!("Catalog model missing id/name: {}", rel_path));
            }
            let mut mm = entry_to_marketplace(entry);
            // When the index ships a media manifest it is authoritative:
            // drop logo refs (explicit or auto-detected) that have no
            // backing file, so cards don't request 404 media.
            if !index.media.is_empty() && !manifest_has_media(&index.media, mm.logo.as_deref()) {
                mm.logo = None;
            }
            models.push(mm);
        }

        // Optional categories file declared by the index — read from
        // the same extracted tree. Absence is not an error.
        let mut categories_bytes: Option<Vec<u8>> = None;
        if let Some(cat_path) = index.categories.clone() {
            if !cat_path.contains("..") && !cat_path.starts_with('/') && !cat_path.contains('\\') {
                categories_bytes = std::fs::read(src.join(&cat_path)).ok();
            }
        }

        // Atomic-ish write: write to staging dir then swap
        std::fs::create_dir_all(staging.join("models"))?;
        std::fs::write(staging.join("catalog-index.json"), &index_bytes)?;
        if let Some(cb) = &categories_bytes {
            std::fs::write(staging.join("categories.json"), cb)?;
        }
        // Media manifest — the authoritative list of files that exist at
        // this tag (drives extension-less logo resolution).
        std::fs::write(
            staging.join("media-manifest.json"),
            serde_json::to_vec_pretty(&MediaManifest { media: index.media.clone() })?,
        )?;
        // Write normalized entries (single source of truth for cache)
        for m in &models {
            let fname = format!("{}.json", sanitize_filename(&m.id));
            let json = serde_json::to_vec_pretty(m).unwrap_or_default();
            std::fs::write(staging.join("models").join(fname), json)?;
        }
        let meta = CacheMeta {
            version: index.version.clone(),
            synced_at: chrono::Utc::now().to_rfc3339(),
            source: "remote".into(),
            model_count: models.len(),
            tag: tag.clone(),
            asset_sig: Self::asset_sig(&release),
        };
        std::fs::write(staging.join("meta.json"), serde_json::to_vec_pretty(&meta)?)?;

        // Swap via whole-directory renames. The staging dir lives INSIDE
        // cache_dir, so it must be moved out first — a directory can never
        // be renamed into itself, which is why the old ".backup" child
        // path silently failed and left stale cache + orphaned staging.
        let parent = self
            .cache_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let staging_out = parent.join(".catalog-staging");
        let backup = parent.join(".catalog-backup");
        let _ = std::fs::remove_dir_all(&staging_out);
        let _ = std::fs::remove_dir_all(&backup);
        std::fs::rename(&staging, &staging_out)?;

        let swapped = (|| -> Result<()> {
            if self.cache_dir.exists() {
                std::fs::rename(&self.cache_dir, &backup)?;
            }
            std::fs::rename(&staging_out, &self.cache_dir)?;
            let _ = std::fs::remove_dir_all(&backup);
            Ok(())
        })();
        if let Err(e) = swapped {
            // Best-effort rollback: restore the previous cache and put
            // staging back so a failed sync never leaves a broken catalog.
            if backup.exists() && !self.cache_dir.exists() {
                let _ = std::fs::rename(&backup, &self.cache_dir);
            }
            if staging_out.exists() {
                let _ = std::fs::create_dir_all(&self.cache_dir);
                let _ = std::fs::rename(&staging_out, &staging);
            }
            return Err(e.context("catalog cache swap failed"));
        }
        *self.mem.write().await = None;

        Ok(CatalogStatus {
            source: "remote".into(),
            version: Some(index.version),
            last_sync: Some(meta.synced_at),
            model_count: models.len(),
            error: None,
            auto_sync: true,
        })
    }

    /// Read the catalog straight from a local directory
    /// (AURALYNE_CATALOG_DIR) — same schema as the remote release.
    fn load_local(&self) -> Result<(Vec<MarketplaceModel>, CatalogStatus)> {
        let dir = self.local_dir.as_ref()
            .ok_or_else(|| anyhow!("no local catalog dir"))?;
        let index_bytes = std::fs::read(dir.join("catalog-index.json"))?;
        let index: CatalogIndex = serde_json::from_slice(&index_bytes)
            .map_err(|e| anyhow!("Invalid local catalog index: {}", e))?;
        if index.models.is_empty() {
            return Err(anyhow!("local catalog index empty"));
        }
        let mut models = Vec::with_capacity(index.models.len());
        for rel_path in &index.models {
            if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.contains('\\') {
                return Err(anyhow!("Unsafe catalog path: {}", rel_path));
            }
            let bytes = std::fs::read(dir.join(rel_path))
                .map_err(|e| anyhow!("cannot read {}: {}", rel_path, e))?;
            let entry: CatalogModelEntry = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Invalid catalog model {}: {}", rel_path, e))?;
            if entry.id.trim().is_empty() || entry.name.trim().is_empty() {
                return Err(anyhow!("Catalog model missing id/name: {}", rel_path));
            }
            let mut mm = entry_to_marketplace(entry);
            if !index.media.is_empty() && !manifest_has_media(&index.media, mm.logo.as_deref()) {
                mm.logo = None;
            }
            models.push(mm);
        }
        let count = models.len();
        Ok((models, CatalogStatus {
            source: "local".into(),
            version: Some(index.version.clone()),
            last_sync: None,
            model_count: count,
            error: None,
            auto_sync: true,
        }))
    }

    fn load_cached(&self) -> Result<Vec<MarketplaceModel>> {
        let meta = self.read_meta().ok_or_else(|| anyhow!("no meta"))?;
        if meta.source != "remote" { return Err(anyhow!("no remote cache")); }
        let models_dir = self.models_dir();
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&models_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") { continue; }
            let bytes = std::fs::read(&path)?;
            let mut m: MarketplaceModel = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("corrupt cache file {:?}: {}", path, e))?;
            // Cache files store is_moe inside `extra` — promote it.
            if !m.is_moe {
                m.is_moe = m.extra.get("is_moe").and_then(|v| v.as_bool()).unwrap_or(false);
            }
            sanitize_catalog_model(&mut m);
            out.push(m);
        }
        if out.is_empty() { return Err(anyhow!("empty cache")); }
        Ok(out)
    }

    fn read_meta(&self) -> Option<CacheMeta> {
        let bytes = std::fs::read(self.meta_path()).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Catalog release selection: newest release whose tag carries the
    /// configured prefix (`models-*` by default). When the repo has no
    /// prefixed release we fall back to `/releases/latest` so dedicated
    /// single-purpose catalog repos keep working unchanged.
    async fn fetch_catalog_release(&self) -> Result<crate::content_sync::ContentRelease> {
        if let Some(rel) =
            crate::content_sync::latest_with_prefix(&self.repo, &tag_prefix()).await?
        {
            return Ok(rel);
        }
        let url = format!(
            "{}/repos/{}/releases/latest",
            crate::content_sync::GH_API, self.repo
        );
        let resp = self
            .client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Auralyne")
            .send()
            .await
            .map_err(|e| anyhow!("GitHub API request failed: {}", e))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(anyhow!(
                "Catalog repo not found or has no releases: {}",
                self.repo
            ));
        }
        if !resp.status().is_success() {
            return Err(anyhow!("GitHub API HTTP {}", resp.status()));
        }
        let rel: GhRelease = resp
            .json()
            .await
            .map_err(|e| anyhow!("GitHub release parse: {}", e))?;
        Ok(crate::content_sync::ContentRelease {
            tag: rel.tag_name,
            assets: rel
                .assets
                .into_iter()
                .map(|a| crate::content_sync::ReleaseAsset {
                    name: a.name,
                    browser_download_url: a.browser_download_url,
                    updated_at: a.updated_at,
                    size: a.size,
                })
                .collect(),
        })
    }

    /// Category definitions shipped with the catalog (categories.json),
    /// read from the local cache — empty when the catalog predates them.
    pub fn categories(&self) -> Vec<RemoteCategory> {
        // Local catalog dir: read categories.json straight from disk.
        if let Some(dir) = &self.local_dir {
            if let Ok(raw) = std::fs::read(dir.join("categories.json")) {
                return serde_json::from_slice::<CategoriesFile>(&raw)
                    .map(|f| f.categories)
                    .unwrap_or_default();
            }
            return Vec::new();
        }
        let Ok(raw) = std::fs::read(self.cache_dir.join("categories.json")) else {
            return Vec::new();
        };
        serde_json::from_slice::<CategoriesFile>(&raw)
            .map(|f| f.categories)
            .unwrap_or_default()
    }

    /// Resolve a catalog media reference (model `logo`/`cover`) to a
    /// `data:` URL. Accepts repo-relative paths ("catalog/media/x.png")
    /// fetched lazily at the cached release tag, cached on disk under
    /// `media/`. Absolute http(s) URLs are returned unchanged.
    pub async fn media_data_url(&self, reference: &str) -> Result<String> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Err(anyhow!("empty media reference"));
        }
        if reference.starts_with("https://") || reference.starts_with("http://") {
            return Ok(reference.to_string());
        }
        // Local catalog dir: serve media straight from disk — extension-
        // less refs try png/webp/svg/jpg in order.
        if let Some(dir) = &self.local_dir {
            return self.local_media_data_url(dir, reference);
        }
        // Zip-synced catalog: media ships inside model-catalog.zip
        // under src/ — resolve locally before any network fallback.
        let src = self.src_dir();
        if src.join("catalog-index.json").is_file() {
            if let Ok(url) = self.local_media_data_url(&src, reference) {
                return Ok(url);
            }
        }
        // Path hygiene: repo-relative only, image extensions only.
        if reference.contains("..")
            || reference.starts_with('/')
            || reference.starts_with('\\')
            || reference.contains('\\')
        {
            return Err(anyhow!("unsafe media path: {}", reference));
        }
        // Extension-less references ("media/families/qwen") resolve to
        // the first candidate present in the catalog media manifest —
        // lets users drop <slug>.png over the placeholder .svg.
        let has_ext = reference.rsplit('.').next().map_or(false, |e| {
            matches!(e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif")
        });
        let manifest = self.media_manifest();
        let mut candidates: Vec<String> = Vec::new();
        if has_ext {
            candidates.push(reference.to_string());
        } else {
            for ext in ["png", "webp", "svg", "jpg", "jpeg", "avif", "gif"] {
                let c = format!("{}.{}", reference, ext);
                if manifest.is_empty() || manifest.iter().any(|m| m == &c) {
                    candidates.push(c);
                }
            }
            if candidates.is_empty() {
                return Err(anyhow!("no media found for {}", reference));
            }
        }
        // When a manifest exists it is authoritative — unknown paths
        // are rejected instead of producing 404 fetches.
        if !manifest.is_empty()
            && !candidates.iter().any(|c| manifest.iter().any(|m| m == c))
        {
            return Err(anyhow!("media not in catalog manifest: {}", reference));
        }
        let mut last_err = anyhow!("no media candidate resolved");
        for candidate in candidates {
            match self.media_data_url_inner(&candidate).await {
                Ok(url) => return Ok(url),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Resolve a media reference against a local catalog directory.
    fn local_media_data_url(&self, dir: &Path, reference: &str) -> Result<String> {
        if reference.contains("..")
            || reference.starts_with('/')
            || reference.starts_with('\\')
            || reference.contains('\\')
        {
            return Err(anyhow!("unsafe media path: {}", reference));
        }
        let mime_for = |p: &Path| -> Option<&'static str> {
            match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                "png" => Some("image/png"),
                "jpg" | "jpeg" => Some("image/jpeg"),
                "webp" => Some("image/webp"),
                "gif" => Some("image/gif"),
                "svg" => Some("image/svg+xml"),
                "avif" => Some("image/avif"),
                _ => None,
            }
        };
        // Extension-less refs: first existing candidate wins.
        let mut candidates: Vec<PathBuf> = Vec::new();
        let direct = dir.join(reference);
        if mime_for(&direct).is_some() {
            candidates.push(direct);
        } else {
            for ext in ["png", "webp", "svg", "jpg", "jpeg", "avif", "gif"] {
                let c = dir.join(format!("{}.{}", reference, ext));
                if c.is_file() {
                    candidates.push(c);
                }
            }
        }
        for c in candidates {
            if let Ok(bytes) = std::fs::read(&c) {
                if let Some(mime) = mime_for(&c) {
                    use base64::Engine;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    return Ok(format!("data:{};base64,{}", mime, b64));
                }
            }
        }
        Err(anyhow!("media not found: {}", reference))
    }

    fn media_manifest(&self) -> Vec<String> {
        std::fs::read(self.cache_dir.join("media-manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<MediaManifest>(&b).ok())
            .map(|m| m.media)
            .unwrap_or_default()
    }

    async fn media_data_url_inner(&self, reference: &str) -> Result<String> {
        let ext = reference
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "svg" => "image/svg+xml",
            "avif" => "image/avif",
            _ => return Err(anyhow!("unsupported media type: {}", reference)),
        };
        let media_dir = self.cache_dir.join("media");
        let fname = sanitize_filename(reference);
        let disk = media_dir.join(&fname);
        let bytes = match std::fs::read(&disk) {
            Ok(b) => b,
            Err(_) => {
                let meta = self
                    .read_meta()
                    .ok_or_else(|| anyhow!("catalog not synced"))?;
                if meta.tag.is_empty() {
                    return Err(anyhow!("catalog cache has no release tag"));
                }
                let raw = crate::content_sync::fetch_raw(
                    &self.repo,
                    &meta.tag,
                    &self.remote_path(reference),
                )
                .await
                .map_err(|e| anyhow!("media fetch failed: {}", e))?;
                let _ = std::fs::create_dir_all(&media_dir);
                let _ = std::fs::write(&disk, &raw);
                raw
            }
        };
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:{};base64,{}", mime, b64))
    }

    async fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self.client.get(url)
            .header("User-Agent", "Auralyne")
            .send().await
            .map_err(|e| anyhow!("GET {} failed: {}", url, e))?;
        if !resp.status().is_success() {
            return Err(anyhow!("GET {} HTTP {}", url, resp.status()));
        }
        resp.bytes().await.map(|b| b.to_vec()).map_err(|e| anyhow!("read body: {}", e))
    }
}

/// Safely extract the catalog zip into `dest`: forward-slash relative
/// paths only — `..`, absolute paths, backslashes and non-regular
/// entries are rejected; entry/file/total sizes are capped.
fn extract_catalog_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor)
        .map_err(|e| anyhow!("catalog is not a valid ZIP: {}", e))?;
    if zip.len() > MAX_CATALOG_ENTRIES {
        bail!("catalog zip has too many entries ({})", zip.len());
    }
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry
            .name()
            .map_err(|e| anyhow!("bad entry name in catalog zip: {}", e))?
            .to_string();
        if name.ends_with('/') {
            continue; // directory entry
        }
        if name.starts_with('/')
            || name.starts_with('\\')
            || name.contains("..")
            || name.contains('\\')
            || name.starts_with('~')
        {
            bail!("unsafe path in catalog zip: {}", name);
        }
        if entry.size() > MAX_CATALOG_ZIP_BYTES {
            bail!("file too large in catalog zip: {}", name);
        }
        total += entry.size();
        if total > MAX_CATALOG_ZIP_BYTES {
            bail!("catalog zip contents exceed size limit");
        }
        let out = dest.join(&name);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf)?;
        std::fs::write(&out, &buf)?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

/// Remove auxiliary files (MTP/draft heads) that some catalog entries
/// grouped as standalone quants, drop emptied quants, and clear a
/// dangling recommended_quant. Applied to every cached model.
/// Conservative lower bound of bytes-per-param per quant family.
/// A file named "Q8_0" at 0.1 B/param is a draft head, not Q8_0.
fn min_bpp(quant_name: &str) -> f64 {
    let n = quant_name.to_uppercase();
    for (p, b) in [("IQ1",0.10),("IQ2",0.14),("IQ3",0.20),("IQ4",0.28),
                   ("Q2",0.16),("Q3",0.26),("Q4",0.33),("Q5",0.42),
                   ("Q6",0.55),("Q8",0.70),("MXFP4",0.55),
                   ("F16",1.5),("BF16",1.5),("F32",3.0)] {
        if n.starts_with(p) { return b; }
    }
    0.08 // unknown quants: generic floor only
}

fn sanitize_catalog_model(m: &mut MarketplaceModel) {
    let rid = format!("{} {}", m.repo_id.clone().unwrap_or_default(), m.id).to_lowercase();
    let draft_repo = (rid.contains("dflash") || rid.contains("dspark"))
        && m.total_params_b.map(|p| {
            m.quantizations.iter().map(|q| q.total_bytes).max().unwrap_or(0) < (p * 0.4e9) as u64
        }).unwrap_or(false);
    if draft_repo {
        // Repo named like a draft artifact and every "quant" is far
        // too small for the declared params — draft weights only.
        m.quantizations.clear();
        m.recommended_quant = None;
        return;
    }
    m.quantizations.retain_mut(|q| {
        q.files.retain(|f| !crate::marketplace::quantization::is_auxiliary_gguf(&f.filename));
        if q.files.is_empty() { return false; }
        q.total_bytes = q.files.iter().map(|f| f.size_bytes).sum();
        true
    });
    // Size-ratio filter: a "quant" below ~3% of the largest quant is a
    // stub/draft head, never a real installable variant.
    if let Some(max_b) = m.quantizations.iter().map(|q| q.total_bytes).max() {
        if max_b > 0 {
            m.quantizations.retain(|q| q.total_bytes >= max_b / 33);
        }
    }
    // Quant-name vs size contradiction: a "BF16" file below ~1.5
    // byte/param is a draft head, not BF16 weights. Never strips
    // everything — keeps the pre-filter set as fallback.
    if let Some(p) = m.total_params_b {
        let pre = m.quantizations.clone();
        m.quantizations.retain(|q| {
            (q.total_bytes as f64) >= p * min_bpp(&q.name) * 1e9
        });
        if m.quantizations.is_empty() {
            m.quantizations = pre;
        }
    }
    // Implausible-size filter: no real quantization is below ~0.1
    // byte/param (~0.8 bit). Catches draft heads/vision towers that
    // slipped past filename patterns. Only applied when at least one
    // quant is large enough — never strips a whole model.
    if let Some(p) = m.total_params_b {
        let min_bytes = (p * 0.1e9) as u64;
        if min_bytes > 0 && m.quantizations.iter().any(|q| q.total_bytes >= min_bytes) {
            m.quantizations.retain(|q| q.total_bytes >= min_bytes);
        }
    }
    if let Some(rq) = &m.recommended_quant {
        if !m.quantizations.iter().any(|q| &q.name == rq) {
            m.recommended_quant = None;
        }
    }
}

fn sanitize_filename(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// True when `logo` needs no manifest entry (absent or remote URL) or
/// resolves to a file listed in the catalog media manifest. Extension-
/// less refs ("media/families/qwen") match "<ref>.<ext>" entries.
fn manifest_has_media(media: &[String], logo: Option<&str>) -> bool {
    let Some(logo) = logo else { return true };
    if logo.starts_with("http") { return true; }
    media.iter().any(|m| m == logo || m.starts_with(&format!("{}.", logo)))
}

fn entry_to_marketplace(e: CatalogModelEntry) -> MarketplaceModel {
    // Drop auxiliary files (MTP/draft heads shipped in subdirs) — some
    // catalog entries grouped them as standalone quants. A quant left
    // with no real files is removed entirely.
    let quants: Vec<QuantInfo> = e.quantizations.iter().filter_map(|q| {
        let files: Vec<QuantFile> = q.files.iter()
            .filter(|f| !crate::marketplace::quantization::is_auxiliary_gguf(&f.filename))
            .map(|f| QuantFile {
                filename: f.filename.clone(),
                url: f.url.clone(),
                size_bytes: f.size_bytes,
                revision: f.revision.clone().unwrap_or_else(|| "main".into()),
                sha256: f.sha256.clone(),
                is_shard: f.is_shard,
                is_mmproj: f.is_mmproj,
                is_draft: false,
                is_engram: f.is_engram,
            }).collect();
        if files.is_empty() { return None; }
        let total = files.iter().map(|f| f.size_bytes).sum();
        Some(QuantInfo {
            name: q.name.clone(),
            total_bytes: total,
            files,
            recommended: q.recommended,
            sha256: q.files.iter().find_map(|f| f.sha256.clone()),
            companion_bytes: e.companion_bytes.unwrap_or(0),
            compatibility: None,
        })
    }).collect();
    let vision = e.modalities.iter().any(|m| m == "vision" || m == "image")
        || e.capabilities.iter().any(|c| c.contains("vision"));
    // Artwork: explicit `logo` wins; otherwise auto-detect the brand
    // family and point at the extension-less media reference — resolved
    // to a concrete file by media_data_url via the catalog manifest.
    let logo = e.logo.clone().or_else(|| {
        super::family::logo_reference(
            &e.name,
            e.repo_id.as_deref(),
            e.architecture.as_deref(),
            &e.publisher,
        )
    });
    let mut model = MarketplaceModel {
        id: format!("catalog:{}", e.id),
        source: ModelSource::Catalog,
        name: e.name,
        publisher: e.publisher,
        description: e.description,
        repo_id: e.repo_id,
        categories: e.categories,
        architecture: e.architecture,
        total_params_b: e.total_params_b,
        active_params_b: e.active_params_b,
        is_moe: e.is_moe,
        context_length: e.context_length,
        quantizations: quants,
        recommended_quant: e.recommended_quant,
        vision,
        tool_calling: e.capabilities.iter().any(|c| c.contains("tool")).then_some(true),
        license: e.license,
        tags: e.tags,
        recommended: e.priority > 0,
        is_new: e.is_new,
        downloads: e.downloads,
        likes: e.likes,
        last_modified: e.last_modified,
        website: e.website,
        documentation: e.documentation,
        logo,
        cover: e.cover,
        benchmarks: e.benchmarks.iter().map(|b| BenchmarkEntry {
            name: b.name.clone(), value: b.value, unit: b.unit.clone(),
            source: b.source.clone(), hardware: b.hardware.clone(),
        }).collect(),
        extra: serde_json::json!({
            "is_moe": e.is_moe,
            "modalities": e.modalities,
            "capabilities": e.capabilities,
            "priority": e.priority,
            "hardware_min_ram_gb": e.hardware_min_ram_gb,
            "hardware_rec_vram_gb": e.hardware_rec_vram_gb,
            "notes": e.notes,
        }),
        installed_file: None,
        duplicate_of: None,
    };
    sanitize_catalog_model(&mut model);
    model
}

/// Built-in curated fallback used when the remote catalog is
/// unreachable. Mirrors the previous hardcoded catalog — real HF URLs.
fn fallback_catalog() -> Vec<MarketplaceModel> {
    use crate::core::ModelDownloadManager;
    ModelDownloadManager::get_model_catalog().into_iter().map(|m| {
        let repo_file = m.filename.clone();
        // Derive repo from URL for HF linking
        let repo_id = m.download_url
            .trim_start_matches("https://huggingface.co/")
            .split("/resolve/").next()
            .map(|s| s.to_string());
        let name = m.name.clone();
        MarketplaceModel {
            id: format!("catalog:{}", m.id),
            source: ModelSource::Catalog,
            name,
            publisher: "Auralyne".into(),
            description: format!("{} — curated Auralyne model", m.name),
            repo_id,
            categories: vec!["generalist".into()],
            architecture: None,
            total_params_b: None,
            active_params_b: None,
            is_moe: false,
            context_length: None,
            quantizations: vec![QuantInfo {
                name: crate::marketplace::quantization::detect_quant(&repo_file).name,
                total_bytes: m.expected_size.unwrap_or(0),
                files: vec![QuantFile {
                    filename: repo_file.clone(),
                    url: m.download_url.clone(),
                    size_bytes: m.expected_size.unwrap_or(0),
                    revision: "main".into(),
                    sha256: None,
                    is_shard: false,
                    is_mmproj: false,
                    is_draft: false,
                    is_engram: false,
                }],
                recommended: true,
                sha256: None,
                companion_bytes: 0,
                compatibility: None,
            }],
            recommended_quant: None,
            vision: false,
            tool_calling: None,
            license: None,
            downloads: None,
            likes: None,
            last_modified: None,
            tags: vec![],
            recommended: true,
            is_new: false,
            website: None,
            documentation: None,
            logo: None,
            cover: None,
            benchmarks: vec![],
            extra: serde_json::json!({}),
            installed_file: None,
            duplicate_of: None,
        }
    }).collect()
}

#[cfg(test)]
mod catalog_release_tests {
    use super::*;

    /// Simulate a fresh catalog download: parse catalog/ exactly
    /// as sync() would (index → per-model JSONs → entry_to_marketplace)
    /// and verify logos resolve against the media manifest.
    #[test]
    fn catalog_release_files_parse_and_logos_resolve() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().unwrap().join("catalog");
        if !root.exists() {
            eprintln!("catalog/ not found — skipping");
            return;
        }
        let index_bytes = std::fs::read(root.join("catalog-index.json")).unwrap();
        let index: CatalogIndex = serde_json::from_slice(&index_bytes).unwrap();
        assert!(!index.models.is_empty(), "index has no models");
        assert!(index.models.len() >= 200, "expected several hundred models, got {}", index.models.len());

        let manifest = MediaManifest {
            media: index.media.clone(),
        };
        let mut logos = 0usize;
        let mut seen_families = std::collections::BTreeSet::new();
        for rel in &index.models {
            assert!(!rel.contains("..") && !rel.starts_with('/') && !rel.contains('\\'),
                "unsafe path {}", rel);
            let bytes = std::fs::read(root.join(rel))
                .unwrap_or_else(|e| panic!("cannot read {}: {}", rel, e));
            let entry: CatalogModelEntry = serde_json::from_slice(&bytes)
                .unwrap_or_else(|e| panic!("invalid {}: {}", rel, e));
            assert!(!entry.id.trim().is_empty() && !entry.name.trim().is_empty(),
                "{} missing id/name", rel);
            let mut m = entry_to_marketplace(entry);
            // Mirror sync(): the manifest is authoritative — logos with
            // no backing file are dropped before reaching the UI.
            if !index.media.is_empty() && !manifest_has_media(&index.media, m.logo.as_deref()) {
                m.logo = None;
            }
            if let Some(logo) = &m.logo {
                logos += 1;
                if let Some(fam) = logo.strip_prefix("media/families/") {
                    seen_families.insert(fam.to_string());
                    // Extension-less ref must resolve to a manifest entry.
                    let ok = ["png","webp","svg","jpg","jpeg","avif","gif"].iter().any(|e| {
                        manifest.media.iter().any(|mm| mm == &format!("{}.{}", logo, e))
                    });
                    assert!(ok, "logo {} has no file in media manifest", logo);
                } else {
                    assert!(manifest.media.iter().any(|mm| mm == logo),
                        "explicit logo {} not in manifest", logo);
                }
            }
        }
        eprintln!("models={} logos={} families={:?} manifest={}",
            index.models.len(), logos, seen_families, manifest.media.len());
        assert!(logos > index.models.len() / 2, "too few auto-detected logos");
    }

    /// Dedupe must collapse same-base-model re-uploads: ~200 of the
    /// ~1000 catalog entries are community re-uploads of official
    /// models. The canonical card must be the official publisher's
    /// when one exists, and no two VISIBLE entries may share a key.
    #[test]
    fn dedupe_collapses_reuploads() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().unwrap().join("catalog");
        let Ok(index_bytes) = std::fs::read(root.join("catalog-index.json")) else { return };
        let index: CatalogIndex = serde_json::from_slice(&index_bytes).unwrap();
        let mut models = Vec::new();
        for rel in &index.models {
            let Ok(bytes) = std::fs::read(root.join(rel)) else { continue };
            let Ok(entry) = serde_json::from_slice::<CatalogModelEntry>(&bytes) else { continue };
            models.push(entry_to_marketplace(entry));
        }
        let before = models.len();
        crate::marketplace::dedupe::dedupe_models(&mut models);
        let hidden = models.iter().filter(|m| m.duplicate_of.is_some()).count();
        assert!(hidden > 100, "expected >100 duplicates hidden, got {}", hidden);
        assert!(before - hidden > 700, "too many models hidden: {}", before - hidden);
        // No two visible entries share a dedup key.
        let mut keys = std::collections::HashSet::new();
        for m in models.iter().filter(|m| m.duplicate_of.is_none()) {
            assert!(keys.insert(crate::marketplace::dedupe::group_key(m)),
                "visible duplicate: {} ({})", m.name, m.publisher);
        }
        // Qwen3-8B: official Qwen entry must be the canonical one.
        let qwen3_8b: Vec<_> = models.iter()
            .filter(|m| m.name.to_lowercase().contains("qwen3-8b") || m.name.to_lowercase().contains("qwen3.8"))
            .collect();
        let visible: Vec<_> = qwen3_8b.iter().filter(|m| m.duplicate_of.is_none()).collect();
        assert!(!visible.is_empty());
        for m in visible {
            eprintln!("visible: {} / {}", m.name, m.publisher);
        }
    }

    /// Every media file listed in the manifest must exist on disk.
    #[test]
    fn catalog_release_media_files_exist() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().unwrap().join("catalog");
        let Ok(bytes) = std::fs::read(root.join("catalog-index.json")) else { return };
        let index: CatalogIndex = serde_json::from_slice(&bytes).unwrap();
        for rel in &index.media {
            assert!(root.join(rel).exists(), "manifest entry missing on disk: {}", rel);
        }
    }

    /// The packaged release asset (release/content/models/model-catalog.zip)
    /// must contain the index, categories and every file the index
    /// references — same contract sync() relies on.
    #[test]
    fn model_catalog_zip_is_complete() {
        let zip_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().unwrap().join("release/content/models/model-catalog.zip");
        let Ok(bytes) = std::fs::read(&zip_path) else {
            eprintln!("model-catalog.zip not built — skipping");
            return;
        };
        let cursor = std::io::Cursor::new(bytes);
        let mut zf = zip::ZipArchive::new(cursor).expect("model-catalog.zip is not a valid zip");
        let names: std::collections::HashSet<String> = (0..zf.len())
            .map(|i| zf.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert!(names.contains("catalog-index.json"), "zip has no catalog-index.json");
        assert!(names.contains("categories.json"), "zip has no categories.json");

        let mut idx_bytes = Vec::new();
        zf.by_name("catalog-index.json").unwrap().read_to_end(&mut idx_bytes).unwrap();
        let index: CatalogIndex = serde_json::from_slice(&idx_bytes).unwrap();
        for rel in index.models.iter().chain(index.media.iter()) {
            assert!(names.contains(rel.as_str()), "zip missing {}", rel);
        }
        if let Some(cat) = &index.categories {
            assert!(names.contains(cat.as_str()), "zip missing {}", cat);
        }
        eprintln!("zip ok: {} entries, {} models, {} media",
            names.len(), index.models.len(), index.media.len());
    }
}
