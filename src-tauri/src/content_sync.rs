//! Shared GitHub-release content channels.
//!
//! Auralyne publishes non-app content (model catalog, MCP catalog) as
//! GitHub releases whose tags carry a channel prefix — `models-*` for
//! the marketplace catalog, `mcps-*` for the MCP connector catalog —
//! on the same repository as app releases (`v*` / `app-v*` tags).
//!
//! `latest_with_prefix` lists recent releases and returns the newest
//! one whose tag starts with the given prefix. Ordering follows GitHub's
//! `published_at` (the API already returns releases newest-first).
//!
//! Everything fetched through this module is DATA ONLY (JSON catalogs,
//! images) — never executable code.

use anyhow::{anyhow, Result};
use serde::Deserialize;
use std::time::Duration;

pub const GH_API: &str = "https://api.github.com";
const RELEASES_PAGE: u32 = 50;

#[derive(Debug, Clone)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    /// GitHub asset `updated_at` — changes when the asset is replaced,
    /// so evergreen single-tag releases are still detected as updates.
    pub updated_at: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ContentRelease {
    pub tag: String,
    pub assets: Vec<ReleaseAsset>,
}

impl ContentRelease {
    /// Download URL of a release asset by exact name.
    pub fn asset_url(&self, name: &str) -> Option<String> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
    }
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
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

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Auralyne/0.1 (content sync)")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Recent releases for `repo` ("owner/name"), newest first.
pub async fn list_releases(repo: &str) -> Result<Vec<ContentRelease>> {
    let url = format!(
        "{}/repos/{}/releases?per_page={}",
        GH_API, repo, RELEASES_PAGE
    );
    let resp = client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Auralyne")
        .send()
        .await
        .map_err(|e| anyhow!("GitHub API request failed: {}", e))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(anyhow!("Repository not found or no releases: {}", repo));
    }
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub API HTTP {}", resp.status()));
    }
    let raw: Vec<GhRelease> = resp
        .json()
        .await
        .map_err(|e| anyhow!("GitHub releases parse: {}", e))?;
    Ok(raw
        .into_iter()
        .map(|r| ContentRelease {
            tag: r.tag_name,
            assets: r
                .assets
                .into_iter()
                .map(|a| ReleaseAsset {
                    name: a.name,
                    browser_download_url: a.browser_download_url,
                    updated_at: a.updated_at,
                    size: a.size,
                })
                .collect(),
        })
        .collect())
}

/// Newest release whose tag starts with `prefix` (e.g. "models",
/// "mcp", "skills"). Matching is case-insensitive so `MCPs` and `mcps`
/// both work. Returns None when the repo has no matching release —
/// callers decide whether to fall back.
pub async fn latest_with_prefix(repo: &str, prefix: &str) -> Result<Option<ContentRelease>> {
    let releases = list_releases(repo).await?;
    let prefix = prefix.to_lowercase();
    Ok(releases
        .into_iter()
        .find(|r| r.tag.to_lowercase().starts_with(&prefix)))
}

/// Fetch a raw.githubusercontent.com file at a release tag.
pub async fn fetch_raw(repo: &str, tag: &str, path: &str) -> Result<Vec<u8>> {
    let url = format!("https://raw.githubusercontent.com/{}/{}/{}", repo, tag, path);
    let resp = client()
        .get(&url)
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

/// Download a release asset by name. Returns None when absent.
pub async fn fetch_asset(repo: &str, prefix: &str, asset: &str) -> Result<Option<Vec<u8>>> {
    let Some(release) = latest_with_prefix(repo, prefix).await? else {
        return Ok(None);
    };
    let Some(url) = release.asset_url(asset) else {
        return Ok(None);
    };
    let resp = client()
        .get(&url)
        .header("User-Agent", "Auralyne")
        .send()
        .await
        .map_err(|e| anyhow!("asset download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(anyhow!("asset download HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| anyhow!("asset read: {}", e))?;
    Ok(Some(bytes.to_vec()))
}
