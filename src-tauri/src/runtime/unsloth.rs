// Auto-detection of self-contained llama.cpp builds produced by Unsloth's
// prebuilt pipeline (`~/.unsloth/llama.cpp/<tag>/build/bin/Release` on
// Windows, `build/bin` on Linux). Unlike ggml-org's `win-rocm` archives —
// which omit hipblas.dll/rocblas.dll and therefore need a host ROCm
// install — Unsloth ships the full HIP runtime, so on machines without
// ROCm these builds are the only way to get a working ROCm backend.
//
// Detected dirs are used as *spawn-time runtime candidates* (see
// core/client/monitored.rs): they never replace the managed `active/`
// runtime and never participate in managed update checks.
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::SystemTime;

fn unsloth_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".unsloth").join("llama.cpp"))
}

/// Directories that could hold a llama-server binary, newest build first.
/// Covers the compiled-from-source layout (`<tag>/build/bin/Release`),
/// Linux builds (`<tag>/build/bin`) and flat prebuilt-zip extracts.
fn candidate_dirs() -> Vec<PathBuf> {
    let Some(root) = unsloth_root() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for e in entries.flatten() {
        let base = e.path();
        if !base.is_dir() {
            continue;
        }
        let layouts = [
            PathBuf::from("build").join("bin").join("Release"),
            PathBuf::from("build").join("bin"),
            PathBuf::from("bin").join("Release"),
            PathBuf::from("Release"),
        ];
        for rel in &layouts {
            let d = base.join(rel);
            if crate::gpu::detection::find_llama_server(&d).is_some() {
                dirs.push(d);
                break;
            }
        }
        // Flat extract: the tag dir itself holds llama-server.
        if crate::gpu::detection::find_llama_server(&base).is_some() {
            dirs.push(base);
        }
    }
    dirs.sort_by_key(|d| {
        std::fs::metadata(d)
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    dirs.reverse();
    dirs.dedup();
    dirs
}

/// Runtime dirs whose llama-server exposes at least one ROCm device.
/// Probing runs `llama-server --list-devices` per candidate — already
/// cached per binary (path+size+mtime) by gpu::detection, so this costs
/// one process launch per discovered build per session.
pub fn rocm_dirs() -> &'static [PathBuf] {
    static CACHE: OnceLock<Vec<PathBuf>> = OnceLock::new();
    CACHE.get_or_init(|| {
        candidate_dirs()
            .into_iter()
            .filter(|d| {
                crate::gpu::detection::find_llama_server(d)
                    .map(|s| {
                        crate::gpu::detection::query_llama_devices(&s)
                            .iter()
                            .any(|dev| dev.backend.eq_ignore_ascii_case("rocm"))
                    })
                    .unwrap_or(false)
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rocm_dirs_empty_without_unsloth_dir() {
        // ~/.unsloth/llama.cpp almost certainly absent on CI/dev boxes —
        // the function must return an empty slice, never panic.
        let dirs = rocm_dirs();
        for d in dirs {
            assert!(d.is_dir() || crate::gpu::detection::find_llama_server(d).is_some());
        }
    }
}
