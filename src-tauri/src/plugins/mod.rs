//! Plugin system: scripted tools, bundles ("packs") and a plugin catalog.
//!
//! Layout under `<cwd>/data/plugins/`:
//!   tools/<id>/tool.json + scripts   — custom tools exposed to the model
//!   packs/<id>/pack.json             — installed pack manifests
//!   .staging/<token>/                — import previews awaiting confirmation
//!   catalog.json                     — user-editable plugin catalog
//!
//! A "tool" plugin is a directory with a `tool.json` manifest and any
//! supporting files (scripts). The manifest declares the JSON schema the
//! model sees plus a shell `command` template run inside the workspace.
//! Arguments reach the script through the `AURALYNE_TOOL_ARGS` env var
//! (compact JSON) — never interpolated into the command line, so model
//! output cannot inject shell syntax. `{tool_dir}` and `{project_dir}`
//! placeholders in `command` are expanded to quoted absolute paths
//! (`{tool_dir}` is canonicalized — prefer the `AURALYNE_TOOL_DIR` /
//! `AURALYNE_PROJECT_DIR` env vars when the path may contain spaces).
//! Scripts should use a `.cjs` extension when they need `require()`:
//! a nearby `package.json` with `"type": "module"` would otherwise make
//! Node treat `run.js` as ESM.
//!
//! A "pack" is a folder/zip with optional `pack.json` plus `skills/`
//! (dirs containing SKILL.md), `tools/` (dirs containing tool.json) and
//! `mcp.json` or `mcp/*.json` connector definitions. Installing a pack
//! distributes its parts into the skills tree, the tool registry and the
//! MCP connector list; the pack manifest records what was installed so
//! the pack can be uninstalled later.

pub mod catalog;
pub mod packs;
pub mod tools;

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};

pub(crate) const MAX_IMPORT_FILES: usize = 500;
pub(crate) const MAX_IMPORT_FILE_BYTES: u64 = 5 * 1024 * 1024; // 5 MiB
pub(crate) const MAX_IMPORT_TOTAL_BYTES: u64 = 100 * 1024 * 1024; // 100 MiB
pub(crate) const MAX_ZIP_ENTRIES: usize = 5000;

pub struct PluginManager {
    root: PathBuf,
}

static GLOBAL: OnceLock<PluginManager> = OnceLock::new();

impl PluginManager {
    pub fn new(base: PathBuf) -> Result<Self> {
        fs::create_dir_all(base.join("tools"))?;
        fs::create_dir_all(base.join("packs"))?;
        fs::create_dir_all(base.join("extensions"))?;
        fs::create_dir_all(base.join(".staging"))?;
        Ok(Self { root: base })
    }

    /// `<app-data>/plugins` — same root as the database/runtime
    /// (`bootstrap::resolve_app_data_dir`): repo `data/` in dev,
    /// OS app-data dir in packaged builds.
    pub fn default_base() -> PathBuf {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        crate::bootstrap::resolve_app_data_dir(&cwd).join("plugins")
    }

    pub fn global() -> &'static PluginManager {
        GLOBAL.get_or_init(|| {
            PluginManager::new(PluginManager::default_base())
                .expect("plugin_manager init failed")
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn tools_dir(&self) -> PathBuf {
        self.root.join("tools")
    }

    pub(crate) fn packs_dir(&self) -> PathBuf {
        self.root.join("packs")
    }

    pub(crate) fn staging_dir(&self) -> PathBuf {
        self.root.join(".staging")
    }

    pub(crate) fn catalog_path(&self) -> PathBuf {
        self.root.join("catalog.json")
    }

    /// Sweep staging dirs older than 1 hour (called at startup).
    pub fn cleanup_staging(&self) {
        let staging = self.staging_dir();
        let read = match fs::read_dir(&staging) {
            Ok(r) => r,
            Err(_) => return,
        };
        let cutoff = std::time::SystemTime::now()
            .checked_sub(std::time::Duration::from_secs(3600))
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        for item in read.flatten() {
            if let Ok(meta) = item.metadata() {
                if meta.modified().map(|t| t < cutoff).unwrap_or(false) {
                    let _ = fs::remove_dir_all(item.path());
                }
            }
        }
    }
}

// ------------------------------------------------------------------
// Source loading (directory or .zip -> relative file list)
// ------------------------------------------------------------------

/// Normalize a zip entry name: forward slashes, no `..`, no absolute
/// paths, no drive prefixes, no NUL. Returns None for unsafe names.
pub(crate) fn sanitize_zip_name(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.is_empty() || name.contains('\0') {
        return None;
    }
    if name.starts_with('/') || name.starts_with("~") {
        return None;
    }
    // Windows drive prefix ("C:/...") or UNC ("//...").
    if name.len() >= 2 && name.as_bytes()[1] == b':' {
        return None;
    }
    let mut out = String::with_capacity(name.len());
    for comp in Path::new(&name).components() {
        match comp {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s.is_empty() || s == "." {
                    continue;
                }
                if !out.is_empty() {
                    out.push('/');
                }
                out.push_str(&s);
            }
            _ => return None,
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Sanitize a relative path coming from a manifest/archive listing.
pub(crate) fn sanitize_rel_path(rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\0') {
        return None;
    }
    // Reject drive-letter paths ("C:/x", "c:x") — on Unix they would
    // otherwise parse as ordinary relative components.
    let b = rel.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in Path::new(&rel).components() {
        match comp {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Recursively copy `src` into `dest` (dest is created). Skips hidden
/// entries (dotfiles/dot-dirs) — they never belong in a plugin package.
pub(crate) fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for item in fs::read_dir(src)? {
        let item = item?;
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let p = item.path();
        let target = dest.join(&name);
        let ft = item.file_type()?;
        if ft.is_dir() {
            copy_tree(&p, &target)?;
        } else if ft.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Move `path` aside into `.trash/<name>-<timestamp>` instead of deleting.
pub(crate) fn move_to_trash(mgr: &PluginManager, path: &Path) -> Result<()> {
    let trash = mgr.root().join(".trash");
    fs::create_dir_all(&trash)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".to_string());
    let dest = trash.join(format!(
        "{}-{}",
        name,
        chrono::Utc::now().format("%Y%m%d%H%M%S")
    ));
    fs::rename(path, &dest).with_context(|| format!("Cannot move {:?} to trash", path))
}

/// Load a plugin source (directory or zip file) into a flat list of
/// (normalized relative path, bytes). Applies the same size limits as
/// skill imports.
pub(crate) fn load_source_files(path: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let p = PathBuf::from(path);
    if p.is_dir() {
        let mut files = Vec::new();
        let mut total = 0u64;
        let mut count = 0usize;
        let mut stack = vec![(p.clone(), String::new())];
        while let Some((dir, prefix)) = stack.pop() {
            let read = fs::read_dir(&dir)
                .with_context(|| format!("Cannot read {:?}", dir))?;
            for item in read.flatten() {
                let name = item.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let rel = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", prefix, name)
                };
                let ip = item.path();
                if let Ok(ft) = item.file_type() {
                    if ft.is_dir() {
                        stack.push((ip, rel));
                    } else if ft.is_file() {
                        count += 1;
                        if count > MAX_IMPORT_FILES {
                            bail!("Source has too many files");
                        }
                        let size = item.metadata().map(|m| m.len()).unwrap_or(0);
                        if size > MAX_IMPORT_FILE_BYTES {
                            bail!("File too large: {}", rel);
                        }
                        total += size;
                        if total > MAX_IMPORT_TOTAL_BYTES {
                            bail!("Source contents exceed size limit");
                        }
                        if let Ok(bytes) = fs::read(&ip) {
                            files.push((rel, bytes));
                        }
                    }
                }
            }
        }
        if files.is_empty() {
            bail!("No files found in {}", path);
        }
        return Ok(files);
    }

    if !p.is_file() {
        bail!("Not a file or directory: {}", path);
    }
    let bytes = fs::read(&p).with_context(|| format!("Cannot read {}", path))?;
    if bytes.len() as u64 > MAX_IMPORT_TOTAL_BYTES {
        bail!("Archive too large ({} bytes)", bytes.len());
    }
    // ZIP magic "PK\x03\x04" — anything else is rejected.
    if bytes.len() < 4 || &bytes[0..4] != b"PK\x03\x04" {
        bail!("Unsupported plugin source — expected a folder or .zip archive");
    }
    let cursor = Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).context("Not a valid ZIP archive")?;
    if zip.len() > MAX_ZIP_ENTRIES {
        bail!("Archive has too many entries ({})", zip.len());
    }
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = match entry.name() {
            Ok(n) => n.to_string(),
            Err(_) => continue,
        };
        if name.ends_with('/') || name.starts_with("__MACOSX/") {
            continue;
        }
        let rel = match sanitize_zip_name(&name) {
            Some(r) => r,
            None => continue,
        };
        if entry.size() > MAX_IMPORT_FILE_BYTES {
            bail!("File too large in archive: {}", name);
        }
        total += entry.size();
        if total > MAX_IMPORT_TOTAL_BYTES {
            bail!("Archive contents exceed size limit");
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf)?;
        files.push((rel, buf));
    }
    if files.is_empty() {
        bail!("Archive is empty");
    }
    Ok(files)
}

/// Write staged source files under `staging/<token>/src/` and return the
/// staging root. Used by preview→install flows.
pub(crate) fn stage_files(token: &str, files: &[(String, Vec<u8>)]) -> Result<PathBuf> {
    let src = PluginManager::global().staging_dir().join(token).join("src");
    fs::create_dir_all(&src)?;
    for (rel, bytes) in files {
        if let Some(safe) = sanitize_rel_path(rel) {
            let dest = src.join(&safe);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dest, bytes)?;
        }
    }
    Ok(src)
}

/// Turn a display name or directory name into a snake_case plugin id.
/// Returns None when nothing usable remains.
pub(crate) fn slugify_tool_id(name: &str) -> Option<String> {
    let mut out = String::new();
    let mut last_underscore = true; // trim leading separators
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.len() < 2 || out.len() > 48 || !out.chars().next().unwrap().is_ascii_alphabetic() {
        return None;
    }
    Some(out)
}

/// Pack ids allow dashes (they are not model-facing tool names).
pub(crate) fn slugify_pack_id(name: &str) -> Option<String> {
    let mut out = String::new();
    let mut last_dash = true;
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() < 2 || out.len() > 64 || !out.chars().next().unwrap().is_ascii_alphabetic() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_id_validation() {
        assert!(tools::valid_tool_id("my_tool"));
        assert!(tools::valid_tool_id("a1"));
        assert!(!tools::valid_tool_id("MyTool"));
        assert!(!tools::valid_tool_id("my-tool"));
        assert!(!tools::valid_tool_id("1tool"));
        assert!(!tools::valid_tool_id("a"));
        assert!(!tools::valid_tool_id(""));
        assert!(!tools::valid_tool_id("tool;rm -rf"));
    }

    #[test]
    fn slugify_tool_ids() {
        assert_eq!(slugify_tool_id("My Cool Tool!").as_deref(), Some("my_cool_tool"));
        assert_eq!(slugify_tool_id("already_snake").as_deref(), Some("already_snake"));
        assert_eq!(slugify_tool_id("--weird--").as_deref(), Some("weird"));
        assert_eq!(slugify_tool_id("9lives").as_deref(), None);
        assert_eq!(slugify_tool_id("").as_deref(), None);
        assert_eq!(slugify_pack_id("My Pack").as_deref(), Some("my-pack"));
    }

    #[test]
    fn zip_name_sanitization() {
        assert_eq!(sanitize_zip_name("dir/file.txt").as_deref(), Some("dir/file.txt"));
        assert_eq!(sanitize_zip_name("..\\evil.txt"), None);
        assert_eq!(sanitize_zip_name("/abs/path"), None);
        assert_eq!(sanitize_zip_name("C:/win/path"), None);
        assert_eq!(sanitize_zip_name("a//b/./c.txt").as_deref(), Some("a/b/c.txt"));
        assert_eq!(
            sanitize_rel_path("sub/dir/f.py")
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/"),
            "sub/dir/f.py"
        );
        assert!(sanitize_rel_path("../escape").is_none());
        assert!(sanitize_rel_path("C:/x").is_none());
    }

    #[test]
    fn load_source_files_from_dir() {
        let dir = std::env::temp_dir().join(format!("plug_src_{}", uuid::Uuid::new_v4()));
        let tool = dir.join("my_tool");
        fs::create_dir_all(tool.join("scripts")).unwrap();
        fs::write(tool.join("tool.json"), "{}").unwrap();
        fs::write(tool.join("scripts").join("run.py"), "print(1)").unwrap();
        fs::write(dir.join(".hidden"), "x").unwrap();

        let files = load_source_files(dir.to_str().unwrap()).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert!(names.contains(&"my_tool/tool.json"));
        assert!(names.contains(&"my_tool/scripts/run.py"));
        assert!(!names.iter().any(|n| n.contains("hidden")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_source_files_rejects_non_zip() {
        let f = std::env::temp_dir().join(format!("plug_bad_{}.txt", uuid::Uuid::new_v4()));
        fs::write(&f, "not a zip").unwrap();
        assert!(load_source_files(f.to_str().unwrap()).is_err());
        let _ = fs::remove_file(&f);
    }

    /// The shipped REA pack must keep previewing cleanly: one skill +
    /// one MCP connector, no errors. Skipped when release content is
    /// absent (e.g. running tests outside the repo checkout).
    #[test]
    fn rea_pack_previews() {
        let zip = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../release/content/mcps/rea-pack.zip");
        let zip = match zip.canonicalize() {
            Ok(z) => z,
            Err(_) => return,
        };
        let preview = packs::preview_pack_source(zip.to_str().unwrap()).unwrap();
        let _ = fs::remove_dir_all(
            PluginManager::global().staging_dir().join(&preview.token),
        );
        assert_eq!(preview.skills, vec!["rea".to_string()]);
        assert_eq!(preview.mcp, vec!["rea".to_string()]);
        assert!(preview.errors.is_empty(), "{:?}", preview.errors);
    }
}


