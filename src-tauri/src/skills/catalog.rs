//! Remote skills catalog — the skills counterpart of the model
//! marketplace catalog.
//!
//! Published on the main repo (`auralyne/auralyne`) as releases whose
//! tag starts with `skills` — either one evergreen `skills` release
//! (zip asset replaced on each update) or dated `skills-*` tags. The
//! whole catalog ships as ONE release asset:
//!
//!   Release asset `skills-catalog.zip`:
//!     index.json              → { version, skills: [...paths], media: [...] }
//!     skills/<id>.json        → descriptors (name, desc, version, logo, source)
//!     media/<id>.<ext>        → logos
//!     bundles/skills-<id>.zip → installable bundles (SKILL.md + sub-skills)
//!
//! The app downloads the zip once per catalog version, extracts it into
//! the cache, and installs each skill from its LOCAL bundle — no raw
//! repo reads, no per-skill release assets. Zip payloads go through the
//! same staging/validation path as manual imports.
//!
//! Descriptor (`skills/<id>.zip` contains SKILL.md + sub-skills +
//! resources and feeds straight into the existing import pipeline):
//!
//!   { "id", "name", "description", "version", "author", "category",
//!     "tags": [...], "logo": "media/<id>.png",
//!     "source": { "type": "archive", "asset": "skills-<id>.zip",
//!                 "sha256": "<hex>", "size_bytes": 123 } }
//!
//! Everything fetched is DATA ONLY — never executed code.

use super::SkillManager;
use crate::core::Database;
use anyhow::{anyhow, bail, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub const DEFAULT_REPO: &str = "auralyne/auralyne";
const INDEX_ASSET: &str = "skills-catalog.zip";
const TIMEOUT_SECS: u64 = 30;
const MAX_ITEMS: usize = 500;
const MAX_ZIP_BYTES: u64 = 256 * 1024 * 1024; // catalog zip ceiling
const MAX_BUNDLE_BYTES: u64 = 100 * 1024 * 1024; // per-skill bundle ceiling
const MAX_CATALOG_ENTRIES: usize = 2000;

fn is_retryable_io_error(err: &std::io::Error) -> bool {
    // Windows: access denied (5), sharing violation (32), lock violation (33).
    matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33))
}

fn is_retryable_catalog_error(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return is_retryable_io_error(io);
        }
        let msg = cause.to_string();
        msg.contains("os error 5") || msg.contains("os error 32") || msg.contains("os error 33")
    })
}

async fn remove_dir_all_retry(path: &Path) {
    for attempt in 0..4 {
        if !path.exists() {
            return;
        }
        match std::fs::remove_dir_all(path) {
            Ok(()) => return,
            Err(e) => {
                if attempt == 3 || !is_retryable_io_error(&e) {
                    crate::logging::log_error_backend(&format!(
                        "[SkillsCatalog] remove_dir_all {} failed: {}",
                        path.display(),
                        e
                    ));
                    return;
                }
                tokio::time::sleep(Duration::from_millis(120 * (attempt as u64 + 1))).await;
            }
        }
    }
}

async fn rename_retry(from: &Path, to: &Path) -> Result<()> {
    let mut last_err = None;
    for attempt in 0..4 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt == 3 || !is_retryable_io_error(last_err.as_ref().unwrap()) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(120 * (attempt as u64 + 1))).await;
            }
        }
    }
    Err(anyhow!(
        "rename {} -> {} failed: {}",
        from.display(),
        to.display(),
        last_err.map(|e| e.to_string()).unwrap_or_else(|| "unknown".into())
    ))
}

fn tag_prefix() -> String {
    // "skills" matches both the evergreen `skills` release and any
    // dated `skills-*` tag — whichever was published last wins.
    std::env::var("AURALYNE_SKILLS_TAG_PREFIX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "skills".to_string())
}

fn repo() -> String {
    std::env::var("AURALYNE_SKILLS_REPO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

// ---------- Wire schema ----------

#[derive(Debug, Deserialize)]
struct SkillsIndex {
    version: String,
    /// Repo-relative descriptor paths at the release tag.
    skills: Vec<String>,
    #[serde(default)]
    media: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSource {
    /// "archive" — a release-asset zip bundle.
    #[serde(rename = "type")]
    pub kind: String,
    /// Release asset name, e.g. "skills-web-design.zip".
    pub asset: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSkillEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Repo-relative media path or absolute https URL.
    #[serde(default)]
    pub logo: Option<String>,
    /// Informational: sub-skill ids shipped inside the bundle.
    #[serde(default)]
    pub subskills: Vec<String>,
    pub source: SkillSource,
}

/// List row sent to the UI: catalog entry + local install state.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogSkill {
    #[serde(flatten)]
    pub entry: CatalogSkillEntry,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub update_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogStatus {
    pub source: String, // "remote" | "cache" | "empty"
    pub version: Option<String>,
    pub last_sync: Option<String>,
    pub count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheMeta {
    version: String,
    synced_at: String,
    source: String,
    count: usize,
    tag: String,
    /// Signature of the catalog asset at sync time (`updated_at:size`).
    /// Lets an evergreen single-tag release be detected when its zip
    /// is replaced — the tag alone would never change.
    #[serde(default)]
    asset_sig: String,
}

// ---------- Manager ----------

pub struct SkillsCatalog {
    client: Client,
    cache_dir: PathBuf,
    mem: Arc<tokio::sync::RwLock<Option<(String, Vec<CatalogSkillEntry>, CatalogStatus)>>>,
}

static GLOBAL: OnceLock<SkillsCatalog> = OnceLock::new();

impl SkillsCatalog {
    pub fn new(cache_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(TIMEOUT_SECS))
            .user_agent("Auralyne/0.1 (skills catalog)")
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            cache_dir,
            mem: Arc::new(tokio::sync::RwLock::new(None)),
        }
    }

    /// `<cwd>/data/skills-catalog` — sibling of the skills root.
    pub fn global() -> &'static SkillsCatalog {
        GLOBAL.get_or_init(|| {
            let base = SkillManager::default_base();
            let cache = base
                .parent()
                .map(|p| p.join("skills-catalog"))
                .unwrap_or_else(|| base.join("..catalog"));
            SkillsCatalog::new(cache)
        })
    }

    fn meta_path(&self) -> PathBuf {
        self.cache_dir.join("meta.json")
    }
    /// Extracted descriptor dir inside the catalog zip ("skills/").
    fn entries_dir(&self) -> PathBuf {
        self.cache_dir.join("skills")
    }
    /// Extracted install bundles inside the catalog zip ("bundles/").
    fn bundles_dir(&self) -> PathBuf {
        self.cache_dir.join("bundles")
    }

    fn sanitize(s: &str) -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    fn fingerprint(&self) -> String {
        use std::hash::{Hash, Hasher};
        let meta = std::fs::read_to_string(self.meta_path()).unwrap_or_default();
        let count = std::fs::read_dir(self.entries_dir())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
                    .count()
            })
            .unwrap_or(0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        meta.hash(&mut h);
        count.hash(&mut h);
        format!("{:x}", h.finish())
    }

    /// Load catalog entries: memory cache → disk cache → empty.
    pub async fn load(&self) -> (Vec<CatalogSkillEntry>, CatalogStatus) {
        let fp = self.fingerprint();
        if let Some(mem) = self.mem.read().await.as_ref() {
            if mem.0 == fp {
                return (mem.1.clone(), mem.2.clone());
            }
        }
        let (entries, status) = self.load_uncached();
        *self.mem.write().await = Some((fp, entries.clone(), status.clone()));
        (entries, status)
    }

    fn load_uncached(&self) -> (Vec<CatalogSkillEntry>, CatalogStatus) {
        match self.load_cached() {
            Ok(entries) => {
                let count = entries.len();
                let meta = self.read_meta().unwrap_or(CacheMeta {
                    version: "unknown".into(),
                    synced_at: String::new(),
                    source: "cache".into(),
                    count,
                    tag: String::new(),
                    asset_sig: String::new(),
                });
                (
                    entries,
                    CatalogStatus {
                        source: "cache".into(),
                        version: Some(meta.version),
                        last_sync: Some(meta.synced_at),
                        count,
                        error: None,
                    },
                )
            }
            Err(e) => (
                Vec::new(),
                CatalogStatus {
                    source: "empty".into(),
                    version: None,
                    last_sync: None,
                    count: 0,
                    error: Some(format!("skills catalog not synced: {}", e)),
                },
            ),
        }
    }

    fn load_cached(&self) -> Result<Vec<CatalogSkillEntry>> {
        let meta = self.read_meta().ok_or_else(|| anyhow!("no meta"))?;
        if meta.source != "remote" {
            return Err(anyhow!("no remote cache"));
        }
        let mut out = Vec::new();
        for e in std::fs::read_dir(self.entries_dir())? {
            let e = e?;
            if e.path().extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let bytes = std::fs::read(e.path())?;
            let entry: CatalogSkillEntry = serde_json::from_slice(&bytes)
                .map_err(|err| anyhow!("corrupt catalog item {:?}: {}", e.path(), err))?;
            out.push(entry);
        }
        if out.is_empty() {
            return Err(anyhow!("empty cache"));
        }
        Ok(out)
    }

    fn read_meta(&self) -> Option<CacheMeta> {
        let bytes = std::fs::read(self.meta_path()).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// One descriptor by id (from the disk cache).
    pub fn entry(&self, id: &str) -> Result<CatalogSkillEntry> {
        let path = self.entries_dir().join(format!("{}.json", Self::sanitize(id)));
        let bytes = std::fs::read(&path)
            .map_err(|_| anyhow!("catalog entry not found: {}", id))?;
        serde_json::from_slice(&bytes).map_err(|e| anyhow!("corrupt entry {}: {}", id, e))
    }

    /// Release selection: newest `skills-*` release; `/releases/latest`
    /// fallback keeps dedicated catalog repos working.
    async fn fetch_release(&self) -> Result<crate::content_sync::ContentRelease> {
        if let Some(rel) =
            crate::content_sync::latest_with_prefix(&repo(), &tag_prefix()).await?
        {
            return Ok(rel);
        }
        let url = format!(
            "{}/repos/{}/releases/latest",
            crate::content_sync::GH_API,
            repo()
        );
        let resp = self
            .client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Auralyne")
            .send()
            .await
            .map_err(|e| anyhow!("GitHub API request failed: {}", e))?;
        if !resp.status().is_success() {
            return Err(anyhow!("GitHub API HTTP {}", resp.status()));
        }
        #[derive(Deserialize)]
        struct GhRelease {
            tag_name: String,
            #[serde(default)]
            assets: Vec<GhAsset>,
        }
        #[derive(Deserialize)]
        struct GhAsset {
            name: String,
            browser_download_url: String,
            #[serde(default)]
            updated_at: Option<String>,
            #[serde(default)]
            size: Option<u64>,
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

    /// Signature of the catalog zip asset (`updated_at:size`) — changes
    /// whenever the asset is replaced, even on an evergreen tag that
    /// never changes. Falls back to the tag when the API reports no
    /// asset metadata.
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

    /// Sync only when the latest skills release differs from the cache —
    /// by tag OR by catalog-asset signature (evergreen releases that get
    /// their zip replaced keep the same tag). Returns Ok(None) when
    /// already current, when no matching release exists, or when the
    /// release has no catalog asset yet.
    pub async fn sync_if_release_changed(&self) -> Result<Option<CatalogStatus>> {
        let Some(rel) =
            crate::content_sync::latest_with_prefix(&repo(), &tag_prefix()).await?
        else {
            return Ok(None);
        };
        if rel.asset_url(INDEX_ASSET).is_none() {
            return Ok(None); // release published without the catalog zip yet
        }
        let sig = Self::asset_sig(&rel);
        // Same tag AND same asset AND fresh layout → already current.
        // Same tag but stale layout (pre-zip catalog) → force resync.
        let layout_ok = self.entries_dir().is_dir() && self.bundles_dir().is_dir();
        let current = self
            .read_meta()
            .map(|m| (m.tag, m.asset_sig))
            .unwrap_or_default();
        if layout_ok && current == (rel.tag.clone(), sig) {
            return Ok(None);
        }
        match self.sync().await {
            Ok(status) => Ok(Some(status)),
            Err(e) if is_retryable_catalog_error(&e) => {
                crate::logging::log_error_backend(&format!(
                    "[SkillsCatalog] sync hit a transient filesystem error ({}); retrying once. cache={}",
                    e,
                    self.cache_dir.display()
                ));
                tokio::time::sleep(Duration::from_millis(400)).await;
                self.sync().await.map(Some)
            }
            Err(e) => Err(e),
        }
    }

    /// Fetch the latest catalog release, download the single
    /// `skills-catalog.zip` asset and rebuild the cache atomically.
    /// The zip layout IS the cache layout (skills/, media/, bundles/).
    pub async fn sync(&self) -> Result<CatalogStatus> {
        let release = self.fetch_release().await?;
        let tag = release.tag.clone();
        let zip_url = release
            .asset_url(INDEX_ASSET)
            .ok_or_else(|| anyhow!("Release {} has no {} asset", tag, INDEX_ASSET))?;

        let bytes = self.get_bytes(&zip_url).await?;
        if bytes.len() as u64 > MAX_ZIP_BYTES {
            bail!("catalog zip too large ({} bytes)", bytes.len());
        }

        // Extract into staging — validated before touching the live cache.
        let staging = self.cache_dir.join(".staging");
        remove_dir_all_retry(staging.as_path()).await;
        extract_catalog_zip(&bytes, &staging)?;

        let index_bytes = std::fs::read(staging.join("index.json"))
            .map_err(|_| anyhow!("catalog zip has no index.json"))?;
        let index: SkillsIndex = serde_json::from_slice(&index_bytes)
            .map_err(|e| anyhow!("Invalid skills index: {}", e))?;
        if index.version.trim().is_empty() || index.skills.is_empty() {
            return Err(anyhow!("Skills index empty or missing version"));
        }
        if index.skills.len() > MAX_ITEMS {
            return Err(anyhow!("Skills index suspiciously large"));
        }

        // Every descriptor must parse and point at a bundle shipped in
        // the same zip — nothing is fetched from anywhere else.
        let mut count = 0usize;
        for rel_path in &index.skills {
            if rel_path.contains("..")
                || rel_path.starts_with('/')
                || rel_path.contains('\\')
            {
                return Err(anyhow!("Unsafe catalog path: {}", rel_path));
            }
            let bytes = std::fs::read(staging.join(rel_path))
                .map_err(|_| anyhow!("catalog zip missing {}", rel_path))?;
            let entry: CatalogSkillEntry = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Invalid skills descriptor {}: {}", rel_path, e))?;
            if entry.id.trim().is_empty() || entry.name.trim().is_empty() {
                return Err(anyhow!("Descriptor missing id/name: {}", rel_path));
            }
            if entry.source.kind != "archive" || entry.source.asset.trim().is_empty() {
                return Err(anyhow!("Descriptor {} has no archive source", entry.id));
            }
            let asset = entry.source.asset.trim();
            if asset.contains('/') || asset.contains('\\') || asset.contains("..") {
                return Err(anyhow!("Unsafe bundle name in descriptor {}", entry.id));
            }
            if !staging.join("bundles").join(asset).is_file() {
                return Err(anyhow!(
                    "Descriptor {} references missing bundle {}",
                    entry.id, asset
                ));
            }
            count += 1;
        }
        // Media refs must resolve inside the extracted tree too.
        for m in &index.media {
            if m.contains("..") || m.starts_with('/') || m.contains('\\') {
                return Err(anyhow!("Unsafe media path: {}", m));
            }
            if !staging.join(m).is_file() {
                return Err(anyhow!("catalog zip missing media {}", m));
            }
        }

        let meta = CacheMeta {
            version: index.version.clone(),
            synced_at: chrono::Utc::now().to_rfc3339(),
            source: "remote".into(),
            count,
            tag,
            asset_sig: Self::asset_sig(&release),
        };
        std::fs::write(staging.join("meta.json"), serde_json::to_vec_pretty(&meta)?)?;

        // Atomic-ish swap via whole-directory renames. staging lives
        // inside cache_dir, so move it out to a sibling first — a dir can
        // never be renamed into itself (the old ".backup" child path
        // silently failed and left stale cache + orphaned staging).
        let parent = self
            .cache_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let staging_out = parent.join(".catalog-staging");
        let backup = parent.join(".catalog-backup");
        remove_dir_all_retry(staging_out.as_path()).await;
        remove_dir_all_retry(backup.as_path()).await;
        rename_retry(staging.as_path(), staging_out.as_path()).await?;

        let swapped: Result<()> = async {
            if self.cache_dir.exists() {
                rename_retry(self.cache_dir.as_path(), backup.as_path()).await?;
            }
            rename_retry(staging_out.as_path(), self.cache_dir.as_path()).await?;
            remove_dir_all_retry(backup.as_path()).await;
            Ok(())
        }
        .await;
        if let Err(e) = swapped {
            crate::logging::log_error_backend(&format!(
                "[SkillsCatalog] cache swap failed: {} (cache={}, staging={}, backup={})",
                e,
                self.cache_dir.display(),
                staging_out.display(),
                backup.display()
            ));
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
            count,
            error: None,
        })
    }

    /// Resolve a catalog media reference (descriptor `logo`) to a
    /// `data:` URL. Files ship inside the catalog zip under `media/` —
    /// served straight from the extracted cache; https URLs pass through.
    pub async fn media_data_url(&self, reference: &str) -> Result<String> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Err(anyhow!("empty media reference"));
        }
        if reference.starts_with("https://") || reference.starts_with("http://") {
            return Ok(reference.to_string());
        }
        if reference.contains("..")
            || reference.starts_with('/')
            || reference.starts_with('\\')
            || reference.contains('\\')
        {
            return Err(anyhow!("unsafe media path: {}", reference));
        }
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
        let disk = self.cache_dir.join(reference);
        let bytes = std::fs::read(&disk)
            .map_err(|_| anyhow!("media not in catalog cache: {}", reference))?;
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:{};base64,{}", mime, b64))
    }

    /// Install a catalog skill from its LOCAL bundle (extracted from
    /// `skills-catalog.zip` during sync) through the regular import
    /// pipeline (staging → validation → install).
    /// `overwrite` replaces an existing skill with the same id.
    pub async fn install(
        &self,
        mgr: &SkillManager,
        db: &Database,
        id: &str,
        overwrite: bool,
    ) -> Result<Vec<String>> {
        let entry = self.entry(id)?;
        let asset = entry.source.asset.trim();
        if asset.contains('/') || asset.contains('\\') || asset.contains("..") {
            bail!("unsafe bundle name in descriptor {}", entry.id);
        }
        let bundle_path = self.bundles_dir().join(asset);
        let bytes = std::fs::read(&bundle_path).map_err(|_| {
            anyhow!(
                "catalog bundle missing: {} — resync the skills catalog",
                asset
            )
        })?;
        if bytes.len() as u64 > MAX_BUNDLE_BYTES {
            bail!("skill bundle too large ({} bytes)", bytes.len());
        }
        if let Some(expected) = &entry.source.sha256 {
            let digest = hex_lower(&Sha256::digest(&bytes));
            if !digest.eq_ignore_ascii_case(expected.trim()) {
                bail!("SHA-256 mismatch for {} — install aborted", asset);
            }
        }

        // Stage the zip where preview_zip can read it.
        let dl_dir = self.cache_dir.join("downloads");
        std::fs::create_dir_all(&dl_dir)?;
        let zip_path = dl_dir.join(format!(
            "{}-{}.zip",
            Self::sanitize(&entry.id),
            chrono::Utc::now().format("%Y%m%d%H%M%S")
        ));
        std::fs::write(&zip_path, &bytes)?;

        let preview = match mgr.preview_zip(&zip_path.to_string_lossy()) {
            Ok(p) => p,
            Err(e) => {
                let _ = std::fs::remove_file(&zip_path);
                return Err(e);
            }
        };
        let token = preview.token.clone();
        match mgr.install_staged(db, &token, overwrite) {
            Ok(ids) => {
                let _ = std::fs::remove_file(&zip_path);
                Ok(ids)
            }
            Err(e) => {
                let _ = mgr.discard_staged(&token);
                let _ = std::fs::remove_file(&zip_path);
                Err(e)
            }
        }
    }

    /// Release tag the disk cache was synced from (for provenance).
    pub fn cache_tag(&self) -> Option<String> {
        self.read_meta().map(|m| m.tag).filter(|t| !t.is_empty())
    }

    async fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self
            .client
            .get(url)
            .header("User-Agent", "Auralyne")
            .send()
            .await
            .map_err(|e| anyhow!("GET {} failed: {}", url, e))?;
        if !resp.status().is_success() {
            return Err(anyhow!("GET {} HTTP {}", url, resp.status()));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| anyhow!("read body: {}", e))
    }
}

/// Safely extract the catalog zip into `dest`: forward-slash relative
/// paths only — `..`, absolute paths, backslashes and non-regular
/// entries are rejected; entry/file/total sizes are capped.
fn extract_catalog_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).map_err(|e| anyhow!("catalog is not a valid ZIP: {}", e))?;
    if zip.len() > MAX_CATALOG_ENTRIES {
        bail!("catalog zip has too many entries ({})", zip.len());
    }
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().map_err(|e| anyhow!("bad entry name in catalog zip: {}", e))?.to_string();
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
        if entry.size() > MAX_BUNDLE_BYTES {
            bail!("file too large in catalog zip: {}", name);
        }
        total += entry.size();
        if total > MAX_ZIP_BYTES {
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

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Dotted-numeric version compare: true when `remote` is newer than
/// `local`. Unparseable versions are never "newer" (avoids surprise
/// reinstalls of hand-edited skills).
pub fn version_newer(remote: &str, local: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        let nums: Vec<u64> = v
            .trim()
            .trim_start_matches('v')
            .split(|c: char| c == '.' || c == '-' || c == '+')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        if nums.is_empty() {
            return None;
        }
        Some(nums)
    }
    match (parts(remote), parts(local)) {
        (Some(r), Some(l)) => {
            for i in 0..r.len().max(l.len()) {
                let rv = r.get(i).copied().unwrap_or(0);
                let lv = l.get(i).copied().unwrap_or(0);
                if rv != lv {
                    return rv > lv;
                }
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_newer_dotted() {
        assert!(version_newer("1.2.0", "1.1.9"));
        assert!(version_newer("2.0", "1.9.9"));
        assert!(!version_newer("1.0.0", "1.0.0"));
        assert!(!version_newer("1.0.0", "1.0.1"));
        assert!(version_newer("v1.1", "1.0"));
        assert!(!version_newer("abc", "1.0"));
        assert!(!version_newer("1.0", "abc"));
        assert!(!version_newer("", ""));
    }

    #[test]
    fn sanitize_flattens_ids() {
        assert_eq!(SkillsCatalog::sanitize("web-design"), "web-design");
        assert_eq!(SkillsCatalog::sanitize("parent/sub"), "parent_sub");
        assert_eq!(SkillsCatalog::sanitize("a b:c"), "a_b_c");
    }
}
