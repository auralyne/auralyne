// Marketplace runtime state — owned by AppState, shared by commands.
// Holds providers, the favorites store, the HF token (memory + file),
// and the registry of in-flight marketplace downloads.

use crate::marketplace::catalog::CatalogManager;
use crate::marketplace::favorites::FavoritesStore;
use crate::marketplace::huggingface::HuggingFaceProvider;
use crate::marketplace::types::{CatalogStatus, MarketplaceDownload, MarketplaceModel};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Catalog fully loaded + compatibility-enriched for a given
/// (hardware signature, catalog fingerprint) pair. Hardware snapshots
/// and the catalog change rarely — recomputing 1000 models × N quants
/// on every command was the main source of UI lag.
pub struct EnrichedSnapshot {
    pub key: String,
    pub status: CatalogStatus,
    pub models: Arc<Vec<MarketplaceModel>>,
}

pub struct MarketplaceState {
    pub data_dir: PathBuf,
    pub catalog: CatalogManager,
    pub hf: HuggingFaceProvider,
    pub favorites: FavoritesStore,
    /// In-memory HF token (also persisted in data_dir/hf_token, never logged).
    hf_token: std::sync::RwLock<Option<String>>,
    /// Active/recent marketplace downloads keyed by download id.
    pub downloads: Mutex<HashMap<String, MarketplaceDownload>>,
    /// Cancellation flags for in-flight downloads.
    pub download_cancels: Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
    /// Pause flags for in-flight downloads (TCP backpressure holds the
    /// stream; resume continues where it stopped).
    pub download_pauses: Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
    /// Compatibility-enriched catalog cache (see EnrichedSnapshot).
    pub enriched: Mutex<Option<EnrichedSnapshot>>,
}

impl MarketplaceState {
    pub fn new(models_dir: PathBuf) -> Self {
        // Data dir: prefer app data dir, fall back next to models dir.
        let data_dir = dirs::data_dir()
            .map(|d| d.join("auralyne").join("marketplace"))
            .unwrap_or_else(|| models_dir.parent().unwrap_or(&models_dir).join("marketplace"));
        let _ = std::fs::create_dir_all(&data_dir);

        let token_path = data_dir.join("hf_token");
        let hf_token = std::fs::read_to_string(&token_path).ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Self {
            catalog: CatalogManager::new(data_dir.join("catalog")),
            hf: HuggingFaceProvider::new(),
            favorites: FavoritesStore::new(data_dir.clone()),
            data_dir,
            hf_token: std::sync::RwLock::new(hf_token),
            downloads: Mutex::new(HashMap::new()),
            download_cancels: Mutex::new(HashMap::new()),
            download_pauses: Mutex::new(HashMap::new()),
            enriched: Mutex::new(None),
        }
    }

    pub fn hf_token(&self) -> Option<String> {
        self.hf_token.read().ok().and_then(|g| g.clone())
    }

    pub fn set_hf_token(&self, token: Option<String>) {
        if let Ok(mut g) = self.hf_token.write() {
            *g = token.clone();
        }
        let path = self.data_dir.join("hf_token");
        match token {
            Some(t) if !t.trim().is_empty() => {
                let _ = std::fs::write(&path, t.trim());
            }
            _ => { let _ = std::fs::remove_file(&path); }
        }
    }

    /// Token configured? (boolean only — never expose the value)
    pub fn has_hf_token(&self) -> bool { self.hf_token().is_some() }
}

pub type SharedMarketplace = Arc<MarketplaceState>;
