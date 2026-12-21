use super::*;

#[derive(Clone)]
pub struct ModelDownloader {
    /// Directory the downloader was constructed with (resolved at startup,
    /// already honors the user's custom models_dir setting).
    pub models_dir: PathBuf,
    /// Platform default models dir (app-data/models or the dev tree) —
    /// used when the user clears their custom setting.
    pub default_dir: PathBuf,
    /// Live models directory — updated by `set_models_dir` when the user
    /// changes the folder in Settings. All download/resolve paths must go
    /// through `dir()` instead of reading `models_dir` directly.
    pub active_dir: Arc<TokioMutex<PathBuf>>,
    pub cancel_tx: Arc<TokioMutex<Option<watch::Sender<bool>>>>,
    pub client: Client,
}

impl ModelDownloader {
    pub fn new(models_dir: PathBuf, default_dir: PathBuf) -> Self {
        fs::create_dir_all(&models_dir).ok();
        let active_dir = Arc::new(TokioMutex::new(models_dir.clone()));
        let (tx, _) = watch::channel(false);

        // Configure HTTP client for optimal download performance
        // No total request timeout: model files can be tens of GB and take
        // hours on slow connections. Only the TCP connect is time-limited.
        let client = Client::builder()
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .pool_max_idle_per_host(10)
            .connect_timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            models_dir,
            default_dir,
            active_dir,
            cancel_tx: Arc::new(TokioMutex::new(Some(tx))),
            client,
        }
    }

    /// Effective models directory (custom setting or startup default).
    pub async fn dir(&self) -> PathBuf {
        self.active_dir.lock().await.clone()
    }

    /// Point the downloader at a new models directory (Settings change).
    pub async fn set_dir(&self, dir: PathBuf) {
        *self.active_dir.lock().await = dir;
    }

    pub async fn cancel_download(&self) {
        let mut tx_guard = self.cancel_tx.lock().await;
        if let Some(tx) = tx_guard.take() {
            let _ = tx.send(true);
        }
    }

    pub async fn reset_cancellation(&self) {
        let mut tx_guard = self.cancel_tx.lock().await;
        if tx_guard.is_none() {
            let (tx, _) = watch::channel(false);
            *tx_guard = Some(tx);
        }
    }

    pub async fn download_model_from_hf(
        &self,
        repo_id: &str,
        file_name: &str,
        target_path: &PathBuf,
        model_id: &str,
        window: Option<&tauri::Window>,
    ) -> Result<()> {
        // Check if file exists and is complete
        if target_path.exists() {
            let metadata = fs::metadata(target_path)?;
            let file_size = metadata.len();

            // If file is empty or very small (< 1MB), delete it and re-download
            if file_size < 1_000_000 {
                println!(
                    "File exists but is incomplete ({} bytes), deleting and re-downloading",
                    file_size
                );
                fs::remove_file(target_path)?;
            } else {
                println!("Model already exists and is complete: {:?}", target_path);
                return Ok(());
            }
        }

        let url = crate::marketplace::huggingface::resolve_hf_url(&format!(
            "https://huggingface.co/{}/resolve/main/{}",
            repo_id, file_name
        ));

        println!("Downloading model from: {}", url);
        println!("Target path: {:?}", target_path);

        // Get cancellation receiver
        let mut cancel_rx = {
            let tx_guard = self.cancel_tx.lock().await;
            if let Some(tx) = tx_guard.as_ref() {
                tx.subscribe()
            } else {
                // Create a new channel if none exists
                let (_tx, rx) = watch::channel(false);
                drop(tx_guard);
                rx
            }
        };

        let response = self.client.get(&url).send().await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "Failed to download model: HTTP {}",
                response.status()
            ));
        }

        let total_bytes = response.content_length();

        // Fail early when the target drive cannot hold the file: models are
        // multi-GB and running out of space mid-download leaves a corrupt
        // partial file and a confusing low-level IO error.
        if let Some(total) = total_bytes {
            if let Some((avail, mount)) = free_space_for_path(target_path) {
                const HEADROOM: u64 = 200_000_000; // ~200 MB fs overhead
                if avail < total.saturating_add(HEADROOM) {
                    let msg = format!(
                        "Not enough disk space on {}: need {:.1} GB, only {:.1} GB free",
                        mount,
                        total as f64 / 1e9,
                        avail as f64 / 1e9
                    );
                    println!("[DOWNLOAD] {}", msg);
                    if let Some(w) = window {
                        let _ = w.emit("model_download_error", (model_id, msg.clone()));
                    }
                    return Err(anyhow::anyhow!("{}", msg));
                }
            }
        }

        let mut downloaded_bytes: u64 = 0;
        let start_time = std::time::Instant::now();
        let mut last_emitted_progress: f64 = 0.0;

        let mut file = std::fs::File::create(target_path)?;

        let mut stream = response.bytes_stream();

        loop {
            tokio::select! {
                _ = cancel_rx.changed() => {
                    println!("Download cancelled by user");
                    file.flush()?;
                    drop(file);
                    // Delete partial file
                    if target_path.exists() {
                        fs::remove_file(target_path)?;
                        println!("Deleted partial file: {:?}", target_path);
                    }
                    // Emit cancellation event
                    if let Some(w) = window {
                        let _ = w.emit("model_download_cancelled", model_id);
                    }
                    return Err(anyhow::anyhow!("Download cancelled"));
                }
                result = stream.next() => {
                    match result {
                        Some(chunk_result) => {
                            let chunk = chunk_result.map_err(|e| anyhow::anyhow!("Download error: {}", e))?;
                            downloaded_bytes += chunk.len() as u64;

                            io::copy(&mut chunk.as_ref(), &mut file)?;

                            // Calculate progress
                            let progress = if let Some(total) = total_bytes {
                                (downloaded_bytes as f64 / total as f64) * 100.0
                            } else {
                                0.0
                            };

                            // Only emit progress if it increased by at least 1%
                            if progress - last_emitted_progress >= 1.0 {
                                last_emitted_progress = progress;

                                // Calculate speed and ETA
                                let elapsed = start_time.elapsed().as_secs_f64();
                                let speed = if elapsed > 0.0 {
                                    Some(downloaded_bytes as f64 / elapsed)
                                } else {
                                    None
                                };

                                let eta = if let (Some(total), Some(s)) = (total_bytes, speed) {
                                    if s > 0.0 {
                                        Some((total - downloaded_bytes) as f64 / s)
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                };

                                // Emit progress event if window is available
                                if let Some(w) = window {
                                    let progress_data = serde_json::json!({
                                        "model_id": model_id,
                                        "downloaded_bytes": downloaded_bytes,
                                        "total_bytes": total_bytes,
                                        "progress": progress,
                                        "speed_bytes_per_second": speed,
                                        "eta_seconds": eta,
                                        "status": "downloading"
                                    });
                                    let _ = w.emit("model_download_progress", progress_data);
                                }

                                println!("Download progress: {:.1}% ({:.2} MB / {:.2} MB)",
                                    progress,
                                    downloaded_bytes as f64 / 1_000_000.0,
                                    total_bytes.map(|b| b as f64 / 1_000_000.0).unwrap_or(0.0)
                                );
                            }
                        }
                        None => {
                            // Stream finished
                            break;
                        }
                    }
                }
            }
        }

        file.flush()?;

        println!("Model downloaded successfully: {:?}", target_path);
        Ok(())
    }

    pub async fn download_model_from_hf_url(
        &self,
        model_id: &str,
        window: Option<&tauri::Window>,
    ) -> Result<String> {
        // Reset cancellation flag before starting download
        self.reset_cancellation().await;

        let (repo_id, file_name) = match model_id {
            "arduino-llm-7b" => ("mradermacher/ArduinoLLM-7B-GGUF", "ArduinoLLM-7B.Q6_K.gguf"),
            "qwen3.5-9b" => ("unsloth/Qwen3.5-9B-GGUF", "Qwen3.5-9B-Q4_K_M.gguf"),
            "gpt-oss-20b" => ("unsloth/gpt-oss-20b-GGUF", "gpt-oss-20b-Q4_K_M.gguf"),
            "devstral-small-2-24b" => (
                "bartowski/mistralai_Devstral-Small-2-24B-Instruct-2512-GGUF",
                "mistralai_Devstral-Small-2-24B-Instruct-2512-Q4_K_S.gguf",
            ),
            "gemma-4-26b-a4b" => (
                "unsloth/gemma-4-26B-A4B-it-GGUF",
                "gemma-4-26B-A4B-it-UD-IQ4_XS.gguf",
            ),
            "industrial-coder-thinking" => (
                "mradermacher/IndustrialCoder-Thinking-GGUF",
                "IndustrialCoder-Thinking.Q3_K_S.gguf",
            ),
            "swift-1.5-qwen3.8-27b" => (
                "mradermacher/Swift-1.5-Qwen3.8-27b-i1-GGUF",
                "Swift-1.5-Qwen3.8-27b.i1-Q3_K_M.gguf",
            ),
            _ => return Err(anyhow::anyhow!("Unknown model ID: {}", model_id)),
        };

        let target_path = self.dir().await.join(file_name);
        self.download_model_from_hf(repo_id, file_name, &target_path, model_id, window)
            .await?;
        Ok(target_path.to_string_lossy().to_string())
    }
}

/// Available bytes on the filesystem hosting `path`, plus a display name for
/// that mount. Returns `None` when no disk mount matches (e.g. UNC paths).
pub(crate) fn free_space_for_path(path: &std::path::Path) -> Option<(u64, String)> {
    let target = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut best: Option<(u64, String)> = None;
    for d in disks.list() {
        let mount = d.mount_point().to_string_lossy().replace('/', "\\");
        let m = mount.trim_end_matches('\\').to_lowercase();
        if m.is_empty() {
            continue;
        }
        let matches = target == m
            || target.starts_with(&format!("{}\\", m))
            || (cfg!(windows) && target.starts_with(&m));
        if matches {
            let avail = d.available_space();
            if best.as_ref().map_or(true, |(b, _)| avail > *b) {
                best = Some((avail, mount.trim_end_matches('\\').to_string()));
            }
        }
    }
    best
}
