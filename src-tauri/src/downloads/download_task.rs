use super::download_state::{DownloadState, DownloadStatus};
use crate::models::verifier::ModelVerifier;
use anyhow::Result;
use futures_util::StreamExt;
use reqwest::Client;
use std::io::SeekFrom;
use std::path::PathBuf;
use std::time::Instant;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs::File;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

pub struct DownloadTask {
    state: DownloadState,
    dest_path: PathBuf,
    client: Client,
}

impl DownloadTask {
    pub fn new(state: DownloadState, dest_path: PathBuf) -> Self {
        Self {
            state,
            dest_path,
            client: Client::builder()
                .connect_timeout(std::time::Duration::from_secs(60))
                .timeout(std::time::Duration::from_secs(3600)) // 1 hour timeout for large files
                .build()
                .unwrap(),
        }
    }



    pub async fn execute(&mut self) -> Result<DownloadState> {
        let part_path = self.dest_path.with_extension("gguf.part");

        // Set start time
        self.state.started_at = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        );

        // Check if partial download exists
        let start_byte = if part_path.exists() {
            let metadata = tokio::fs::metadata(&part_path).await?;
            metadata.len()
        } else {
            0
        };

        // Create or open partial file
        let mut file = if start_byte > 0 {
            File::options().write(true).open(&part_path).await?
        } else {
            File::create(&part_path).await?
        };

        if start_byte > 0 {
            file.seek(SeekFrom::Start(start_byte)).await?;
        }

        // Build request with range header if resuming
        let mut request = self.client.get(&self.state.url);
        if start_byte > 0 {
            request = request.header("Range", format!("bytes={}-", start_byte));
        }

        let response = request.send().await?;

        if !response.status().is_success() {
            if start_byte > 0 && response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                // Server doesn't support resume, restart
                tokio::fs::remove_file(&part_path).await.ok();
                return self.download_fresh(&part_path).await;
            }
            return Err(anyhow::anyhow!("HTTP error: {}", response.status()));
        }

        let total_bytes = response.content_length().unwrap_or(self.state.total_bytes);
        self.state.total_bytes = total_bytes;

        let mut stream = response.bytes_stream();
        let mut downloaded = start_byte;
        let start_time = Instant::now();
        let mut last_update = Instant::now();

        self.state.status = DownloadStatus::Downloading;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;

            downloaded += chunk.len() as u64;
            self.state.downloaded_bytes = downloaded;

            // Update progress every second
            if last_update.elapsed().as_secs() >= 1 {
                let elapsed = start_time.elapsed().as_secs_f64();
                let speed = if elapsed > 0.0 {
                    (downloaded as f64 / elapsed) as u64
                } else {
                    0
                };

                self.state.speed_bytes_per_second = speed;
                if total_bytes > 0 {
                    self.state.progress = (downloaded as f64) / (total_bytes as f64);
                }
                last_update = Instant::now();
            }
        }

        // Final progress update
        let elapsed = start_time.elapsed().as_secs_f64();
        let speed = if elapsed > 0.0 {
            (downloaded as f64 / elapsed) as u64
        } else {
            0
        };
        self.state.speed_bytes_per_second = speed;
        if total_bytes > 0 {
            self.state.progress = (downloaded as f64) / (total_bytes as f64);
        }

        file.flush().await?;

        // Atomic rename from .part to final file
        tokio::fs::rename(&part_path, &self.dest_path).await?;

        // Verify integrity if expected hash is provided
        if let Some(ref expected_hash) = self.state.expected_hash {
            self.state.status = DownloadStatus::Verifying;

            match ModelVerifier::verify_checksum(&self.dest_path, expected_hash) {
                Ok(_) => {
                    self.state.actual_hash = Some(expected_hash.clone());
                    self.state.status = DownloadStatus::Completed;
                }
                Err(_) => {
                    let actual_hash = ModelVerifier::calculate_sha256(&self.dest_path)
                        .map_err(anyhow::Error::msg)?;
                    self.state.actual_hash = Some(actual_hash);
                    self.state.status = DownloadStatus::Failed(
                        "Integrity check failed: checksum mismatch".to_string(),
                    );
                    // Delete corrupted file
                    tokio::fs::remove_file(&self.dest_path).await.ok();
                    return Ok(self.state.clone());
                }
            }
        } else {
            self.state.status = DownloadStatus::Completed;
        }

        self.state.completed_at = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        );

        Ok(self.state.clone())
    }

    async fn download_fresh(&mut self, part_path: &PathBuf) -> Result<DownloadState> {
        let mut file = File::create(part_path).await?;

        let response = self.client.get(&self.state.url).send().await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("HTTP error: {}", response.status()));
        }

        let total_bytes = response.content_length().unwrap_or(self.state.total_bytes);
        self.state.total_bytes = total_bytes;

        let mut stream = response.bytes_stream();
        let mut downloaded = 0;
        let start_time = Instant::now();
        let mut last_update = Instant::now();

        self.state.status = DownloadStatus::Downloading;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;

            downloaded += chunk.len() as u64;
            self.state.downloaded_bytes = downloaded;

            if last_update.elapsed().as_secs() >= 1 {
                let elapsed = start_time.elapsed().as_secs_f64();
                let speed = if elapsed > 0.0 {
                    (downloaded as f64 / elapsed) as u64
                } else {
                    0
                };

                self.state.speed_bytes_per_second = speed;
                if total_bytes > 0 {
                    self.state.progress = (downloaded as f64) / (total_bytes as f64);
                }
                last_update = Instant::now();
            }
        }

        file.flush().await?;
        tokio::fs::rename(part_path, &self.dest_path).await?;

        // Verify integrity if expected hash is provided
        if let Some(ref expected_hash) = self.state.expected_hash {
            self.state.status = DownloadStatus::Verifying;

            match ModelVerifier::verify_checksum(&self.dest_path, expected_hash) {
                Ok(_) => {
                    self.state.actual_hash = Some(expected_hash.clone());
                    self.state.status = DownloadStatus::Completed;
                }
                Err(_) => {
                    let actual_hash = ModelVerifier::calculate_sha256(&self.dest_path)
                        .map_err(anyhow::Error::msg)?;
                    self.state.actual_hash = Some(actual_hash);
                    self.state.status = DownloadStatus::Failed(
                        "Integrity check failed: checksum mismatch".to_string(),
                    );
                    tokio::fs::remove_file(&self.dest_path).await.ok();
                    return Ok(self.state.clone());
                }
            }
        } else {
            self.state.status = DownloadStatus::Completed;
        }

        self.state.completed_at = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        );

        Ok(self.state.clone())
    }
}
