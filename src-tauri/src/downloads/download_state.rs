use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Verifying,
    Completed,
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadState {
    pub id: String,
    pub filename: String,
    pub url: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub progress: f64, // 0.0 to 1.0
    pub speed_bytes_per_second: u64,
    pub status: DownloadStatus,
    pub expected_hash: Option<String>,
    pub actual_hash: Option<String>,
    pub error: Option<String>,
    pub started_at: Option<u64>,   // Unix timestamp
    pub completed_at: Option<u64>, // Unix timestamp
}

impl DownloadState {
    pub fn new(id: String, filename: String, url: String, total_bytes: u64) -> Self {
        Self {
            id,
            filename,
            url,
            total_bytes,
            downloaded_bytes: 0,
            progress: 0.0,
            speed_bytes_per_second: 0,
            status: DownloadStatus::Queued,
            expected_hash: None,
            actual_hash: None,
            error: None,
            started_at: None,
            completed_at: None,
        }
    }

    pub fn with_expected_hash(mut self, hash: String) -> Self {
        self.expected_hash = Some(hash);
        self
    }


    pub fn set_status(&mut self, status: DownloadStatus) {
        self.status = status;
    }


}
