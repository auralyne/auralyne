// Minimal GitHub Releases client for ggml-org/llama.cpp.
// No hardcoded versions or URLs beyond the official API endpoints.
use serde::Deserialize;
use std::time::Duration;

/// llama.cpp marks every binary build (bXXXX) as prerelease, so
/// /releases/latest only returns marker releases (e.g. v1.1.1) with no
/// binaries. We scan the recent releases list and pick the newest non-draft
/// release that actually carries runtime assets.
pub const RELEASES_LIST_API: &str =
    "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=15";
pub const REPOSITORY: &str = "ggml-org/llama.cpp";

// GitHub API returns snake_case field names — no rename attribute.
#[derive(Clone, Debug, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub draft: bool,
    /// RFC3339 timestamp — the updater's last-resort freshness signal
    /// for evergreen releases that carry no semver anywhere.
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GithubAsset {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub size: u64,
    /// e.g. "sha256:..." when GitHub provides it.
    #[serde(default)]
    pub digest: Option<String>,
    pub browser_download_url: String,
}

pub enum FetchListOutcome {
    Fresh { releases: Vec<GithubRelease>, etag: Option<String> },
    /// 304 — release list unchanged since last check.
    NotModified { etag: Option<String> },
}

pub struct GithubClient {
    http: reqwest::Client,
}

impl GithubClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("Auralyne-RuntimeManager")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// GET /releases?per_page=15 — newest first. Sends If-None-Match when an
    /// ETag is known; a 304 means nothing changed since the last check.
    /// Returns Err on network failure or non-success status — callers map
    /// that to OFFLINE/ERROR without blocking startup.
    pub async fn fetch_recent(
        &self,
        etag: Option<&str>,
    ) -> Result<FetchListOutcome, String> {
        let mut req = self
            .http
            .get(RELEASES_LIST_API)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(e) = etag {
            req = req.header("If-None-Match", e);
        }
        let resp = req.send().await.map_err(|e| format!("github fetch: {}", e))?;
        let resp_etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchListOutcome::NotModified { etag: resp_etag });
        }
        if !resp.status().is_success() {
            return Err(format!("github api status {}", resp.status()));
        }
        let releases: Vec<GithubRelease> = resp
            .json()
            .await
            .map_err(|e| format!("github releases parse: {}", e))?;
        Ok(FetchListOutcome::Fresh {
            releases,
            etag: resp_etag,
        })
    }
}
