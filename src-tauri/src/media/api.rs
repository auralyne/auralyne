//! External generation providers (Phase 9).
//!
//! Providers are user-configured, stored in `<media_dir>/providers.json`,
//! API keys sealed at rest via `crate::secrets`. Two wire protocols are
//! implemented:
//!
//!   - `openai_images` — POST {base}/images/generations (OpenAI shape;
//!     works with OpenAI, Together, Nebius, Fireworks-compatible endpoints)
//!     and POST {base}/images/edits (multipart) for image-to-image.
//!   - `openai_video`  — POST {base}/videos + GET {base}/videos/{id}
//!     (Sora-style async jobs).
//!
//! Reference images are NEVER sent to a remote provider unless the user
//! explicitly selected that provider for the request (or set
//! `send_references_to_api` in provider settings).

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use super::intent::GenRequest;
use super::types::MediaKind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiProviderConfig {
    pub id: String,
    pub name: String,
    /// "openai_images" | "openai_video" | "openai_both"
    pub protocol: String,
    pub base_url: String,
    /// Model id sent to the provider (e.g. "gpt-image-1", "sora-2").
    pub model: String,
    pub enabled: bool,
    /// Sealed API key (`enc:v1:` envelope) — never leaves this file raw.
    #[serde(default)]
    pub api_key_sealed: String,
    /// User opted in to sending reference images to THIS provider.
    #[serde(default)]
    pub allow_reference_images: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderPublic {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub base_url: String,
    pub model: String,
    pub enabled: bool,
    pub has_key: bool,
    pub allow_reference_images: bool,
}

pub struct ProviderStore {
    path: PathBuf,
}

impl ProviderStore {
    pub fn new(media_dir: &Path) -> Self {
        Self {
            path: media_dir.join("providers.json"),
        }
    }

    pub fn load(&self) -> Vec<ApiProviderConfig> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, providers: &[ApiProviderConfig]) -> MediaResult<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let json = serde_json::to_string_pretty(providers)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        std::fs::write(&self.path, json)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))
    }

    pub fn public_list(&self) -> Vec<ProviderPublic> {
        self.load()
            .into_iter()
            .map(|p| ProviderPublic {
                id: p.id.clone(),
                name: p.name.clone(),
                protocol: p.protocol.clone(),
                base_url: p.base_url.clone(),
                model: p.model.clone(),
                enabled: p.enabled,
                has_key: !p.api_key_sealed.is_empty(),
                allow_reference_images: p.allow_reference_images,
            })
            .collect()
    }

    /// Find an enabled provider able to serve `kind`.
    /// `provider_id` = explicit pick; None = first enabled match.
    pub fn pick(&self, kind: MediaKind, provider_id: Option<&str>) -> Option<ApiProviderConfig> {
        let all = self.load();
        let capable = |p: &ApiProviderConfig| {
            p.enabled
                && match (kind, p.protocol.as_str()) {
                    (MediaKind::Image, "openai_images") | (MediaKind::Image, "openai_both") => true,
                    (MediaKind::Video, "openai_video") | (MediaKind::Video, "openai_both") => true,
                    _ => false,
                }
        };
        if let Some(id) = provider_id {
            return all.into_iter().find(|p| p.id == id && capable(p));
        }
        all.into_iter().find(capable)
    }

    /// Unseal a provider's API key.
    pub fn api_key(p: &ApiProviderConfig) -> MediaResult<String> {
        if p.api_key_sealed.is_empty() {
            return Err(MediaError::new(
                MediaErrorCode::ApiKeyMissing,
                format!("provider {} has no key", p.id),
            ));
        }
        crate::secrets::open(&p.api_key_sealed)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| {
                MediaError::new(MediaErrorCode::ApiKeyMissing, "key decrypt failed")
            })
    }

    /// Seal + store a key for `provider_id`.
    pub fn set_api_key(&self, provider_id: &str, key: &str) -> MediaResult<()> {
        let mut all = self.load();
        let p = all
            .iter_mut()
            .find(|p| p.id == provider_id)
            .ok_or_else(|| MediaError::new(MediaErrorCode::NoProvider, "unknown provider"))?;
        p.api_key_sealed = crate::secrets::seal(key.as_bytes()).map_err(|e| {
            MediaError::new(MediaErrorCode::Internal, e.to_string())
        })?;
        self.save(&all)
    }
}

/// Run an image generation against an OpenAI-compatible provider.
/// Returns raw image bytes + mime type.
pub async fn generate_image_api(
    provider: &ApiProviderConfig,
    req: &GenRequest,
    width: u32,
    height: u32,
    out_dir: &Path,
) -> MediaResult<(PathBuf, String)> {
    let key = ProviderStore::api_key(provider)?;
    let base = provider.base_url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;

    // Reference images → edits endpoint (multipart) when allowed+presents.
    let has_refs = !req.reference_images.is_empty();
    if has_refs {
        if !provider.allow_reference_images {
            return Err(MediaError::new(
                MediaErrorCode::UnsupportedCapability,
                "provider does not allow sending reference images (enable in provider settings)",
            ));
        }
        return generate_image_edit_api(&client, base, &key, provider, req, out_dir).await;
    }

    let size = format!("{}x{}", width, height);
    let body = serde_json::json!({
        "model": provider.model,
        "prompt": req.prompt,
        "size": size,
        "n": 1,
        "response_format": "b64_json",
    });
    let resp = client
        .post(format!("{}/images/generations", base))
        .bearer_auth(&key)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            MediaError::new(MediaErrorCode::NetworkError, e.to_string())
        })?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.map_err(|e| {
        MediaError::new(MediaErrorCode::ApiError, format!("bad json: {}", e))
    })?;
    if !status.is_success() {
        return Err(api_error(status, &v));
    }
    let b64 = v
        .pointer("/data/0/b64_json")
        .and_then(|b| b.as_str())
        .ok_or_else(|| {
            MediaError::new(MediaErrorCode::ApiError, "no image in response")
        })?;
    save_b64_image(out_dir, b64, "png")
}

async fn generate_image_edit_api(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    provider: &ApiProviderConfig,
    req: &GenRequest,
    out_dir: &Path,
) -> MediaResult<(PathBuf, String)> {
    // OpenAI images/edits: multipart with `image[]` files + prompt.
    let mut form = reqwest::multipart::Form::new()
        .text("model", provider.model.clone())
        .text("prompt", req.prompt.clone())
        .text("n", "1".to_string())
        .text("response_format", "b64_json".to_string());
    for p in req.reference_images.iter().take(4) {
        let bytes = std::fs::read(p).map_err(|e| {
            MediaError::new(
                MediaErrorCode::InvalidReferenceImage,
                format!("{}: {}", p, e),
            )
        })?;
        let fname = Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "image.png".into());
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(fname)
            .mime_str("image/png")
            .unwrap_or_else(|_| reqwest::multipart::Part::bytes(Vec::new()));
        form = form.part("image[]", part);
    }
    let resp = client
        .post(format!("{}/images/edits", base))
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.map_err(|e| {
        MediaError::new(MediaErrorCode::ApiError, format!("bad json: {}", e))
    })?;
    if !status.is_success() {
        return Err(api_error(status, &v));
    }
    let b64 = v
        .pointer("/data/0/b64_json")
        .and_then(|b| b.as_str())
        .ok_or_else(|| {
            MediaError::new(MediaErrorCode::ApiError, "no image in response")
        })?;
    save_b64_image(out_dir, b64, "png")
}

/// Sora-style video: POST /videos → poll GET /videos/{id} → GET content.
pub async fn generate_video_api(
    provider: &ApiProviderConfig,
    req: &GenRequest,
    width: u32,
    height: u32,
    seconds: u32,
    out_dir: &Path,
) -> MediaResult<(PathBuf, String)> {
    let key = ProviderStore::api_key(provider)?;
    let base = provider.base_url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;

    let size = format!("{}x{}", width, height);
    let body = serde_json::json!({
        "model": provider.model,
        "prompt": req.prompt,
        "size": size,
        "seconds": seconds.to_string(),
    });
    let resp = client
        .post(format!("{}/videos", base))
        .bearer_auth(&key)
        .json(&body)
        .send()
        .await
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.map_err(|e| {
        MediaError::new(MediaErrorCode::ApiError, format!("bad json: {}", e))
    })?;
    if !status.is_success() {
        return Err(api_error(status, &v));
    }
    let video_id = v
        .get("id")
        .and_then(|i| i.as_str())
        .ok_or_else(|| MediaError::new(MediaErrorCode::ApiError, "no video id"))?
        .to_string();

    // Poll until completed/failed (max ~30 min).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1800);
    loop {
        if std::time::Instant::now() > deadline {
            return Err(MediaError::new(
                MediaErrorCode::BackendTimeout,
                "video job timed out".to_string(),
            ));
        }
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        let st = client
            .get(format!("{}/videos/{}", base, video_id))
            .bearer_auth(&key)
            .send()
            .await
            .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;
        let v: serde_json::Value = st.json().await.map_err(|e| {
            MediaError::new(MediaErrorCode::ApiError, format!("bad json: {}", e))
        })?;
        match v.get("status").and_then(|s| s.as_str()).unwrap_or("") {
            "completed" | "succeeded" | "done" => break,
            "failed" | "error" => {
                return Err(MediaError::new(
                    MediaErrorCode::ApiError,
                    format!(
                        "video failed: {}",
                        v.get("error").and_then(|e| e.as_str()).unwrap_or("unknown")
                    ),
                ))
            }
            _ => continue,
        }
    }

    // Download content: /videos/{id}/content
    let resp = client
        .get(format!("{}/videos/{}/content", base, video_id))
        .bearer_auth(&key)
        .send()
        .await
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;
    if !resp.status().is_success() {
        return Err(MediaError::new(
            MediaErrorCode::ApiError,
            format!("video content HTTP {}", resp.status()),
        ));
    }
    let bytes = resp.bytes().await.map_err(|e| {
        MediaError::new(MediaErrorCode::NetworkError, e.to_string())
    })?;
    std::fs::create_dir_all(out_dir).ok();
    let path = out_dir.join(format!("video-{}.mp4", chrono::Utc::now().timestamp()));
    std::fs::write(&path, &bytes)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    Ok((path, "video/mp4".into()))
}

fn api_error(status: reqwest::StatusCode, v: &serde_json::Value) -> MediaError {
    let msg = v
        .pointer("/error/message")
        .and_then(|m| m.as_str())
        .unwrap_or("provider error");
    let code = if status.as_u16() == 401 || status.as_u16() == 403 {
        MediaErrorCode::ApiKeyMissing
    } else if status.as_u16() == 429 {
        MediaErrorCode::ApiError // rate limit — surfaced with detail
    } else {
        MediaErrorCode::ApiError
    };
    MediaError::new(code, format!("HTTP {}: {}", status, msg))
}

fn save_b64_image(out_dir: &Path, b64: &str, ext: &str) -> MediaResult<(PathBuf, String)> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| MediaError::new(MediaErrorCode::ApiError, format!("b64: {}", e)))?;
    std::fs::create_dir_all(out_dir).ok();
    let path = out_dir.join(format!("image-{}.{}", chrono::Utc::now().timestamp(), ext));
    std::fs::write(&path, &bytes)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    let mime = match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };
    Ok((path, mime.into()))
}

/// Test connectivity + auth for a provider config (Settings "Test" button).
pub async fn test_provider(p: &ApiProviderConfig) -> MediaResult<String> {
    let key = ProviderStore::api_key(p)?;
    let base = p.base_url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    // Cheapest call: OpenAI images providers expose GET /models.
    let resp = client
        .get(format!("{}/models", base))
        .bearer_auth(&key)
        .send()
        .await
        .map_err(|e| MediaError::new(MediaErrorCode::NetworkError, e.to_string()))?;
    if resp.status().is_success() {
        Ok("ok".into())
    } else {
        Err(api_error(resp.status(), &serde_json::json!({})))
    }
}
