// Hugging Face Hub provider.
//
// Uses the official Hub REST API:
//   GET /api/models?search=..&filter=..&sort=..&limit=..
//   GET /api/models/{repo}?blobs=true&full=true   (siblings with sizes)
//   GET /api/models/{repo}/tree/{rev}?recursive=true&expand=true  (fallback)
//
// Token support: when the user supplies an HF token it is sent as a
// Bearer header. The token is NEVER logged and lives only in the
// marketplace state file.

use crate::marketplace::quantization::{self, RawRepoFile};
use crate::marketplace::types::*;
use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const HF_BASE: &str = "https://huggingface.co";
const TIMEOUT_SECS: u64 = 30;

/// Effective Hugging Face endpoint. `AURALYNE_HF_ENDPOINT` overrides the
/// default (e.g. `https://hf-mirror.com`) for users whose route to HF is
/// slow — a common complaint from regions far from HF's CDN edges.
pub fn hf_endpoint() -> &'static str {
    static EP: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EP.get_or_init(|| {
        std::env::var("AURALYNE_HF_ENDPOINT")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| HF_BASE.to_string())
    })
}

/// Rewrite a `https://huggingface.co/...` URL onto the configured endpoint.
/// Non-HF URLs pass through unchanged.
pub fn resolve_hf_url(url: &str) -> String {
    let ep = hf_endpoint();
    if ep == HF_BASE {
        return url.to_string();
    }
    url.replacen(HF_BASE, ep, 1)
}

pub struct HuggingFaceProvider {
    client: Client,
}

impl HuggingFaceProvider {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(TIMEOUT_SECS))
            .user_agent("Auralyne/0.1 (local AI assistant)")
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { client }
    }

    fn get<'a>(&'a self, url: &str, token: Option<&'a str>) -> reqwest::RequestBuilder {
        let url = resolve_hf_url(url);
        let mut req = self.client.get(&url);
        if let Some(t) = token {
            req = req.header("Authorization", format!("Bearer {}", t.trim()));
        }
        req
    }

    /// Search HF models. `filters` are Hub filter names
    /// (e.g. "gguf", "text-generation", "vision").
    pub async fn search(
        &self,
        query: &str,
        filters: &[String],
        sort: &str,
        limit: u32,
        token: Option<&str>,
    ) -> Result<Vec<HfRepoSummary>> {
        let mut url = format!(
            "{}/api/models?search={}&limit={}&full=false&config=false",
            hf_endpoint(),
            urlencoding::encode(query),
            limit.clamp(1, 100)
        );
        for f in filters {
            url.push_str(&format!("&filter={}", urlencoding::encode(f)));
        }
        match sort {
            "likes" => url.push_str("&sort=likes&direction=-1"),
            "last_modified" => url.push_str("&sort=lastModified&direction=-1"),
            "trending" => url.push_str("&sort=trendingScore&direction=-1"),
            _ => url.push_str("&sort=downloads&direction=-1"),
        }

        let resp = self.get(&url, token)
            .header("Accept", "application/json")
            .send().await
            .map_err(|e| anyhow!("HF search request failed: {}", e))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED || resp.status() == reqwest::StatusCode::FORBIDDEN {
            return Err(anyhow!("HUGGINGFACE_AUTH_REQUIRED"));
        }
        if !resp.status().is_success() {
            return Err(anyhow!("HF search HTTP {}", resp.status()));
        }
        let raw: Vec<HfModelApiEntry> = resp.json().await
            .map_err(|e| anyhow!("HF search parse error: {}", e))?;

        Ok(raw.into_iter().map(|e| e.into_summary()).collect())
    }

    /// Probe a GGUF file's `general.architecture` via an HTTP Range
    /// request — only the first ~1 MB is fetched (metadata lives at the
    /// top of the file). Returns None on any failure; never fatal.
    pub async fn probe_architecture(&self, url: &str, token: Option<&str>) -> Option<String> {
        let resp = self.get(url, token)
            .header("Range", "bytes=0-1048575")
            .send().await.ok()?;
        if !resp.status().is_success() { return None; }
        let bytes = resp.bytes().await.ok()?;
        crate::models::gguf_meta::arch_from_bytes(&bytes)
    }

    /// Fetch full repo info: metadata + file list with sizes.
    /// Tries `?blobs=true` first (gives LFS sizes), falls back to the
    /// git tree API.
    pub async fn repo_detail(&self, repo_id: &str, token: Option<&str>) -> Result<HfRepoDetail> {
        let repo_id = validate_repo_id(repo_id)?;
        let url = format!("{}/api/models/{}?blobs=true&full=true", hf_endpoint(), repo_id);
        let resp = self.get(&url, token)
            .header("Accept", "application/json")
            .send().await
            .map_err(|e| anyhow!("HF repo request failed: {}", e))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED || resp.status() == reqwest::StatusCode::FORBIDDEN {
            return Err(anyhow!("HUGGINGFACE_AUTH_REQUIRED"));
        }
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(anyhow!("HUGGINGFACE_NOT_FOUND"));
        }
        if !resp.status().is_success() {
            return Err(anyhow!("HF repo HTTP {}", resp.status()));
        }

        let raw: HfModelApiFull = resp.json().await
            .map_err(|e| anyhow!("HF repo parse error: {}", e))?;

        let files = extract_files_with_sizes(&raw);
        let revision = raw.sha.clone().unwrap_or_else(|| "main".to_string());
        let (quants, mmproj, drafts, others) = quantization::group_gguf_files(&files, &repo_id, &revision);

        let mut warnings = Vec::new();
        if raw.gated != serde_json::Value::Null && raw.gated != serde_json::json!(false) {
            warnings.push("Repository gated — download may require accepting terms on HF.".to_string());
        }
        if quants.is_empty() {
            warnings.push("No GGUF files detected in this repository.".to_string());
        }

        // Probe `general.architecture` on the first file of the first
        // quant via HTTP Range — warns early when llama.cpp likely
        // cannot load this model (e.g. brand-new architectures).
        if let Some(f) = quants.iter().find(|q| !q.files.is_empty()).and_then(|q| q.files.first()) {
            if let Some(arch) = self.probe_architecture(&f.url, token).await {
                if !crate::models::gguf_meta::llama_cpp_supported(&arch) {
                    warnings.push(format!(
                        "GGUF architecture '{}' probably not supported by llama.cpp — the model may fail to load.",
                        arch
                    ));
                }
            }
        }

        let card = raw.card_data_camel.as_ref().or(raw.card_data.as_ref());
        let summary = HfRepoSummary {
            id: repo_id.clone(),
            author: repo_id.split('/').next().unwrap_or("").to_string(),
            name: repo_id.split('/').nth(1).unwrap_or("").to_string(),
            description: card
                .and_then(|c| c.get("description").or_else(|| c.get("summary")).or_else(|| c.get("model-card")).and_then(|v| v.as_str()))
                .map(|s| s.to_string())
                .unwrap_or_default(),
            downloads: raw.downloads.unwrap_or(0),
            likes: raw.likes.unwrap_or(0),
            last_modified: raw.last_modified.clone(),
            tags: raw.tags.clone().unwrap_or_default(),
            license: extract_license(&raw),
            pipeline_tag: raw.pipeline_tag.clone(),
        };

        let has_gguf = files.iter().any(|f| quantization::is_gguf(&f.filename));
        Ok(HfRepoDetail {
            summary,
            quantizations: quants,
            other_files: others.into_iter().map(|f| {
                let ft = file_type(&f.filename);
                RepoFile { filename: f.filename, size_bytes: f.size_bytes, file_type: ft }
            }).collect(),
            mmproj_files: mmproj,
            draft_files: drafts,
            revision,
            gated: raw.gated != serde_json::Value::Null && raw.gated != serde_json::json!(false),
            private: raw.private.unwrap_or(false),
            has_gguf,
            warnings,
        })
    }
}

/// Repo ids must be "owner/name" with safe characters only — prevents
/// path traversal / URL injection into the HF API path.
fn validate_repo_id(repo_id: &str) -> Result<String> {
    let parts: Vec<&str> = repo_id.split('/').collect();
    if parts.len() != 2 || parts.iter().any(|p| p.is_empty()) {
        return Err(anyhow!("Invalid repo id: expected owner/name"));
    }
    for p in parts {
        if p == "." || p == ".." || p.starts_with('.') {
            return Err(anyhow!("Invalid repo id segment"));
        }
        if !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') {
            return Err(anyhow!("Invalid repo id characters"));
        }
    }
    Ok(repo_id.to_string())
}

fn extract_license(raw: &HfModelApiFull) -> Option<String> {
    raw.tags.as_ref()?.iter()
        .find_map(|t| t.strip_prefix("license:").map(|s| s.to_string()))
        .or_else(|| raw.card_data_camel.as_ref().or(raw.card_data.as_ref())
            .and_then(|c| c.get("license").and_then(|v| v.as_str()).map(|s| s.to_string())))
}

fn file_type(filename: &str) -> String {
    let lower = filename.to_lowercase();
    if lower.ends_with(".gguf") { "gguf".into() }
    else if lower.ends_with(".safetensors") { "safetensors".into() }
    else if lower.ends_with(".json") { "json".into() }
    else if lower.ends_with(".md") || lower == "readme" { "docs".into() }
    else if lower.contains("tokenizer") { "tokenizer".into() }
    else { "other".into() }
}

/// Extract (filename, size) pairs. `blobs=true` gives `size` for LFS
/// files; small files report their real size too. When size is missing
/// we keep 0 and let HEAD requests fill it lazily.
fn extract_files_with_sizes(raw: &HfModelApiFull) -> Vec<RawRepoFile> {
    let mut out = Vec::new();
    if let Some(siblings) = &raw.siblings {
        for s in siblings {
            let fname = s.rfilename.clone().unwrap_or_default();
            if fname.is_empty() { continue; }
            out.push(RawRepoFile {
                filename: fname,
                size_bytes: s.size.unwrap_or(0),
            });
        }
    }
    out
}

// ---- Raw API shapes (only the fields we use; serde ignores the rest) ----

#[derive(Debug, Deserialize)]
struct HfModelApiEntry {
    id: String,
    #[serde(default)] author: Option<String>,
    #[serde(default)] downloads: Option<u64>,
    #[serde(default)] likes: Option<u64>,
    #[serde(default, rename = "lastModified")] last_modified: Option<String>,
    #[serde(default)] tags: Option<Vec<String>>,
    #[serde(default)] pipeline_tag: Option<String>,
    #[serde(default, rename = "cardData")] card_data: Option<serde_json::Value>,
}

impl HfModelApiEntry {
    fn into_summary(self) -> HfRepoSummary {
        let parts: Vec<&str> = self.id.splitn(2, '/').collect();
        HfRepoSummary {
            author: self.author.or_else(|| parts.first().map(|s| s.to_string())).unwrap_or_default(),
            name: parts.get(1).map(|s| s.to_string()).unwrap_or_default(),
            id: self.id.clone(),
            description: self.card_data.as_ref()
                .and_then(|c| c.get("description").or_else(|| c.get("summary")).and_then(|v| v.as_str()))
                .map(|s| s.to_string()).unwrap_or_default(),
            downloads: self.downloads.unwrap_or(0),
            likes: self.likes.unwrap_or(0),
            last_modified: self.last_modified,
            license: self.tags.as_ref().and_then(|t| t.iter()
                .find_map(|x| x.strip_prefix("license:").map(|s| s.to_string()))),
            tags: self.tags.unwrap_or_default(),
            pipeline_tag: self.pipeline_tag,
        }
    }
}

#[derive(Debug, Deserialize)]
struct HfModelApiFull {
    #[serde(default)] sha: Option<String>,
    #[serde(default)] downloads: Option<u64>,
    #[serde(default)] likes: Option<u64>,
    #[serde(default, rename = "lastModified")] last_modified: Option<String>,
    #[serde(default)] tags: Option<Vec<String>>,
    #[serde(default)] pipeline_tag: Option<String>,
    #[serde(default)] private: Option<bool>,
    #[serde(default)] gated: serde_json::Value,
    #[serde(default)] card_data: Option<serde_json::Value>,
    #[serde(default, rename = "cardData")] card_data_camel: Option<serde_json::Value>,
    #[serde(default)] siblings: Option<Vec<HfSibling>>,
}

#[derive(Debug, Deserialize)]
struct HfSibling {
    #[serde(default)] rfilename: Option<String>,
    #[serde(default)] size: Option<u64>,
}

impl Default for HuggingFaceProvider {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_id_validation() {
        assert!(validate_repo_id("owner/name").is_ok());
        assert!(validate_repo_id("owner/name/extra").is_err());
        assert!(validate_repo_id("../evil").is_err());
        assert!(validate_repo_id("owner/na me").is_err());
        assert!(validate_repo_id("a/b;c").is_err());
    }

    /// Live API smoke test — validates serde mapping against the real HF API.
    /// Run manually: cargo test marketplace_live -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_hf_api_smoke() {
        let client = HuggingFaceProvider::new();
        let results = client.search("qwen3 gguf", &["gguf".to_string()], "downloads", 5, None)
            .await.expect("HF search failed");
        assert!(!results.is_empty(), "search returned no results");
        println!("search[0]: {} downloads={} likes={}", results[0].id, results[0].downloads, results[0].likes);

        let detail = client.repo_detail("unsloth/Qwen3-0.6B-GGUF", None)
            .await.expect("HF repo detail failed");
        assert!(detail.has_gguf, "expected GGUF files in repo");
        assert!(!detail.quantizations.is_empty(), "no quantizations extracted");
        for q in &detail.quantizations {
            assert!(q.total_bytes > 0, "quant {} has no size", q.name);
        }
        println!("repo: {} quants={} files={}", detail.summary.id, detail.quantizations.len(), detail.other_files.len());
        for q in detail.quantizations.iter().take(4) {
            println!("  {} -> {} files, {} bytes", q.name, q.files.len(), q.total_bytes);
        }
    }
}
