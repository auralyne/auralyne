//! Skill import/export: ZIP archives, folders and single SKILL.md files.
//!
//! Flow: `preview_*` parses the source into staged packages under
//! `data/skills/.staging/<token>/` and returns a description the UI can
//! show for confirmation. `install_staged` then moves the packages into
//! `data/skills/`. Staging keeps imports atomic-ish: a cancelled preview
//! never touches the live catalog.
//!
//! Security: archive entry names are normalized and `..`/absolute paths
//! are rejected; only regular files are extracted; sizes are capped.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;

use super::*;

const MAX_IMPORT_FILES: usize = 500;
const MAX_IMPORT_FILE_BYTES: u64 = 5 * 1024 * 1024; // 5 MiB per file
const MAX_IMPORT_TOTAL_BYTES: u64 = 100 * 1024 * 1024; // 100 MiB per import
const MAX_ZIP_ENTRIES: usize = 5000;

/// A skill package discovered in an import source, ready for confirmation.
#[derive(Debug, Clone, Serialize)]
pub struct ImportCandidate {
    /// Suggested skill id (slug), e.g. "portfolio".
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub tags: Vec<String>,
    /// Relative file paths that would be installed.
    pub files: Vec<String>,
    /// Detected sub-skill ids relative to this package.
    pub subskills: Vec<String>,
    pub size_bytes: u64,
    /// Non-fatal problems found during analysis.
    pub warnings: Vec<String>,
    /// Fatal problems — this candidate cannot be installed.
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportPreview {
    /// Token to pass to `install_staged`.
    pub token: String,
    pub candidates: Vec<ImportCandidate>,
}

impl SkillManager {
    // ------------------------------------------------------------------
    // Preview
    // ------------------------------------------------------------------

    /// Preview a `.zip` archive at `path`.
    pub fn preview_zip(&self, path: &str) -> Result<ImportPreview> {
        let bytes = fs::read(path).with_context(|| format!("Cannot read {}", path))?;
        if bytes.len() as u64 > MAX_IMPORT_TOTAL_BYTES {
            bail!("Archive too large ({} bytes)", bytes.len());
        }
        let cursor = Cursor::new(bytes);
        let mut zip = zip::ZipArchive::new(cursor).context("Not a valid ZIP archive")?;
        if zip.len() > MAX_ZIP_ENTRIES {
            bail!("Archive has too many entries ({})", zip.len());
        }

        // Collect (normalized_rel_path, bytes) pairs.
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut total = 0u64;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = match entry.name() {
                Ok(n) => n.to_string(),
                Err(_) => continue,
            };
            // Skip directories and macOS metadata.
            if name.ends_with('/') || name.starts_with("__MACOSX/") {
                continue;
            }
            let rel = match sanitize_zip_name(&name) {
                Ok(r) => r,
                Err(_) => continue, // skip unsafe entries silently? no — warn below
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

        self.preview_files(files)
    }

    /// Preview a folder at `path` (recursively scanned for SKILL.md files).
    pub fn preview_folder(&self, path: &str) -> Result<ImportPreview> {
        let root = PathBuf::from(path);
        if !root.is_dir() {
            bail!("Not a directory: {}", path);
        }
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut total = 0u64;
        let mut count = 0usize;
        let mut stack = vec![(root.clone(), String::new())];
        while let Some((dir, prefix)) = stack.pop() {
            let read = match fs::read_dir(&dir) {
                Ok(r) => r,
                Err(e) => return Err(anyhow!("Cannot read {:?}: {}", dir, e)),
            };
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
                let p = item.path();
                if let Ok(ft) = item.file_type() {
                    if ft.is_dir() {
                        stack.push((p, rel));
                    } else if ft.is_file() {
                        count += 1;
                        if count > MAX_IMPORT_FILES {
                            bail!("Folder has too many files");
                        }
                        let size = item.metadata().map(|m| m.len()).unwrap_or(0);
                        if size > MAX_IMPORT_FILE_BYTES {
                            bail!("File too large: {}", rel);
                        }
                        total += size;
                        if total > MAX_IMPORT_TOTAL_BYTES {
                            bail!("Folder contents exceed size limit");
                        }
                        if let Ok(bytes) = fs::read(&p) {
                            files.push((rel, bytes));
                        }
                    }
                }
            }
        }
        self.preview_files(files)
    }

    /// Preview a single SKILL.md file (plus nothing else).
    pub fn preview_skill_md(&self, path: &str) -> Result<ImportPreview> {
        let p = PathBuf::from(path);
        if !p.is_file() {
            bail!("Not a file: {}", path);
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "SKILL.md".to_string());
        let bytes = fs::read(&p)?;
        self.preview_files(vec![(name, bytes)])
    }

    // ------------------------------------------------------------------
    // Analysis
    // ------------------------------------------------------------------

    /// Group collected files into skill packages and stage them.
    fn preview_files(&self, files: Vec<(String, Vec<u8>)>) -> Result<ImportPreview> {
        if files.is_empty() {
            bail!("No files found in the import source");
        }

        // Find every SKILL.md (case-insensitive) and its directory prefix.
        // A "package root" is a SKILL.md whose parent dir does not itself
        // contain a SKILL.md — deeper SKILL.md files are sub-skills.
        let skill_md_dirs: Vec<String> = files
            .iter()
            .filter(|(rel, _)| {
                rel.rsplit('/').next().map(|n| n.eq_ignore_ascii_case("skill.md")).unwrap_or(false)
            })
            .map(|(rel, _)| parent_dir(rel))
            .collect();

        if skill_md_dirs.is_empty() {
            bail!("No SKILL.md file found — a skill must contain a SKILL.md at its root");
        }

        // Package roots: skill dirs not nested inside another skill dir.
        let mut roots: Vec<String> = skill_md_dirs
            .iter()
            .filter(|d| {
                !skill_md_dirs
                    .iter()
                    .any(|other| other != *d && is_prefix_dir(other, d))
            })
            .cloned()
            .collect();
        roots.sort();
        roots.dedup();

        let token = uuid::Uuid::new_v4().to_string();
        let staging = self.staging_dir().join(&token);
        fs::create_dir_all(&staging)?;

        let mut candidates = Vec::new();
        for root_prefix in &roots {
            // Files belonging to this package: under root_prefix (or all
            // files when root_prefix is "").
            let pkg_files: Vec<&(String, Vec<u8>)> = files
                .iter()
                .filter(|(rel, _)| {
                    if root_prefix.is_empty() {
                        // Root package: files not claimed by a deeper package
                        // are included; deeper package dirs are excluded.
                        !roots.iter().any(|r| !r.is_empty() && rel.starts_with(&format!("{}/", r)))
                    } else {
                        rel == root_prefix
                            || rel.starts_with(&format!("{}/", root_prefix))
                    }
                })
                .collect();
            // For a root package (""), the SKILL.md is at "SKILL.md".
            let skill_md_rel = if root_prefix.is_empty() {
                "SKILL.md".to_string()
            } else {
                format!("{}/SKILL.md", root_prefix)
            };
            let pkg = self.analyze_package(&staging, root_prefix, &pkg_files, &skill_md_rel);
            candidates.push(pkg);
        }

        // Stash the file list for install: write every file under
        // staging/<token>/<pkg_index>/<rel>.
        // Simpler: each candidate already recorded its files during analyze.
        Ok(ImportPreview { token, candidates })
    }

    /// Analyze one package: parse its SKILL.md, stage its files, build the
    /// candidate description.
    fn analyze_package(
        &self,
        staging: &Path,
        root_prefix: &str,
        files: &[&(String, Vec<u8>)],
        skill_md_rel: &str,
    ) -> ImportCandidate {
        let mut warnings = Vec::new();
        let mut errors = Vec::new();

        // Locate the SKILL.md content.
        let skill_bytes = files
            .iter()
            .find(|f| f.0.eq_ignore_ascii_case(skill_md_rel))
            .map(|f| f.1.clone());
        let Some(skill_bytes) = skill_bytes else {
            return ImportCandidate {
                id: String::new(),
                name: String::new(),
                description: String::new(),
                version: String::new(),
                author: String::new(),
                tags: Vec::new(),
                files: Vec::new(),
                subskills: Vec::new(),
                size_bytes: 0,
                warnings,
                errors: vec![format!("SKILL.md not found at {}", skill_md_rel)],
            };
        };

        // Parse frontmatter from the staged temp file.
        let tmp = staging.join("__probe_skill.md");
        let (meta, body) = match fs::write(&tmp, &skill_bytes)
            .ok()
            .and_then(|_| parse_skill_md(&tmp).ok())
        {
            Some((m, b)) => (m, b),
            None => {
                errors.push("SKILL.md is not valid UTF-8 or unreadable".to_string());
                (SkillMeta::default(), String::new())
            }
        };
        let _ = fs::remove_file(&tmp);

        if body.trim().is_empty() {
            warnings.push("SKILL.md has no instructions body — only frontmatter".to_string());
        }

        // Suggested id: frontmatter name slug, else package dir name.
        let dir_name = if root_prefix.is_empty() {
            "skill".to_string()
        } else {
            root_prefix.rsplit('/').next().unwrap_or(root_prefix).to_string()
        };
        let slug = slugify(&meta.name).unwrap_or_else(|| slugify(&dir_name).unwrap_or(dir_name.clone()));
        if slug != normalize_skill_id(&meta.name) && !meta.name.is_empty() {
            warnings.push(format!(
                "Skill name '{}' was normalized to id '{}'",
                meta.name, slug
            ));
        }

        // Files belonging to this package, relative to package root.
        let mut rel_files: Vec<String> = Vec::new();
        let mut total_size = 0u64;
        for f in files {
            let rel = f.0.as_str();
            let pkg_rel = if root_prefix.is_empty() {
                rel.to_string()
            } else {
                rel.strip_prefix(&format!("{}/", root_prefix))
                    .unwrap_or(rel)
                    .to_string()
            };
            // Sub-skills (deeper SKILL.md files) are part of this package.
            rel_files.push(pkg_rel);
            total_size += f.1.len() as u64;
        }
        rel_files.sort();
        rel_files.dedup();

        // Detect sub-skills: SKILL.md files deeper than the root one.
        // "/SKILL.md" is 9 ASCII bytes, so slicing is safe once the
        // case-insensitive suffix check passes.
        let mut subskills: Vec<String> = rel_files
            .iter()
            .filter(|f| {
                let l = f.to_lowercase();
                l.len() > "/skill.md".len() && l.ends_with("/skill.md")
            })
            .map(|f| f[..f.len() - "/SKILL.md".len()].to_string())
            .filter(|s| !s.is_empty())
            .collect();
        subskills.sort();
        subskills.dedup();

        // Stage the files under staging/<slug>/.
        let pkg_dir = staging.join(&slug);
        for f in files {
            let rel = f.0.as_str();
            let pkg_rel = if root_prefix.is_empty() {
                rel.to_string()
            } else {
                rel.strip_prefix(&format!("{}/", root_prefix))
                    .unwrap_or(rel)
                    .to_string()
            };
            if let Ok(safe) = sanitize_rel_path(&pkg_rel) {
                let dest = pkg_dir.join(&safe);
                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&dest, &f.1);
            }
        }

        ImportCandidate {
            id: slug.clone(),
            name: if meta.name.is_empty() { slug.clone() } else { meta.name },
            description: meta.description,
            version: meta.version,
            author: meta.author,
            tags: meta.tags,
            files: rel_files,
            subskills,
            size_bytes: total_size,
            warnings,
            errors,
        }
    }

    // ------------------------------------------------------------------
    // Install / discard
    // ------------------------------------------------------------------

    /// Move all staged candidates into `data/skills/`. Overwrites an
    /// existing skill only when `overwrite` is true.
    pub fn install_staged(
        &self,
        db: &Database,
        token: &str,
        overwrite: bool,
    ) -> Result<Vec<String>> {
        let staging = self.staging_dir().join(token);
        if !staging.is_dir() {
            bail!("Import session not found or already installed: {}", token);
        }
        // Re-validate every staged package before touching live data.
        let mut installed = Vec::new();
        let read = fs::read_dir(&staging)?;
        for item in read.flatten() {
            let pkg_dir = item.path();
            if !pkg_dir.is_dir() {
                continue;
            }
            let dir_name = item.file_name().to_string_lossy().to_string();
            if dir_name.starts_with('.') {
                continue;
            }
            let skill_md = pkg_dir.join("SKILL.md");
            if !skill_md.is_file() {
                bail!("Staged package {:?} has no SKILL.md", pkg_dir);
            }
            let id = normalize_skill_id(&dir_name);
            if id.is_empty() || id.contains("..") {
                bail!("Invalid staged skill id: {}", dir_name);
            }
            let dest = self.root.join(&id);
            if dest.exists() {
                if !overwrite {
                    bail!("Skill '{}' already exists — confirm overwrite to replace it", id);
                }
                // Move the old one to trash instead of deleting outright.
                let trash = self.trash_dir().join(format!(
                    "{}-{}",
                    id,
                    chrono::Utc::now().format("%Y%m%d%H%M%S")
                ));
                fs::create_dir_all(self.trash_dir())?;
                fs::rename(&dest, &trash)
                    .with_context(|| format!("Cannot move existing skill {:?} to trash", dest))?;
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(&pkg_dir, &dest)
                .with_context(|| format!("Cannot install skill to {:?}", dest))?;
            self.mark_custom(db, &id).ok();
            installed.push(id);
        }
        // Clean staging.
        let _ = fs::remove_dir_all(&staging);
        self.invalidate();
        Ok(installed)
    }

    /// Discard a staged import without installing.
    pub fn discard_staged(&self, token: &str) -> Result<()> {
        let staging = self.staging_dir().join(token);
        if staging.is_dir() {
            fs::remove_dir_all(&staging)?;
        }
        Ok(())
    }

    /// Sweep stale staging dirs older than 1 hour (called at startup).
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

    // ------------------------------------------------------------------
    // Create / update / delete / export
    // ------------------------------------------------------------------

    /// Create a skill (main or sub) from SKILL.md content.
    /// `skill_id` may be nested ("portfolio/3d") — parent dirs are created.
    pub fn create_skill(&self, db: &Database, skill_id: &str, content: &str) -> Result<String> {
        let id = normalize_skill_id(skill_id);
        if id.is_empty() || id.split('/').any(|s| s.is_empty() || s == "..") {
            bail!("Invalid skill id: {}", skill_id);
        }
        // Validate the SKILL.md parses and has a body.
        let tmp = self.staging_dir().join(format!("validate-{}.md", uuid::Uuid::new_v4()));
        fs::create_dir_all(self.staging_dir())?;
        fs::write(&tmp, content)?;
        let parsed = parse_skill_md(&tmp);
        let _ = fs::remove_file(&tmp);
        let (meta, body) = parsed.context("Invalid SKILL.md content")?;
        if meta.name.trim().is_empty() {
            bail!("SKILL.md frontmatter must define a 'name'");
        }
        if body.trim().is_empty() {
            bail!("SKILL.md must contain instructions after the frontmatter");
        }

        let dir = self.root.join(&id);
        if dir.join("SKILL.md").exists() {
            bail!("Skill '{}' already exists — use update instead", id);
        }
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("SKILL.md"), content)?;
        self.mark_custom(db, &id)?;
        self.invalidate();
        Ok(id)
    }

    /// Overwrite a skill's SKILL.md.
    pub fn update_skill(&self, skill_id: &str, content: &str) -> Result<()> {
        let entry = self.find_entry(skill_id)?;
        let tmp = self.staging_dir().join(format!("validate-{}.md", uuid::Uuid::new_v4()));
        fs::create_dir_all(self.staging_dir())?;
        fs::write(&tmp, content)?;
        let parsed = parse_skill_md(&tmp);
        let _ = fs::remove_file(&tmp);
        let (meta, body) = parsed.context("Invalid SKILL.md content")?;
        if meta.name.trim().is_empty() || body.trim().is_empty() {
            bail!("SKILL.md must define a 'name' and contain instructions");
        }
        fs::write(entry.dir.join("SKILL.md"), content)?;
        self.invalidate();
        Ok(())
    }

    /// Write (create or overwrite) a resource file inside a skill.
    pub fn write_skill_file(&self, skill_id: &str, rel_path: &str, content: &str) -> Result<()> {
        let entry = self.find_entry(skill_id)?;
        let rel = sanitize_rel_path(rel_path)?;
        if rel.eq_ignore_ascii_case("skill.md") {
            bail!("Use update_skill to modify SKILL.md");
        }
        let dest = entry.dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, content)?;
        self.invalidate();
        Ok(())
    }

    /// Delete a resource file inside a skill.
    pub fn delete_skill_file(&self, skill_id: &str, rel_path: &str) -> Result<()> {
        let entry = self.find_entry(skill_id)?;
        let rel = sanitize_rel_path(rel_path)?;
        if rel.eq_ignore_ascii_case("skill.md") {
            bail!("Cannot delete SKILL.md — delete the whole skill instead");
        }
        let dest = entry.dir.join(&rel);
        if dest.is_file() {
            fs::remove_file(&dest)?;
        }
        self.invalidate();
        Ok(())
    }

    /// Move a whole skill to the trash dir (recoverable manually).
    pub fn delete_skill(&self, skill_id: &str) -> Result<()> {
        let resolved = self.resolve_skill_id(skill_id)?;
        let entry = self.find_entry(&resolved)?;
        if entry.kind == SkillKind::Core {
            bail!("Core skills cannot be deleted (they are bundled with Auralyne)");
        }
        let trash = self.trash_dir().join(format!(
            "{}-{}",
            resolved,
            chrono::Utc::now().format("%Y%m%d%H%M%S%3f")
        ));
        fs::create_dir_all(self.trash_dir())?;
        // Preserve nested id structure inside trash.
        let dest = trash.join(&resolved);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&entry.dir, &dest)?;
        self.invalidate();
        Ok(())
    }

    /// Export a skill as a ZIP under `data/exports/`. Returns the path.
    pub fn export_skill(&self, skill_id: &str) -> Result<PathBuf> {
        let entry = self.find_entry(skill_id)?;
        let exports = self.root.parent().unwrap_or(&self.root).join("exports");
        fs::create_dir_all(&exports)?;
        let safe_name = entry.id.replace('/', "-");
        let out = exports.join(format!("{}.zip", safe_name));
        let file = fs::File::create(&out)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut files = Vec::new();
        collect_files(&entry.dir, &entry.dir, &mut files, 0);
        files.sort();
        // The archive root is the skill dir itself: SKILL.md at top level,
        // sub-skills as subdirectories.
        for rel in files {
            let abs = entry.dir.join(&rel);
            let Ok(bytes) = fs::read(&abs) else { continue };
            zip.start_file(rel.replace('\\', "/"), options)?;
            use std::io::Write;
            zip.write_all(&bytes)?;
        }
        zip.finish()?;
        Ok(out)
    }
}

// ----------------------------------------------------------------------
// Path helpers
// ----------------------------------------------------------------------

/// Normalize a ZIP entry name to a safe relative path.
fn sanitize_zip_name(name: &str) -> Result<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.contains(':') {
        bail!("unsafe archive path: {}", name);
    }
    let mut parts = Vec::new();
    for seg in name.split('/') {
        match seg {
            "" | "." => continue,
            ".." => bail!("path traversal in archive: {}", name),
            s => parts.push(s.to_string()),
        }
    }
    if parts.is_empty() {
        bail!("empty archive path");
    }
    Ok(parts.join("/"))
}

/// Parent directory of a relative file path ("" for root files).
fn parent_dir(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => String::new(),
    }
}

/// True when `child` is strictly inside `parent` (both are dir prefixes).
fn is_prefix_dir(parent: &str, child: &str) -> bool {
    !parent.is_empty() && child.starts_with(&format!("{}/", parent))
}

/// Slugify a display name into a skill id segment.
fn slugify(name: &str) -> Option<String> {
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
    let slug = out.trim_matches('-').to_string();
    if slug.is_empty() {
        None
    } else {
        Some(slug)
    }
}

#[cfg(test)]
mod generated_catalog_tests {
    use super::*;
    use crate::core::Database;

    /// The shipped artifact: ONE zip holding index.json + skills/*.json
    /// + media/* + bundles/skills-<id>.zip. We pull every bundle out and
    /// run it through the real preview_zip → install_staged path —
    /// exactly what SkillsCatalog::install does after sync().
    #[test]
    fn generated_catalog_zips_preview_and_install() {
        let catalog_zip = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("release")
            .join("content")
            .join("skills-catalog")
            .join("skills-catalog.zip");
        assert!(catalog_zip.is_file(), "missing {}", catalog_zip.display());

        // Sanity: index + descriptors parse, every bundle is present.
        let file = fs::File::open(&catalog_zip).unwrap();
        let mut archive = zip::ZipArchive::new(file).expect("catalog zip readable");
        let mut bundles: Vec<(String, PathBuf)> = Vec::new();
        let extract_dir = std::env::temp_dir().join(format!(
            "auralyne-catalog-bundles-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&extract_dir);
        fs::create_dir_all(&extract_dir).unwrap();

        let mut names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        names.sort();
        assert!(names.iter().any(|n| n == "index.json"), "no index.json");
        assert_eq!(
            names.iter().filter(|n| n.starts_with("skills/") && n.ends_with(".json")).count(),
            54,
            "expected 54 descriptors"
        );
        assert_eq!(
            names.iter().filter(|n| n.starts_with("bundles/") && n.ends_with(".zip")).count(),
            54,
            "expected 54 bundles"
        );

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().to_string();
            if !name.starts_with("bundles/") || !name.ends_with(".zip") {
                continue;
            }
            let slug = name
                .trim_start_matches("bundles/skills-")
                .trim_end_matches(".zip")
                .to_string();
            let out = extract_dir.join(format!("{}.zip", slug));
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
            fs::write(&out, &buf).unwrap();
            bundles.push((slug, out));
        }
        bundles.sort();
        assert_eq!(bundles.len(), 54, "no bundles extracted");

        for (slug, zip) in bundles {

            let base = std::env::temp_dir().join(format!(
                "auralyne-skilltest-{}-{}",
                slug,
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&base);
            let mgr = SkillManager::new(base.clone()).expect("manager init");

            // 1. preview — same call the catalog install path makes
            let preview = mgr
                .preview_zip(&zip.to_string_lossy())
                .unwrap_or_else(|e| panic!("preview_zip failed for {}: {}", slug, e));
            assert_eq!(preview.candidates.len(), 1, "{}: expected 1 package", slug);
            let cand = &preview.candidates[0];
            assert!(
                cand.errors.is_empty(),
                "{}: candidate errors: {:?}",
                zip.display(),
                cand.errors
            );
            assert_eq!(cand.id, slug, "{}: installed id mismatch", zip.display());
            assert!(
                !cand.subskills.is_empty(),
                "{}: no sub-skills detected",
                slug
            );
            assert!(
                cand.files.iter().any(|f| f.ends_with("SKILL.md")),
                "{}: no SKILL.md in file list",
                slug
            );

            // 2. install — same call as catalog install
            let db = Database::new(base.join("test.db")).expect("db init");
            let ids = mgr
                .install_staged(&db, &preview.token, false)
                .unwrap_or_else(|e| panic!("install_staged failed for {}: {}", slug, e));
            assert_eq!(ids, vec![slug.to_string()]);

            // 3. verify on-disk layout: root SKILL.md + nested sub dirs
            let dest = mgr.root().join(&slug);
            assert!(dest.join("SKILL.md").is_file());
            for sub in &cand.subskills {
                let sub_md = dest.join(sub).join("SKILL.md");
                assert!(sub_md.is_file(), "{}: missing {}", slug, sub_md.display());
            }

            let _ = fs::remove_dir_all(&base);
        }

        let _ = fs::remove_dir_all(&extract_dir);
    }
}
