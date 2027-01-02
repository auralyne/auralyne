//! sd.cpp `sd-server` lifecycle + native job API client.
//!
//! One server instance serves all models: it is spawned with only
//! `--model-dir` (no startup model) and every generation request carries
//! an explicit `model` selection (recipe + component file ids resolved
//! through `/sdcpp/v1/model-files`). The process is killed when VRAM is
//! needed elsewhere (chat model spawn) or after an idle timeout — there
//! is no unload endpoint, so process lifetime IS the memory lifetime.

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FIRST_PORT: u16 = 18368;
const PORT_TRIES: u16 = 8;
const READY_TIMEOUT: Duration = Duration::from_secs(90);
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

pub struct SdServer {
    child: tokio::process::Child,
    pub port: u16,
    pub base: String,
    log_path: PathBuf,
}

impl SdServer {
    pub fn base_url(&self) -> &str {
        &self.base
    }

    /// True while the child process is alive.
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Terminate the server (async kill; child is kill_on_drop too).
    pub async fn shutdown(&mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

/// Directories that may carry the AMD HIP runtime needed by the ROCm
/// sd.cpp build — its release zip ships no hipblas/rocblas libraries and
/// expects a host ROCm install. We borrow the HIP runtime that llama.cpp
/// ROCm builds already bundle, the managed runtime dir, and the HIP SDK.
pub fn hip_runtime_dirs(llama_path: Option<&Path>, app_data_dir: &Path) -> Vec<PathBuf> {
    let hip_lib = if cfg!(windows) {
        "hipblas.dll"
    } else {
        "libhipblas.so"
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    let push_if = |d: PathBuf, dirs: &mut Vec<PathBuf>| {
        if d.join(hip_lib).is_file() && !dirs.contains(&d) {
            dirs.push(d);
        }
    };
    if let Some(p) = llama_path {
        push_if(p.to_path_buf(), &mut dirs);
    }
    for d in crate::runtime::unsloth::rocm_dirs() {
        push_if(d.clone(), &mut dirs);
    }
    // Managed runtimes: <data>/runtime/<name>/ — flat extracts or
    // bin/(Release)/ layouts.
    if let Ok(rd) = std::fs::read_dir(app_data_dir.join("runtime")) {
        for e in rd.flatten() {
            let base = e.path();
            for cand in [
                base.clone(),
                base.join("bin"),
                base.join("bin").join("Release"),
                base.join("Release"),
            ] {
                push_if(cand, &mut dirs);
            }
        }
    }
    #[cfg(windows)]
    {
        // AMD HIP SDK installs under C:\Program Files\AMD\ROCm\<ver>\bin.
        if let Ok(rd) = std::fs::read_dir(r"C:\Program Files\AMD\ROCm") {
            for e in rd.flatten() {
                push_if(e.path().join("bin"), &mut dirs);
            }
        }
    }
    dirs
}

/// PATH value with `dirs` prepended, or None when there is nothing to add.
fn path_env_with(dirs: &[PathBuf]) -> Option<std::ffi::OsString> {
    if dirs.is_empty() {
        return None;
    }
    let mut path = std::ffi::OsString::new();
    for d in dirs {
        path.push(d);
        path.push(";");
    }
    if let Some(existing) = std::env::var_os("PATH") {
        path.push(existing);
    }
    Some(path)
}

/// Spawn `sd-server --model-dir <dir>` on the first free port in
/// [FIRST_PORT, FIRST_PORT+PORT_TRIES) and wait for the capabilities
/// endpoint. `log_path` receives stdout+stderr (mirrors llama-server.log).
/// `extra_path_dirs` are prepended to the child's PATH — used to expose
/// HIP runtime DLLs to the ROCm engine build.
pub async fn spawn(
    binary: &Path,
    model_dir: &Path,
    log_dir: &Path,
    extra_path_dirs: &[PathBuf],
) -> MediaResult<SdServer> {
    std::fs::create_dir_all(log_dir)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    let log_path = log_dir.join("sd-server.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
    let mut last_err: Option<MediaError> = None;
    for i in 0..PORT_TRIES {
        // Fresh pipe handles per attempt — Stdio::from consumes the File.
        let log_out = log.try_clone().ok();
        let log_err = log.try_clone().ok();
        let port = FIRST_PORT + i;
        let mut cmd = tokio::process::Command::new(binary);
        cmd.arg("--model-dir")
            .arg(model_dir)
            .arg("--listen-ip")
            .arg("127.0.0.1")
            .arg("--listen-port")
            .arg(port.to_string())
            .stdin(Stdio::null())
            .stdout(match log_out {
                Some(f) => Stdio::from(f),
                None => Stdio::null(),
            })
            .stderr(match log_err {
                Some(f) => Stdio::from(f),
                None => Stdio::null(),
            });
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        cmd.kill_on_drop(true);
        if let Some(path) = path_env_with(extra_path_dirs) {
            cmd.env("PATH", path);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                last_err = Some(MediaError::new(
                    MediaErrorCode::RuntimeUnavailable,
                    format!("spawn sd-server: {}", e),
                ));
                continue;
            }
        };

        let base = format!("http://127.0.0.1:{}", port);
        let client = http_client()?;
        let deadline = Instant::now() + READY_TIMEOUT;
        let mut ready = false;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = child.try_wait() {
                last_err = Some(MediaError::new(
                    MediaErrorCode::BackendCrashed,
                    format!("sd-server exited during startup (code {:?})", status.code()),
                ));
                ready = false;
                break;
            }
            match client
                .get(format!("{}/sdcpp/v1/capabilities", base))
                .timeout(Duration::from_secs(3))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    ready = true;
                    break;
                }
                _ => tokio::time::sleep(Duration::from_millis(400)).await,
            }
        }
        if ready {
            crate::logging::log_info_backend(&format!(
                "[Media] sd-server ready on {} (log {})",
                base,
                log_path.display()
            ));
            return Ok(SdServer {
                child,
                port,
                base,
                log_path,
            });
        }
        let _ = child.start_kill();
        let _ = child.wait().await;
        if last_err.is_none() {
            last_err = Some(MediaError::new(
                MediaErrorCode::BackendTimeout,
                "sd-server did not become ready".to_string(),
            ));
        }
    }
    Err(last_err.unwrap_or_else(|| {
        MediaError::new(MediaErrorCode::RuntimeUnavailable, "no free port for sd-server")
    }))
}

fn http_client() -> MediaResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))
}

async fn get_json(base: &str, path: &str) -> MediaResult<Value> {
    let client = http_client()?;
    let resp = client
        .get(format!("{}{}", base, path))
        .send()
        .await
        .map_err(|e| {
            MediaError::new(
                MediaErrorCode::BackendCrashed,
                format!("GET {}: {}", path, e),
            )
        })?;
    if !resp.status().is_success() {
        return Err(MediaError::new(
            MediaErrorCode::GenerationFailed,
            format!("GET {} -> HTTP {}", path, resp.status()),
        ));
    }
    resp.json::<Value>().await.map_err(|e| {
        MediaError::new(MediaErrorCode::Internal, format!("json: {}", e))
    })
}

async fn post_json(base: &str, path: &str, body: &Value) -> MediaResult<Value> {
    let client = http_client()?;
    let resp = client
        .post(format!("{}{}", base, path))
        .json(body)
        .send()
        .await
        .map_err(|e| {
            MediaError::new(
                MediaErrorCode::BackendCrashed,
                format!("POST {}: {}", path, e),
            )
        })?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let code = if status.as_u16() == 503 {
            MediaErrorCode::ModelNotFound
        } else {
            MediaErrorCode::GenerationFailed
        };
        return Err(MediaError::new(
            code,
            format!("POST {} -> HTTP {}: {}", path, status, truncate(&text, 400)),
        ));
    }
    serde_json::from_str(&text).map_err(|e| {
        MediaError::new(
            MediaErrorCode::Internal,
            format!("POST {} bad json: {}", path, e),
        )
    })
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        format!("{}…", &s[..n])
    }
}

/// Capabilities snapshot (supported modes, features, limits).
pub async fn capabilities(base: &str) -> MediaResult<Value> {
    get_json(base, "/sdcpp/v1/capabilities").await
}

/// Model file catalog: entries carry an `id` usable in `model.models`.
pub async fn model_files(base: &str) -> MediaResult<Vec<Value>> {
    let v = get_json(base, "/sdcpp/v1/model-files").await?;
    Ok(v.get("files")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default())
}

/// Resolve our catalog `rel_path` (e.g. "checkpoints/x.safetensors") to
/// the server's file id by suffix match on the model-files catalog.
pub async fn resolve_file_id(base: &str, rel_path: &str) -> MediaResult<String> {
    let files = model_files(base).await?;
    let want = rel_path.replace('\\', "/");
    let want_name = want.rsplit('/').next().unwrap_or(&want);
    for f in &files {
        let id = f.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let path = f
            .get("path")
            .or_else(|| f.get("relative_path"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if id == want
            || path == want
            || id.ends_with(want_name)
            || path.ends_with(want_name)
        {
            return Ok(id.to_string());
        }
    }
    Err(MediaError::new(
        MediaErrorCode::ModelNotFound,
        format!("model file not in server catalog: {}", rel_path),
    ))
}

/// Submit an image generation job. `model_sel` = {"recipe":…,"models":{slot:id}}.
pub async fn submit_img_gen(base: &str, body: Value) -> MediaResult<String> {
    let v = post_json(base, "/sdcpp/v1/img_gen", &body).await?;
    v.get("id")
        .and_then(|i| i.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| MediaError::new(MediaErrorCode::Internal, "img_gen: no job id"))
}

/// Submit a video generation job.
pub async fn submit_vid_gen(base: &str, body: Value) -> MediaResult<String> {
    let v = post_json(base, "/sdcpp/v1/vid_gen", &body).await?;
    v.get("id")
        .and_then(|i| i.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| MediaError::new(MediaErrorCode::Internal, "vid_gen: no job id"))
}

/// One poll of a job. Returns the raw job object.
pub async fn job_status(base: &str, job_id: &str) -> MediaResult<Value> {
    get_json(base, &format!("/sdcpp/v1/jobs/{}", job_id)).await
}

/// Ask the engine to cancel a queued/running job.
pub async fn cancel_job(base: &str, job_id: &str) -> MediaResult<()> {
    let client = http_client()?;
    let _ = client
        .post(format!("{}/sdcpp/v1/jobs/{}/cancel", base, job_id))
        .send()
        .await;
    Ok(())
}

/// Map a catalog model's files to `{slot: file_id}` for `model.models`.
/// Slot is derived from the rel_path directory:
///   checkpoints/→model, vae/→vae, diffusion_models/→diffusion_model,
///   text_encoders/→t5xxl|clip_l|clip_g by filename, clip_vision/→clip_vision,
///   audio_encoders/→audio_encoder.
pub fn slot_for_rel_path(rel_path: &str) -> String {
    let rel = rel_path.replace('\\', "/");
    let dir = rel.split('/').next().unwrap_or("");
    let name = rel.rsplit('/').next().unwrap_or("").to_lowercase();
    match dir {
        "checkpoints" => "model".into(),
        "vae" => "vae".into(),
        "diffusion_models" => "diffusion_model".into(),
        "clip_vision" => "clip_vision".into(),
        "audio_encoders" => "audio_encoder".into(),
        "embeddings_connectors" | "text_connectors" => "embeddings_connectors".into(),
        "audio_vaes" | "audio_vae" => "audio_vae".into(),
        "text_encoders" => {
            // GGUF vision projector (llama.cpp mmproj) → `llm_vision`
            // slot, not the text `llm` slot.
            if name.contains("mmproj") || name.contains("vision") {
                "llm_vision".into()
            } else if name.contains("umt5") || name.contains("t5") {
                "t5xxl".into()
            } else if name.contains("clip_l") {
                "clip_l".into()
            } else if name.contains("clip_g") {
                "clip_g".into()
            } else {
                "llm".into()
            }
        }
        _ => "model".into(),
    }
}

/// Convenience smoke test used right after install: the binary must
/// answer `--help` (or `--version`) within 15 s.
pub async fn smoke_test(binary: &Path, extra_path_dirs: &[PathBuf]) -> MediaResult<()> {
    let mut cmd = tokio::process::Command::new(binary);
    cmd.arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    cmd.kill_on_drop(true);
    if let Some(path) = path_env_with(extra_path_dirs) {
        cmd.env("PATH", path);
    }
    let child = cmd.spawn().map_err(|e| {
        MediaError::new(MediaErrorCode::RuntimeUnavailable, e.to_string())
    })?;
    match tokio::time::timeout(Duration::from_secs(15), child.wait_with_output()).await {
        Ok(Ok(o)) if o.status.success() => Ok(()),
        Ok(Ok(o)) => Err(MediaError::new(
            MediaErrorCode::RuntimeUnavailable,
            format!("sd-server --help exited {:?}", o.status.code()),
        )),
        Ok(Err(e)) => Err(MediaError::new(MediaErrorCode::Internal, e.to_string())),
        Err(_) => Err(MediaError::new(
            MediaErrorCode::BackendTimeout,
            "sd-server --help timed out",
        )),
    }
}

/// Shared flag type used across install/generate paths.
pub type CancelFlag = Arc<AtomicBool>;
pub fn cancelled(flag: &CancelFlag) -> bool {
    flag.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::slot_for_rel_path;

    #[test]
    fn slots_match_recipe_categories() {
        assert_eq!(slot_for_rel_path("checkpoints/v1-5.safetensors"), "model");
        assert_eq!(slot_for_rel_path("vae/sdxl_vae.safetensors"), "vae");
        assert_eq!(
            slot_for_rel_path("diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors"),
            "diffusion_model"
        );
        assert_eq!(
            slot_for_rel_path("text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors"),
            "t5xxl"
        );
        assert_eq!(slot_for_rel_path("text_encoders/clip_l.safetensors"), "clip_l");
        assert_eq!(slot_for_rel_path("text_encoders/clip_g.safetensors"), "clip_g");
        assert_eq!(slot_for_rel_path("clip_vision/clip-vise.safetensors"), "clip_vision");
        assert_eq!(slot_for_rel_path("audio_encoders/mmae.safetensors"), "audio_encoder");
        // 2027 catalog additions: Z-Image / FLUX.2 Klein / Wan2.2 TI2V.
        assert_eq!(
            slot_for_rel_path("diffusion_models/z_image_turbo-Q8_0.gguf"),
            "diffusion_model"
        );
        assert_eq!(slot_for_rel_path("text_encoders/qwen_3_4b.safetensors"), "llm");
        assert_eq!(
            slot_for_rel_path("diffusion_models/flux-2-klein-4b-Q8_0.gguf"),
            "diffusion_model"
        );
        assert_eq!(slot_for_rel_path("vae/flux2-vae.safetensors"), "vae");
        assert_eq!(
            slot_for_rel_path("diffusion_models/wan2_2_ti2v_5b_fp16.safetensors"),
            "diffusion_model"
        );
        assert_eq!(
            slot_for_rel_path("text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors"),
            "t5xxl"
        );
        assert_eq!(slot_for_rel_path("vae/wan2_2_vae.safetensors"), "vae");
        // 2027 catalog additions: Qwen-Image / MiniMax-H3 slots.
        assert_eq!(
            slot_for_rel_path("text_encoders/Qwen2.5-VL-7B-Instruct.mmproj-Q8_0.gguf"),
            "llm_vision"
        );
        assert_eq!(
            slot_for_rel_path("text_encoders/p-h3-image_text_encoder_int8_convrot.safetensors"),
            "llm"
        );
        assert_eq!(
            slot_for_rel_path("text_encoders/Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf"),
            "llm"
        );
        assert_eq!(
            slot_for_rel_path("vae/minimax_h3_video_vae_int8_convrot.safetensors"),
            "vae"
        );
        assert_eq!(
            slot_for_rel_path("embeddings_connectors/mmh3-4b-ClipProj-v3.1.safetensors"),
            "embeddings_connectors"
        );
    }

    #[test]
    fn slots_tolerate_windows_separators_and_unknown_dirs() {
        assert_eq!(slot_for_rel_path("checkpoints\\nested\\m.safetensors"), "model");
        assert_eq!(slot_for_rel_path("loras/style.safetensors"), "model");
        assert_eq!(slot_for_rel_path("text_encoders/mistral_small3.safetensors"), "llm");
    }
}
