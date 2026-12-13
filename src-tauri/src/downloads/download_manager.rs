use super::download_state::{DownloadState, DownloadStatus};
use super::download_task::DownloadTask;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Manager, Runtime};
use tokio::sync::Mutex;
use uuid::Uuid;

pub struct DownloadManager {
    downloads: Arc<Mutex<HashMap<String, DownloadState>>>,
    active_tasks: Arc<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self {
            downloads: Arc::new(Mutex::new(HashMap::new())),
            active_tasks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Start a new download
    pub async fn start_download<R: Runtime>(
        &self,
        manager: &impl Manager<R>,
        url: String,
        dest_path: PathBuf,
        filename: String,
        expected_hash: Option<String>,
    ) -> Result<String, String> {
        let id = Uuid::new_v4().to_string();

        // Get file size to determine total bytes
        let total_bytes = self.get_remote_size(&url).await.unwrap_or(0);

        let mut state = DownloadState::new(id.clone(), filename, url, total_bytes);
        if let Some(hash) = expected_hash {
            state = state.with_expected_hash(hash);
        }

        // Store the download state
        {
            let mut downloads = self.downloads.lock().await;
            downloads.insert(id.clone(), state.clone());
        }

        // Emit download started event
        if let Some(window) = manager.get_window("main") {
            let _ = window.emit("download_started", &state);
        }

        // Spawn the download task
        let downloads_arc = self.downloads.clone();
        let app_handle = manager.app_handle();
        let id_clone = id.clone();

        let handle = tokio::spawn(async move {
            let mut task = DownloadTask::new(state, dest_path);

            // Execute download with progress updates
            let result = task.execute().await;

            match result {
                Ok(final_state) => {
                    // Update the download state
                    {
                        let mut downloads = downloads_arc.lock().await;
                        downloads.insert(id_clone.clone(), final_state.clone());
                    }

                    // Emit appropriate event based on status
                    if let Some(w) = app_handle.get_window("main") {
                        match final_state.status {
                            DownloadStatus::Completed => {
                                let _ = w.emit("download_completed", &final_state);
                            }
                            DownloadStatus::Failed(_) => {
                                let _ = w.emit("download_failed", &final_state);
                            }
                            DownloadStatus::Cancelled => {
                                let _ = w.emit("download_cancelled", &final_state);
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    // Handle error
                    let mut downloads = downloads_arc.lock().await;
                    if let Some(state) = downloads.get_mut(&id_clone) {
                        state.set_status(DownloadStatus::Failed(e.to_string()));
                        if let Some(w) = app_handle.get_window("main") {
                            let _ = w.emit("download_failed", &*state);
                        }
                    }
                }
            }
        });

        // Store the task handle
        {
            let mut tasks = self.active_tasks.lock().await;
            tasks.insert(id.clone(), handle);
        }

        Ok(id)
    }

    /// Get the current state of a download
    pub async fn get_download(&self, id: &str) -> Option<DownloadState> {
        let downloads = self.downloads.lock().await;
        downloads.get(id).cloned()
    }

    /// Get all downloads
    pub async fn get_all_downloads(&self) -> Vec<DownloadState> {
        let downloads = self.downloads.lock().await;
        downloads.values().cloned().collect()
    }

    /// Cancel a download
    pub async fn cancel_download(&self, id: &str) -> Result<(), String> {
        // Abort the task
        {
            let mut tasks = self.active_tasks.lock().await;
            if let Some(handle) = tasks.remove(id) {
                handle.abort();
            }
        }

        // Update the state
        {
            let mut downloads = self.downloads.lock().await;
            if let Some(state) = downloads.get_mut(id) {
                state.set_status(DownloadStatus::Cancelled);
            }
        }

        Ok(())
    }

    /// Retry a failed download
    pub async fn retry_download<R: Runtime>(
        &self,
        manager: &impl Manager<R>,
        id: &str,
    ) -> Result<(), String> {
        let state = {
            let downloads = self.downloads.lock().await;
            downloads.get(id).cloned()
        };

        if let Some(state) = state {
            // Clean up the failed download
            self.cancel_download(id).await?;

            // Restart the download
            let dest_path = PathBuf::from(format!("/models/models/{}", state.filename));
            self.start_download(
                manager,
                state.url,
                dest_path,
                state.filename,
                state.expected_hash,
            )
            .await?;
        }

        Ok(())
    }

    /// Remove a download from the manager (after completion/failure)
    pub async fn remove_download(&self, id: &str) {
        let mut downloads = self.downloads.lock().await;
        downloads.remove(id);

        let mut tasks = self.active_tasks.lock().await;
        tasks.remove(id);
    }

    async fn get_remote_size(&self, url: &str) -> Result<u64, String> {
        let client = reqwest::Client::new();
        let response = client
            .head(url)
            .send()
            .await
            .map_err(|e| format!("Failed to get remote size: {}", e))?;

        if response.status().is_success() {
            Ok(response.content_length().unwrap_or(0))
        } else {
            Err(format!("HTTP error: {}", response.status()))
        }
    }
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self::new()
    }
}
