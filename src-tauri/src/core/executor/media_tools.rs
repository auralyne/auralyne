//! Tool executors for media generation: `generate_image`,
//! `generate_video`, `media_status`.
//!
//! These block until the media job reaches a terminal state (install
//! approval included — the UI renders the proposal and the user decides
//! without the agent loop stalling the interface). Errors are returned
//! as the taxonomy's user-facing message, never raw backend traces.

use super::ToolExecutor;
use crate::media::intent::GenRequest;
use crate::media::types::MediaKind;
use anyhow::Result;

fn str_arg(args: &serde_json::Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn u32_arg(args: &serde_json::Value, key: &str) -> Option<u32> {
    args.get(key).and_then(|v| v.as_u64()).map(|v| v as u32)
}

fn i64_arg(args: &serde_json::Value, key: &str) -> Option<i64> {
    args.get(key).and_then(|v| v.as_i64())
}

fn f32_arg(args: &serde_json::Value, key: &str) -> Option<f32> {
    args.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

/// `reference_images` accepts an array of path strings (preferred) or a
/// single string. Non-string entries are ignored.
fn ref_images_arg(args: &serde_json::Value) -> Vec<String> {
    match args.get("reference_images") {
        Some(serde_json::Value::Array(list)) => list
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        Some(serde_json::Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn build_request(args: &serde_json::Value, kind: MediaKind) -> GenRequest {
    GenRequest {
        prompt: str_arg(args, "prompt").unwrap_or_default(),
        kind: Some(kind),
        reference_images: ref_images_arg(args),
        width: u32_arg(args, "width"),
        height: u32_arg(args, "height"),
        strength: f32_arg(args, "strength"),
        negative_prompt: str_arg(args, "negative_prompt"),
        seed: i64_arg(args, "seed"),
        steps: u32_arg(args, "steps"),
        cfg_scale: f32_arg(args, "cfg_scale"),
        sampler: str_arg(args, "sampler").or_else(|| str_arg(args, "sampling_method")),
        model_id: str_arg(args, "model"),
        duration_seconds: u32_arg(args, "duration_seconds"),
        provider: str_arg(args, "provider"),
        auto_refs: false,
    }
}

/// When the model forgot `reference_images` but the user attached image
/// files to this turn, attach them automatically: the SESSION CONTEXT
/// lists the paths, yet small models regularly drop the argument and
/// then hallucinate the subject ("a golden retriever" instead of *your*
/// photo). We only auto-attach images that still exist on disk, capped
/// at 4, and flag the request so the tool result says so honestly.
async fn apply_turn_image_fallback(
    session: &std::sync::Arc<tokio::sync::Mutex<crate::core::SessionContext>>,
    req: &mut GenRequest,
) {
    if !req.reference_images.is_empty() {
        return;
    }
    let paths = {
        let ctx = session.lock().await;
        ctx.turn_image_paths.clone()
    };
    if paths.is_empty() {
        return;
    }
    let mut picked: Vec<String> = Vec::new();
    // Video takes a single conditioning frame; images allow a few refs.
    let max_refs = if req.kind == Some(MediaKind::Video) { 1 } else { 4 };
    for p in paths {
        if picked.len() >= max_refs {
            break;
        }
        // Never hand the engine a path that no longer exists.
        if std::path::Path::new(&p).is_file() {
            picked.push(p);
        }
    }
    if !picked.is_empty() {
        req.reference_images = picked;
        req.auto_refs = true;
    }
}

/// Map a MediaError to the string the model sees: user message + the
/// stable code so the model can explain/retry sensibly.
fn media_err(e: crate::media::errors::MediaError) -> anyhow::Error {
    anyhow::anyhow!("[{}] {}", e.code_str, e.user_message)
}

impl ToolExecutor {
    pub(crate) async fn execute_generate_image(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let media = self
            .media()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("media subsystem unavailable"))?;
        let mut req = build_request(args, MediaKind::Image);
        if req.prompt.trim().is_empty() {
            return Err(anyhow::anyhow!("Missing required argument: prompt"));
        }
        apply_turn_image_fallback(&self.session, &mut req).await;
        let outcome = media
            .run(req, Some(conv_id))
            .await
            .map_err(media_err)?;
        Ok(outcome.tool_result)
    }

    pub(crate) async fn execute_generate_video(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let media = self
            .media()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("media subsystem unavailable"))?;
        let mut req = build_request(args, MediaKind::Video);
        if req.prompt.trim().is_empty() {
            return Err(anyhow::anyhow!("Missing required argument: prompt"));
        }
        apply_turn_image_fallback(&self.session, &mut req).await;
        let outcome = media
            .run(req, Some(conv_id))
            .await
            .map_err(media_err)?;
        Ok(outcome.tool_result)
    }

    /// Status probe: hardware class, installed engines/models, active
    /// jobs — enough for the model to answer "is media ready?" without
    /// inventing state.
    pub(crate) async fn execute_media_status(
        &self,
        _args: &serde_json::Value,
        _conv_id: i64,
    ) -> Result<String> {
        let media = self
            .media()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("media subsystem unavailable"))?;
        let status = media.status().await;
        // Compact projection — the full snapshot is large; the model only
        // needs install state + active jobs.
        let compact = serde_json::json!({
            "engine": status.get("engine"),
            "models": status
                .get("models")
                .and_then(|m| m.as_array())
                .map(|arr| arr
                    .iter()
                    .map(|m| serde_json::json!({
                        "id": m.get("id"),
                        "name": m.get("name"),
                        "kind": m.get("kind"),
                        "installed": m.get("installed"),
                    }))
                    .collect::<Vec<_>>()),
            "active_jobs": status.get("active_jobs"),
            "settings": status.get("settings"),
            "hardware": {
                "gpu": status.pointer("/hardware/gpu_name"),
                "vram_mb": status.pointer("/hardware/vram_total_mb"),
            },
        });
        Ok(compact.to_string())
    }
}
