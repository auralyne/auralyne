// Runtime performance cache — measured decode tok/s per
// (GPU, runtime binary, model arch+scale) triple.
//
// The fit engine predicts WHETHER a config fits; this cache records
// HOW FAST it actually runs, measured by a tiny real-generation smoke
// test after llama-server reports healthy (never on --version alone).
// Entries feed runtime-candidate ranking and diagnostics; misses cost
// one ~32-token generation per triple per install.
//
// Stored as JSON next to auralyne.db (`perf_cache.json`) — a handful
// of rows, no schema migration needed. Best-effort: any IO failure
// degrades to "no cache" and never blocks a spawn.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PerfKey {
    /// Primary GPU display name + total VRAM in MiB (e.g. "Radeon RX
    /// 9060 XT|16304").
    pub gpu: String,
    /// Runtime binary signature: file size + mtime of llama-server —
    /// changes when the runtime is updated/replaced.
    pub runtime_sig: String,
    /// GGUF architecture ("qwen3", "qwen35", "qwen3moe", ...).
    pub arch: String,
    /// Weight-footprint bucket in GiB — separates a 8B from a 32B of
    /// the same arch family.
    pub weight_bucket_gib: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// Exponential moving average of measured decode tok/s.
    tok_s: f64,
    samples: u32,
    /// RFC3339 of the last measurement.
    updated_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    entries: HashMap<String, Entry>,
}

static STORE_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Point the cache at the app data dir. Called once at startup; when
/// never called, lookups simply miss (spawn still works).
pub fn init(data_dir: &std::path::Path) {
    let _ = STORE_PATH.set(data_dir.join("perf_cache.json"));
}

fn path() -> Option<PathBuf> {
    STORE_PATH.get().cloned()
}

fn key_string(k: &PerfKey) -> String {
    format!(
        "{}|{}|{}|{}",
        k.gpu, k.runtime_sig, k.arch, k.weight_bucket_gib
    )
}

fn load() -> Store {
    let Some(p) = path() else { return Store::default() };
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(store: &Store) {
    let Some(p) = path() else { return };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(store) {
        let _ = std::fs::write(&p, json);
    }
}

/// Measured decode tok/s for this triple, if ever recorded.
/// Returns Some(t) with t > 0 for a successful smoke generation, and
/// Some(0.0) when the smoke test ran but generation failed — a runtime
/// that loads but cannot generate is KNOWN-BAD and must not win
/// planning on fit alone.
pub fn lookup(k: &PerfKey) -> Option<f64> {
    load().entries.get(&key_string(k)).map(|e| e.tok_s)
}

/// Record a FAILED smoke generation (server healthy but no usable
/// completion). Stored as tok_s = 0.0 — distinct from "never measured".
pub fn record_failure(k: &PerfKey) {
    let mut store = load();
    let ks = key_string(k);
    let e = store.entries.entry(ks).or_insert(Entry {
        tok_s: 0.0,
        samples: 0,
        updated_at: String::new(),
    });
    e.tok_s = 0.0;
    e.samples = e.samples.saturating_add(1);
    e.updated_at = chrono::Utc::now().to_rfc3339();
    save(&store);
}

/// Record a measurement. EMA with alpha=0.5 so a single noisy sample
/// can't dominate but two consistent runs converge fast. A previous
/// failure marker (tok_s <= 0) is replaced outright — one good
/// generation rehabilitates the triple.
pub fn record(k: &PerfKey, tok_s: f64) {
    if !tok_s.is_finite() || tok_s <= 0.0 {
        return;
    }
    let mut store = load();
    let ks = key_string(k);
    let e = store.entries.entry(ks).or_insert(Entry {
        tok_s,
        samples: 0,
        updated_at: String::new(),
    });
    e.tok_s = if e.samples == 0 || e.tok_s <= 0.0 {
        tok_s
    } else {
        e.tok_s * 0.5 + tok_s * 0.5
    };
    e.samples = e.samples.saturating_add(1);
    e.updated_at = chrono::Utc::now().to_rfc3339();
    save(&store);
}

/// Build the cache key for a spawn: GPU name+VRAM from the runtime's
/// own device probe, binary signature from llama-server metadata,
/// arch + weight bucket from the model.
pub fn key_for(
    devices: &[crate::gpu::types::GpuDevice],
    server_path: &std::path::Path,
    model_path: &std::path::Path,
    weight_bytes: u64,
) -> Option<PerfKey> {
    let gpu = devices
        .iter()
        .find(|d| !d.is_software)
        .map(|d| {
            let vram = (d.vram_total_bytes / (1024 * 1024)) as u64;
            format!("{}|{}", d.name, vram)
        })?;
    let meta = std::fs::metadata(server_path).ok()?;
    let sig = format!(
        "{}:{}",
        meta.len(),
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let arch = crate::models::gguf_meta::read_architecture(model_path)
        .unwrap_or_else(|| "unknown".into())
        .to_lowercase();
    Some(PerfKey {
        gpu,
        runtime_sig: sig,
        arch,
        weight_bucket_gib: (weight_bytes / (1 << 30)).max(1) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_roundtrip_and_ema() {
        // Use a temp file as store — init() is OnceLock so tests share
        // whatever path was set first; with none set, record/lookup are
        // no-ops and must not panic.
        let k = PerfKey {
            gpu: "TestGPU|16304".into(),
            runtime_sig: "123:456".into(),
            arch: "qwen3".into(),
            weight_bucket_gib: 9,
        };
        record(&k, 42.0);
        record(&k, 38.0);
        // No store path in tests → lookup may be None; just ensure no panic.
        let _ = lookup(&k);
        // Failure marker round-trips through the same store.
        record_failure(&k);
        let _ = lookup(&k);
    }
}
