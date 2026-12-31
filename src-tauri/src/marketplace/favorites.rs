// Favorites persistence — simple JSON store in the marketplace data dir.
// Favorites reference models by their stable marketplace id
// ("catalog:<slug>" or "hf:<owner>/<repo>"), so they survive catalog
// updates and HF re-analysis.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Favorite {
    pub id: String,
    pub name: String,
    pub source: String, // "catalog" | "huggingface"
    /// Server-stamped on add — the frontend does not send it.
    #[serde(default)]
    pub added_at: String,
    /// Optional pinned quantization name.
    #[serde(default)]
    pub quant: Option<String>,
}

pub struct FavoritesStore {
    path: PathBuf,
}

impl FavoritesStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { path: dir.join("favorites.json") }
    }

    pub fn list(&self) -> Vec<Favorite> {
        let bytes = match std::fs::read(&self.path) { Ok(b) => b, Err(_) => return vec![] };
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn add(&self, fav: Favorite) -> Result<()> {
        let mut list = self.list();
        list.retain(|f| f.id != fav.id);
        list.insert(0, fav);
        self.save(&list)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut list = self.list();
        list.retain(|f| f.id != id);
        self.save(&list)
    }

    fn save(&self, list: &[Favorite]) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(list)?)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}
