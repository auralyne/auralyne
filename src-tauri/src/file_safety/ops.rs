use super::*;

impl FileSafety {
    /// Write `content` to `root/rel` atomically.
    /// - If file exists: mandatory backup of the old content, hash check.
    /// - Atomic: temp file in same dir + rename.
    /// - Records history. Returns the op_id.
    pub fn write_file(
        &self,
        root: &str,
        rel: &str,
        content: &str,
        meta: &FileOpMeta,
        expected_hash: Option<&str>,
    ) -> Result<String> {
        let abs = Self::resolve_in_workspace(root, rel)?;
        let op_id = Self::new_op_id();
        let existed = abs.exists();
        let operation = if existed { "write" } else { "create" };

        // Read old content + verify external modification.
        let mut before_rel: Option<String> = None;
        if existed {
            if !abs.is_file() {
                bail!(
                    "Target is not a file: {} (resolved: {})",
                    rel,
                    abs.display()
                );
            }
            let old_bytes = fs::read(&abs)?;
            let old_hash = Self::hash_bytes(&old_bytes);
            if let Some(exp) = expected_hash {
                // Models may pass the hash with or without the "sha256:"
                // prefix; compare on the bare hex digest.
                let exp_hex = exp.strip_prefix("sha256:").unwrap_or(exp);
                if !exp_hex.eq_ignore_ascii_case(&old_hash) {
                    // Stale hash is a warning, not a blocker: the edit content
                    // itself was already verified by exact match upstream, and
                    // legitimate retries (e.g. after a previous edit in the
                    // same session) must not be rejected.
                    println!(
                        "[FileSafety] WARNING: {} changed since it was read (expected {}, current {}) - proceeding anyway",
                        rel, exp, old_hash
                    );
                }
            }
            let bp = self.snapshot(&op_id, "before", &old_bytes)?;
            before_rel = Some(bp.to_string_lossy().to_string());
        }

        // Snapshot new content for future diffs.
        let ap = self.snapshot(&op_id, "after", content.as_bytes())?;
        let after_rel = Some(ap.to_string_lossy().to_string());

        // Atomic write: temp file in the same directory, then rename.
        let parent = abs.parent().ok_or_else(|| anyhow!("No parent dir"))?;
        fs::create_dir_all(parent)?;
        let tmp = parent.join(format!(".auralyne_tmp_{}", op_id));
        let write_res = (|| -> Result<()> {
            fs::write(&tmp, content)?;
            // On Windows rename fails if target exists; remove target first is
            // NOT atomic-safe, so we rely on fs::rename which on Windows does
            // replace via MoveFileEx semantics in recent Rust versions.
            fs::rename(&tmp, &abs)?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            self.record_op(
                &op_id,
                meta,
                operation,
                rel,
                &abs.to_string_lossy(),
                "failed",
                before_rel.as_deref(),
                None,
                None,
                Some(&format!("write failed: {}", e)),
            )?;
            return Err(e.context("Atomic write failed"));
        }

        self.record_op(
            &op_id,
            meta,
            operation,
            rel,
            &abs.to_string_lossy(),
            "completed",
            before_rel.as_deref(),
            after_rel.as_deref(),
            None,
            None,
        )?;
        Ok(op_id)
    }

    /// Delete a file or directory — ALWAYS recoverable via the internal trash.
    /// Returns op_id. Permanent deletion is only possible via `purge_trash`
    /// which is exposed solely to user-initiated Tauri commands.
    pub fn delete_path(&self, root: &str, rel: &str, meta: &FileOpMeta) -> Result<String> {
        let abs = Self::resolve_in_workspace(root, rel)?;
        if !abs.exists() {
            bail!("Path does not exist: {}", rel);
        }
        let op_id = Self::new_op_id();
        let tdir = self.trash_dir(&op_id);
        let payload = tdir.join("payload");
        fs::create_dir_all(&tdir)?;

        // Move into trash (same volume → rename; cross-volume → copy+remove).
        let move_res: Result<()> = (|| {
            if fs::rename(&abs, &payload).is_ok() {
                return Ok(());
            }
            if abs.is_dir() {
                copy_dir_all(&abs, &payload)?;
                fs::remove_dir_all(&abs)?;
            } else {
                fs::copy(&abs, &payload)?;
                fs::remove_file(&abs)?;
            }
            Ok(())
        })();
        if let Err(e) = move_res {
            self.record_op(
                &op_id,
                meta,
                "delete",
                rel,
                &abs.to_string_lossy(),
                "failed",
                None,
                None,
                None,
                Some(&format!("trash move failed: {}", e)),
            )?;
            return Err(e.context("Failed to move path to trash"));
        }

        let is_dir = payload.is_dir();
        let size = dir_size(&payload);
        let meta_json = serde_json::json!({
            "original_abs": abs.to_string_lossy(),
            "rel_path": rel,
            "project_id": meta.project_id,
            "conversation_id": meta.conversation_id,
            "author": meta.author,
            "deleted_at": Self::now(),
            "is_dir": is_dir,
            "size_bytes": size,
        });
        fs::write(tdir.join("meta.json"), meta_json.to_string())?;

        self.record_op(
            &op_id,
            meta,
            "delete",
            rel,
            &abs.to_string_lossy(),
            "completed",
            None,
            None,
            Some(&tdir.to_string_lossy()),
            None,
        )?;
        Ok(op_id)
    }

    /// Create a directory inside the workspace.
    pub fn create_dir(&self, root: &str, rel: &str, meta: &FileOpMeta) -> Result<String> {
        let abs = Self::resolve_in_workspace(root, rel)?;
        if abs.exists() {
            if abs.is_dir() {
                bail!("Directory already exists: {}", rel);
            }
            bail!("A file already exists at: {}", rel);
        }
        let op_id = Self::new_op_id();
        if let Err(e) = fs::create_dir_all(&abs) {
            self.record_op(
                &op_id,
                meta,
                "mkdir",
                rel,
                &abs.to_string_lossy(),
                "failed",
                None,
                None,
                None,
                Some(&format!("mkdir failed: {}", e)),
            )?;
            return Err(e.into());
        }
        self.record_op(
            &op_id,
            meta,
            "mkdir",
            rel,
            &abs.to_string_lossy(),
            "completed",
            None,
            None,
            None,
            None,
        )?;
        Ok(op_id)
    }

    // ------------------------------------------------------------------
    // Restore / undo
    // ------------------------------------------------------------------

    /// Restore a trashed item to its original location.
    pub fn restore_trash(&self, op_id: &str) -> Result<()> {
        let tdir = self.trash_dir(op_id);
        let meta_path = tdir.join("meta.json");
        let payload = tdir.join("payload");
        if !payload.exists() {
            bail!("Trash item not found or already restored: {}", op_id);
        }
        let meta_raw =
            fs::read_to_string(&meta_path).map_err(|e| anyhow!("Trash metadata missing: {}", e))?;
        let meta: serde_json::Value = serde_json::from_str(&meta_raw)?;
        let original = meta["original_abs"].as_str().unwrap_or("");
        if original.is_empty() {
            bail!("Trash item has no original path");
        }
        let dest = PathBuf::from(original);
        if dest.exists() {
            bail!("Original location is occupied: {}", original);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        (|| -> Result<()> {
            if fs::rename(&payload, &dest).is_ok() {
                return Ok(());
            }
            if payload.is_dir() {
                copy_dir_all(&payload, &dest)?;
                fs::remove_dir_all(&payload)?;
            } else {
                fs::copy(&payload, &dest)?;
                fs::remove_file(&payload)?;
            }
            Ok(())
        })()?;
        // Keep meta.json for audit but remove payload marker by renaming dir.
        let _ = fs::rename(
            &tdir,
            self.base.join("trash").join(format!("{}_restored", op_id)),
        );
        Ok(())
    }

    /// Permanently delete a trash item. USER-ONLY — never exposed to AI tools.
    pub fn purge_trash(&self, op_id: &str) -> Result<()> {
        let tdir = self.trash_dir(op_id);
        if !tdir.exists() {
            // Maybe already restored.
            let restored = self.base.join("trash").join(format!("{}_restored", op_id));
            if restored.exists() {
                fs::remove_dir_all(&restored)?;
                return Ok(());
            }
            bail!("Trash item not found: {}", op_id);
        }
        fs::remove_dir_all(&tdir)?;
        Ok(())
    }

    pub fn list_trash(&self) -> Result<Vec<TrashItem>> {
        let trash = self.base.join("trash");
        let mut out = Vec::new();
        if !trash.exists() {
            return Ok(out);
        }
        for entry in fs::read_dir(&trash)? {
            let entry = entry?;
            let tdir = entry.path();
            if !tdir.is_dir()
                || tdir
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with("_restored")
            {
                continue;
            }
            let meta_path = tdir.join("meta.json");
            if let Ok(raw) = fs::read_to_string(&meta_path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let payload = tdir.join("payload");
                    out.push(TrashItem {
                        op_id: tdir.file_name().unwrap().to_string_lossy().to_string(),
                        rel_path: v["rel_path"].as_str().unwrap_or("").to_string(),
                        abs_path: payload.to_string_lossy().to_string(),
                        original_abs: v["original_abs"].as_str().unwrap_or("").to_string(),
                        project_id: v["project_id"].as_i64().unwrap_or(0),
                        conversation_id: v["conversation_id"].as_i64(),
                        author: v["author"].as_str().unwrap_or("unknown").to_string(),
                        deleted_at: v["deleted_at"].as_str().unwrap_or("").to_string(),
                        is_dir: v["is_dir"].as_bool().unwrap_or(false),
                        size_bytes: v["size_bytes"].as_u64().unwrap_or(0),
                    });
                }
            }
        }
        out.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
        Ok(out)
    }

    /// Undo a completed operation by restoring its before-snapshot / trash payload.
    pub fn undo_operation(&self, op_id: &str, meta: &FileOpMeta) -> Result<String> {
        let op = self.get_operation(op_id)?;
        if op.status != "completed" {
            bail!("Cannot undo a non-completed operation");
        }
        match op.operation.as_str() {
            "write" | "edit" => {
                // Restore before snapshot; if none (create), remove the file.
                if let Some(bp) = &op.before_path {
                    let data = fs::read(bp)?;
                    let tmp = PathBuf::from(&op.abs_path).with_extension("auralyne_undo_tmp");
                    fs::write(&tmp, &data)?;
                    fs::rename(&tmp, &op.abs_path)?;
                    self.record_op(
                        &Self::new_op_id(),
                        meta,
                        "undo",
                        &op.rel_path,
                        &op.abs_path,
                        "completed",
                        None,
                        None,
                        None,
                        Some(&format!("undo of {}", op_id)),
                    )?;
                } else {
                    // Operation created the file → remove it via trash.
                    if Path::new(&op.abs_path).exists() {
                        // Re-derive root from project root stored? We stored only
                        // abs path; delete_path needs root+rel. Use abs directly:
                        self.trash_absolute(
                            &PathBuf::from(&op.abs_path),
                            meta,
                            &op.rel_path,
                            Some(op_id),
                        )?;
                    }
                }
            }
            "create" => {
                // File was created → move it to trash.
                if Path::new(&op.abs_path).exists() {
                    self.trash_absolute(
                        &PathBuf::from(&op.abs_path),
                        meta,
                        &op.rel_path,
                        Some(op_id),
                    )?;
                }
            }
            "delete" => {
                if let Some(tp) = &op.trash_path {
                    self.restore_trash(op_id)?;
                    let _ = tp;
                }
            }
            "mkdir" => {
                let p = PathBuf::from(&op.abs_path);
                if p.is_dir() {
                    // Only remove if empty.
                    if fs::read_dir(&p)?.next().is_none() {
                        fs::remove_dir(&p)?;
                    } else {
                        bail!("Directory is not empty; cannot undo mkdir");
                    }
                }
                self.record_op(
                    &Self::new_op_id(),
                    meta,
                    "undo",
                    &op.rel_path,
                    &op.abs_path,
                    "completed",
                    None,
                    None,
                    None,
                    Some(&format!("undo of {}", op_id)),
                )?;
            }
            other => bail!("Cannot undo operation type: {}", other),
        }
        Ok(format!("Undone: {}", op.rel_path))
    }

    /// Move an absolute path into the trash (used by undo-of-create).
    pub(crate) fn trash_absolute(
        &self,
        abs: &Path,
        meta: &FileOpMeta,
        rel: &str,
        undo_of: Option<&str>,
    ) -> Result<String> {
        let op_id = Self::new_op_id();
        let tdir = self.trash_dir(&op_id);
        let payload = tdir.join("payload");
        fs::create_dir_all(&tdir)?;
        (|| -> Result<()> {
            if fs::rename(abs, &payload).is_ok() {
                return Ok(());
            }
            if abs.is_dir() {
                copy_dir_all(abs, &payload)?;
                fs::remove_dir_all(abs)?;
            } else {
                fs::copy(abs, &payload)?;
                fs::remove_file(abs)?;
            }
            Ok(())
        })()?;
        let meta_json = serde_json::json!({
            "original_abs": abs.to_string_lossy(),
            "rel_path": rel,
            "project_id": meta.project_id,
            "conversation_id": meta.conversation_id,
            "author": meta.author,
            "deleted_at": Self::now(),
            "is_dir": payload.is_dir(),
            "size_bytes": dir_size(&payload),
            "undo_of": undo_of,
        });
        fs::write(tdir.join("meta.json"), meta_json.to_string())?;
        self.record_op(
            &op_id,
            meta,
            "delete",
            rel,
            &abs.to_string_lossy(),
            "completed",
            None,
            None,
            Some(&tdir.to_string_lossy()),
            undo_of.map(|u| format!("undo of {}", u)).as_deref(),
        )?;
        Ok(op_id)
    }

    /// Get a diff for an operation (before snapshot vs after snapshot, or
    /// trash payload vs nothing for deletes).
    pub fn get_diff(&self, op_id: &str) -> Result<FileDiff> {
        let op = self.get_operation(op_id)?;
        let mut lines = Vec::new();
        let mut truncated = false;
        match op.operation.as_str() {
            "write" | "edit" | "undo" => {
                let old = op
                    .before_path
                    .as_ref()
                    .and_then(|p| fs::read_to_string(p).ok())
                    .unwrap_or_default();
                let new = op
                    .after_path
                    .as_ref()
                    .and_then(|p| fs::read_to_string(p).ok())
                    .or_else(|| fs::read_to_string(&op.abs_path).ok())
                    .unwrap_or_default();
                lines = Self::diff_texts(&old, &new, 4000);
                truncated = lines.len() >= 4000;
            }
            "create" => {
                let new = op
                    .after_path
                    .as_ref()
                    .and_then(|p| fs::read_to_string(p).ok())
                    .unwrap_or_default();
                for (i, l) in new.lines().enumerate() {
                    lines.push(DiffLine {
                        kind: "add".into(),
                        text: l.to_string(),
                        old_no: None,
                        new_no: Some(i + 1),
                    });
                }
                truncated = lines.len() >= 4000;
                lines.truncate(4000);
            }
            "delete" => {
                // Show what was deleted: read trash payload if text.
                if let Some(tp) = &op.trash_path {
                    let payload = Path::new(tp).join("payload");
                    if payload.is_file() {
                        if let Ok(content) = fs::read_to_string(&payload) {
                            for (i, l) in content.lines().enumerate() {
                                lines.push(DiffLine {
                                    kind: "remove".into(),
                                    text: l.to_string(),
                                    old_no: Some(i + 1),
                                    new_no: None,
                                });
                            }
                            truncated = lines.len() >= 4000;
                            lines.truncate(4000);
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(FileDiff {
            op_id: op.op_id,
            rel_path: op.rel_path,
            operation: op.operation,
            lines,
            truncated,
        })
    }

    // ------------------------------------------------------------------
    // Command risk analysis
    // ------------------------------------------------------------------

    /// Analyze a shell command for risky filesystem operations.
    /// Returns (is_risky, warnings). Does NOT block — the existing
    /// `check_shell_command_allowed` allowlist still applies; this adds
    /// workspace-escape detection on top.
    pub fn analyze_command_risk(command: &str, work_dir: &Path, root: &str) -> (bool, Vec<String>) {
        let mut warnings = Vec::new();
        let lower = command.to_lowercase();
        let destructive = [
            "del ", "erase ", "rm ", "rmdir", "rd ", "move ", "ren ", "rename ", "copy ", "xcopy",
            "robocopy", "format", "mklink", "junction",
        ];
        let has_destructive = destructive.iter().any(|d| lower.contains(d));

        // Path traversal attempts in the command itself.
        if lower.contains("..\\") || lower.contains("../") {
            warnings.push("Command contains '..' path traversal".into());
        }
        // Absolute paths outside workspace in destructive commands.
        if has_destructive {
            // Look for drive-letter absolute paths.
            let bytes = command.as_bytes();
            for i in 0..bytes.len().saturating_sub(2) {
                if bytes[i].is_ascii_alphabetic()
                    && bytes[i + 1] == b':'
                    && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/')
                {
                    let abs = format!("{}:{}", bytes[i] as char, &command[i + 1..]);
                    // Extract the path token roughly.
                    let token_end = command[i..]
                        .find(|c: char| c.is_whitespace())
                        .map(|x| i + x)
                        .unwrap_or(command.len());
                    let token = &command[i..token_end];
                    if let Ok(canon_root) = fs::canonicalize(root) {
                        if let Ok(canon_tok) = fs::canonicalize(token) {
                            if !canon_tok.starts_with(&canon_root) {
                                warnings.push(format!(
                                    "Destructive command targets path outside workspace: {}",
                                    token
                                ));
                            }
                        } else {
                            // Non-existent absolute path: string-prefix check.
                            let tok_low = token.to_lowercase();
                            let root_low = root.to_lowercase();
                            if tok_low.starts_with(|c: char| c.is_ascii_alphabetic())
                                && !tok_low.starts_with(&root_low)
                            {
                                warnings.push(format!(
                                    "Destructive command may target path outside workspace: {}",
                                    abs
                                ));
                            }
                        }
                    }
                }
            }
        }
        // Recursive deletes.
        if lower.contains("del /")
            || lower.contains("del /s")
            || lower.contains("rmdir /s")
            || lower.contains("rm -rf")
            || lower.contains("rm -r ")
        {
            warnings.push("Recursive delete detected".into());
        }
        // Workdir must be inside workspace — verify canonical containment.
        if let Ok(canon_wd) = fs::canonicalize(work_dir) {
            if let Ok(canon_root) = fs::canonicalize(root) {
                if !canon_wd.starts_with(&canon_root) {
                    warnings.push("Working directory escapes workspace".into());
                }
            }
        } else {
            warnings.push("Working directory does not exist".into());
        }
        let risky = !warnings.is_empty();
        (risky, warnings)
    }
}
