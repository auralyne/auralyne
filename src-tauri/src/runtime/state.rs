// Runtime update manager — states and serializable status for the UI.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuntimeState {
    NotInstalled,
    Checking,
    UpToDate,
    UpdateAvailable,
    Downloading,
    Verifying,
    Extracting,
    PendingActivation,
    Activating,
    Active,
    Cleaning,
    Offline,
    Error,
}

/// Metadata persisted for an installed/pending runtime version.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMeta {
    pub repository: String,
    pub tag: String,
    pub asset_id: u64,
    pub asset_name: String,
    pub backend: String,
    pub platform: String,
    pub architecture: String,
    #[serde(default)]
    pub digest: Option<String>,
    pub installed_at: String,
    /// "active" | "pending" | "failed"
    pub status: String,
}

/// A runtime asset that failed validation on this machine. Scoped to the
/// hardware fingerprint at rejection time: the same asset may be retried
/// after a hardware change (e.g. a new GPU could make it work).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedAsset {
    pub asset_id: u64,
    /// Why it was rejected (smoke test error, backend mismatch…).
    pub reason: String,
    /// RFC3339 rejection timestamp.
    pub rejected_at: String,
    /// Hardware fingerprint of the machine that rejected it.
    pub fingerprint: String,
}

/// Persisted manager state (manager.json).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerMeta {
    #[serde(default)]
    pub active: Option<RuntimeMeta>,
    #[serde(default)]
    pub pending: Option<RuntimeMeta>,
    #[serde(default)]
    pub last_check_at: Option<String>,
    #[serde(default)]
    pub last_release_tag: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Assets that failed activation on this machine (fingerprint-scoped).
    #[serde(default)]
    pub rejected_assets: Vec<RejectedAsset>,
}

impl ManagerMeta {
    /// Asset ids rejected *for this exact hardware fingerprint* — older
    /// rejections from different hardware are ignored so a GPU change can
    /// legitimately retry an asset.
    pub fn rejected_ids_for(&self, fingerprint: &str) -> std::collections::HashSet<u64> {
        self.rejected_assets
            .iter()
            .filter(|r| r.fingerprint == fingerprint)
            .map(|r| r.asset_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rej(id: u64, fp: &str) -> RejectedAsset {
        RejectedAsset {
            asset_id: id,
            reason: "smoke test failed".into(),
            rejected_at: "2026-01-01T00:00:00Z".into(),
            fingerprint: fp.into(),
        }
    }

    #[test]
    fn rejected_ids_scoped_to_fingerprint() {
        let mut m = ManagerMeta::default();
        m.rejected_assets.push(rej(42, "fp-A"));
        m.rejected_assets.push(rej(43, "fp-A"));
        m.rejected_assets.push(rej(44, "fp-B"));

        // Same hardware → both rejections apply.
        let ids = m.rejected_ids_for("fp-A");
        assert!(ids.contains(&42) && ids.contains(&43));
        assert!(!ids.contains(&44));

        // Hardware changed → old rejections ignored, asset may retry.
        let ids_b = m.rejected_ids_for("fp-B");
        assert!(ids_b.contains(&44) && !ids_b.contains(&42));

        // Unknown fingerprint → nothing rejected.
        assert!(m.rejected_ids_for("fp-C").is_empty());
    }

    #[test]
    fn manager_meta_json_roundtrip_with_rejections() {
        let mut m = ManagerMeta::default();
        m.rejected_assets.push(rej(7, "fp-X"));
        let json = serde_json::to_string(&m).unwrap();
        let back: ManagerMeta = serde_json::from_str(&json).unwrap();
        assert_eq!(back.rejected_assets.len(), 1);
        assert_eq!(back.rejected_assets[0].reason, "smoke test failed");
        // Legacy manager.json without rejected_assets still parses.
        let legacy: ManagerMeta = serde_json::from_str("{}").unwrap();
        assert!(legacy.rejected_assets.is_empty());
    }
}

/// Status snapshot exposed to the frontend.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatusInfo {
    pub state: RuntimeState,
    /// Effective llama_path in use right now.
    pub runtime_path: String,
    /// "managed" | "legacy" | "none"
    pub source: String,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_backend: Option<String>,
    #[serde(default)]
    pub installed_arch: Option<String>,
    #[serde(default)]
    pub installed_at: Option<String>,
    #[serde(default)]
    pub available_version: Option<String>,
    #[serde(default)]
    pub available_backend: Option<String>,
    #[serde(default)]
    pub last_check_at: Option<String>,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub pending_version: Option<String>,
}
