// Runtime paths: managed llama.cpp runtimes live under <data>/runtime,
// completely separate from the legacy project_root/llama.cpp directory.
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct RuntimePaths {
    /// <data>/runtime — owns everything the manager creates.
    pub root: PathBuf,
    /// Currently used runtime directory (real dir, swapped atomically).
    pub active: PathBuf,
    /// Fully downloaded+verified runtime awaiting next-launch activation.
    pub pending: PathBuf,
    /// Versioned staging directories during install.
    pub versions: PathBuf,
    /// Previous working runtime kept as a rollback fallback.
    pub backup: PathBuf,
    /// Partial and complete archives.
    pub downloads: PathBuf,
    /// metadata.json + per-version metadata.
    pub metadata: PathBuf,
}

impl RuntimePaths {
    pub fn new(data_dir: &Path) -> Self {
        let root = data_dir.join("runtime");
        Self {
            active: root.join("active"),
            pending: root.join("pending"),
            versions: root.join("versions"),
            backup: root.join("backup"),
            downloads: root.join("downloads"),
            metadata: root.join("metadata"),
            root,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for d in [
            &self.root,
            &self.active,
            &self.pending,
            &self.versions,
            &self.backup,
            &self.downloads,
            &self.metadata,
        ] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }

    pub fn meta_file(&self) -> PathBuf {
        self.metadata.join("manager.json")
    }

    /// True when `active` contains a llama-server binary at top level or in
    /// the usual build output subdirs.
    pub fn active_has_server(&self) -> bool {
        crate::core::find_llama_server(&self.active).is_some()
    }

    pub fn backup_has_server(&self) -> bool {
        crate::core::find_llama_server(&self.backup).is_some()
    }
}
