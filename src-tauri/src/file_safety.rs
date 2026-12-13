// File system safety layer.
//
// ALL file-mutating operations performed on behalf of the AI (or exposed to it)
// must go through this module. It provides:
//   - canonicalized workspace path resolution (blocks `..`, absolute paths,
//     symlink/junction escapes)
//   - atomic writes (temp file + rename) with mandatory backups
//   - a recoverable internal trash (never a permanent delete by default)
//   - a persistent SQLite operation history (survives restarts)
//   - undo / restore / diff support
//   - external-modification detection via content hashing
//
// The module is deliberately independent of the LLM: it trusts nothing.

use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

mod ops;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileOpMeta {
    pub project_id: i64,
    pub project_root: String,
    pub conversation_id: Option<i64>,
    pub tool_name: String,
    /// "ai" or "user"
    pub author: String,
    /// The user request that triggered this operation (truncated), when known.
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileOperation {
    pub id: i64,
    pub op_id: String,
    pub project_id: i64,
    pub conversation_id: Option<i64>,
    pub tool_name: String,
    pub operation: String,
    pub rel_path: String,
    pub abs_path: String,
    pub status: String,
    pub author: String,
    pub before_path: Option<String>,
    pub after_path: Option<String>,
    pub trash_path: Option<String>,
    pub detail: Option<String>,
    pub created_at: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrashItem {
    pub op_id: String,
    pub rel_path: String,
    pub abs_path: String,
    pub original_abs: String,
    pub project_id: i64,
    pub conversation_id: Option<i64>,
    pub author: String,
    pub deleted_at: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffLine {
    pub kind: String, // "context" | "add" | "remove"
    pub text: String,
    pub old_no: Option<usize>,
    pub new_no: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDiff {
    pub op_id: String,
    pub rel_path: String,
    pub operation: String,
    pub lines: Vec<DiffLine>,
    pub truncated: bool,
}

// ---------------------------------------------------------------------------
// FileSafety
// ---------------------------------------------------------------------------

pub struct FileSafety {
    pub base: PathBuf,
    pub conn: Mutex<Connection>,
}

pub(crate) static GLOBAL: OnceLock<Mutex<FileSafety>> = OnceLock::new();

impl FileSafety {
    pub fn global() -> &'static Mutex<FileSafety> {
        GLOBAL.get_or_init(|| {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let base = crate::bootstrap::resolve_app_data_dir(&cwd).join("file_safety");
            Mutex::new(FileSafety::new(base).expect("file_safety init failed"))
        })
    }

    /// Base directory: `<cwd>/data/file_safety` (consistent with paths.rs).
    pub fn new(base: PathBuf) -> Result<Self> {
        fs::create_dir_all(base.join("trash"))?;
        fs::create_dir_all(base.join("backups"))?;
        let conn = Connection::open(base.join("history.db"))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS file_operations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                op_id TEXT NOT NULL UNIQUE,
                project_id INTEGER NOT NULL,
                conversation_id INTEGER,
                tool_name TEXT NOT NULL,
                operation TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                abs_path TEXT NOT NULL,
                status TEXT NOT NULL,
                author TEXT NOT NULL,
                before_path TEXT,
                after_path TEXT,
                trash_path TEXT,
                detail TEXT,
                created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_ops_project ON file_operations(project_id);
             CREATE INDEX IF NOT EXISTS idx_ops_conv ON file_operations(conversation_id);
             CREATE INDEX IF NOT EXISTS idx_ops_path ON file_operations(rel_path);",
        )?;
        // Additive migration: reason column (user request behind the op).
        let _ = conn.execute("ALTER TABLE file_operations ADD COLUMN reason TEXT", []);
        Ok(Self {
            base,
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn now() -> String {
        Utc::now().to_rfc3339()
    }

    pub(crate) fn new_op_id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    // ------------------------------------------------------------------
    // Path safety
    // ------------------------------------------------------------------

    /// Validate a model/user-supplied relative path syntactically.
    /// Rejects empty, absolute, `..`, root/prefix components.
    pub fn validate_relative(rel: &str) -> Result<()> {
        if rel.trim().is_empty() {
            bail!("Empty path");
        }
        let p = Path::new(rel);
        if p.is_absolute() {
            bail!("Absolute paths are not allowed: {}", rel);
        }
        for c in p.components() {
            match c {
                Component::ParentDir => bail!("Parent directory '..' is not allowed: {}", rel),
                Component::RootDir | Component::Prefix(_) => {
                    bail!("Absolute paths are not allowed: {}", rel)
                }
                _ => {}
            }
        }
        // Reject Windows drive-letter tricks like "C:foo" and UNC "//host/x"
        if rel.contains(':') || rel.starts_with("\\\\") {
            bail!("Invalid path characters: {}", rel);
        }
        Ok(())
    }

    /// Canonicalize a directory that must exist.
    pub(crate) fn canonical_dir(p: &Path) -> Result<PathBuf> {
        fs::canonicalize(p).map_err(|e| anyhow!("Cannot resolve directory {}: {}", p.display(), e))
    }

    /// Resolve `rel` inside `root`, guaranteeing the result stays inside the
    /// canonicalized root — even through symlinks and Windows junctions.
    ///
    /// Strategy: canonicalize the deepest existing ancestor, append the
    /// non-existing remainder, then re-check containment of the *resolved*
    /// prefix. For existing files the full canonical path is verified.
    pub fn resolve_in_workspace(root: &str, rel: &str) -> Result<PathBuf> {
        Self::validate_relative(rel)?;
        let root_path = Path::new(root);
        let canon_root = Self::canonical_dir(root_path)
            .map_err(|e| anyhow!("Workspace root is not accessible: {}", e))?;

        let joined = root_path.join(rel);

        // If the full path exists, canonicalize it directly (resolves links).
        if joined.exists() {
            let canon = fs::canonicalize(&joined)
                .map_err(|e| anyhow!("Cannot resolve path {}: {}", rel, e))?;
            Self::ensure_within(&canon_root, &canon, rel)?;
            return Ok(canon);
        }

        // Path doesn't fully exist: walk up to the deepest existing ancestor,
        // collecting the non-existing components, canonicalize that ancestor
        // (resolving symlinks/junctions), then re-append the remainder.
        let mut ancestor = joined.clone();
        let mut remainder: Vec<std::ffi::OsString> = Vec::new();
        loop {
            if ancestor.exists() {
                let canon_ancestor = fs::canonicalize(&ancestor)
                    .map_err(|e| anyhow!("Cannot resolve ancestor of {}: {}", rel, e))?;
                Self::ensure_within(&canon_root, &canon_ancestor, rel)?;
                let mut resolved = canon_ancestor;
                for comp in remainder.iter().rev() {
                    resolved.push(comp);
                }
                return Ok(resolved);
            }
            match ancestor.file_name() {
                Some(name) => remainder.push(name.to_os_string()),
                None => bail!("Cannot resolve path inside workspace: {}", rel),
            }
            match ancestor.parent() {
                Some(parent) if parent != ancestor => ancestor = parent.to_path_buf(),
                _ => bail!("Cannot resolve path inside workspace: {}", rel),
            }
        }
    }

    /// Case-insensitive containment check on canonicalized paths.
    pub(crate) fn ensure_within(canon_root: &Path, canon_path: &Path, rel: &str) -> Result<()> {
        let within = canon_path.starts_with(canon_root);
        #[cfg(windows)]
        let within = within
            || canon_path
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&canon_root.to_string_lossy().to_lowercase());
        if !within {
            bail!(
                "Path escapes the workspace (symlink/junction or traversal): {}",
                rel
            );
        }
        Ok(())
    }

    /// Same guarantee for a directory that must exist (used for run_command cwd).
    pub fn resolve_dir_in_workspace(root: &str, rel: &str) -> Result<PathBuf> {
        let p = Self::resolve_in_workspace(root, rel)?;
        if !p.is_dir() {
            bail!("Not a directory inside workspace: {}", rel);
        }
        Ok(p)
    }

    // ------------------------------------------------------------------
    // Hashing / diff
    // ------------------------------------------------------------------

    pub fn hash_bytes(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        format!("{:x}", h.finalize())
    }


    /// Compute a unified-style line diff between two texts (max 4000 lines).
    pub fn diff_texts(old: &str, new: &str, max_lines: usize) -> Vec<DiffLine> {
        let old_lines: Vec<&str> = old.lines().collect();
        let new_lines: Vec<&str> = new.lines().collect();
        let mut out = Vec::new();

        // Simple LCS-based diff (Myers is overkill; files are source code).
        let n = old_lines.len();
        let m = new_lines.len();
        // Guard against pathological sizes.
        if n.saturating_mul(m) > 4_000_000 {
            // Fallback: common prefix/suffix only.
            let mut i = 0;
            while i < n && i < m && old_lines[i] == new_lines[i] {
                out.push(DiffLine {
                    kind: "context".into(),
                    text: old_lines[i].to_string(),
                    old_no: Some(i + 1),
                    new_no: Some(i + 1),
                });
                i += 1;
            }
            for j in i..n {
                out.push(DiffLine {
                    kind: "remove".into(),
                    text: old_lines[j].to_string(),
                    old_no: Some(j + 1),
                    new_no: None,
                });
            }
            for j in i..m {
                out.push(DiffLine {
                    kind: "add".into(),
                    text: new_lines[j].to_string(),
                    old_no: None,
                    new_no: Some(j + 1),
                });
            }
            return out.into_iter().take(max_lines).collect();
        }

        // LCS DP table
        let mut dp = vec![vec![0u32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i][j] = if old_lines[i] == new_lines[j] {
                    dp[i + 1][j + 1] + 1
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < n && j < m {
            if old_lines[i] == new_lines[j] {
                out.push(DiffLine {
                    kind: "context".into(),
                    text: old_lines[i].to_string(),
                    old_no: Some(i + 1),
                    new_no: Some(j + 1),
                });
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                out.push(DiffLine {
                    kind: "remove".into(),
                    text: old_lines[i].to_string(),
                    old_no: Some(i + 1),
                    new_no: None,
                });
                i += 1;
            } else {
                out.push(DiffLine {
                    kind: "add".into(),
                    text: new_lines[j].to_string(),
                    old_no: None,
                    new_no: Some(j + 1),
                });
                j += 1;
            }
        }
        while i < n {
            out.push(DiffLine {
                kind: "remove".into(),
                text: old_lines[i].to_string(),
                old_no: Some(i + 1),
                new_no: None,
            });
            i += 1;
        }
        while j < m {
            out.push(DiffLine {
                kind: "add".into(),
                text: new_lines[j].to_string(),
                old_no: None,
                new_no: Some(j + 1),
            });
            j += 1;
        }
        out.truncate(max_lines);
        out
    }

    // ------------------------------------------------------------------
    // History persistence
    // ------------------------------------------------------------------

    pub(crate) fn record_op(
        &self,
        op_id: &str,
        meta: &FileOpMeta,
        operation: &str,
        rel_path: &str,
        abs_path: &str,
        status: &str,
        before_path: Option<&str>,
        after_path: Option<&str>,
        trash_path: Option<&str>,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO file_operations
             (op_id, project_id, conversation_id, tool_name, operation, rel_path,
              abs_path, status, author, before_path, after_path, trash_path,
              detail, created_at, reason)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                op_id,
                meta.project_id,
                meta.conversation_id,
                meta.tool_name,
                operation,
                rel_path,
                abs_path,
                status,
                meta.author,
                before_path,
                after_path,
                trash_path,
                detail,
                Self::now(),
                meta.reason
            ],
        )?;
        Ok(())
    }

    pub(crate) fn row_to_op(row: &rusqlite::Row) -> rusqlite::Result<FileOperation> {
        Ok(FileOperation {
            id: row.get(0)?,
            op_id: row.get(1)?,
            project_id: row.get(2)?,
            conversation_id: row.get(3)?,
            tool_name: row.get(4)?,
            operation: row.get(5)?,
            rel_path: row.get(6)?,
            abs_path: row.get(7)?,
            status: row.get(8)?,
            author: row.get(9)?,
            before_path: row.get(10)?,
            after_path: row.get(11)?,
            trash_path: row.get(12)?,
            detail: row.get(13)?,
            created_at: row.get(14)?,
            reason: row.get(15)?,
        })
    }

    pub fn list_operations(
        &self,
        project_id: Option<i64>,
        conversation_id: Option<i64>,
        limit: usize,
    ) -> Result<Vec<FileOperation>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,op_id,project_id,conversation_id,tool_name,operation,rel_path,
                    abs_path,status,author,before_path,after_path,trash_path,detail,created_at,reason
             FROM file_operations
             WHERE (?1 IS NULL OR project_id = ?1)
               AND (?2 IS NULL OR conversation_id = ?2)
             ORDER BY id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![project_id, conversation_id, limit as i64], |r| {
            Self::row_to_op(r)
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_operation(&self, op_id: &str) -> Result<FileOperation> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id,op_id,project_id,conversation_id,tool_name,operation,rel_path,
                    abs_path,status,author,before_path,after_path,trash_path,detail,created_at,reason
             FROM file_operations WHERE op_id = ?1",
            params![op_id],
            |r| Self::row_to_op(r),
        )
        .map_err(|e| anyhow!("Operation not found: {}", e))
    }

    /// Restorable versions of a file: completed write/edit operations that
    /// captured a "before" snapshot, newest first. Scoped to the conversation
    /// when `conversation_id` is provided.
    pub fn versions_for_path(
        &self,
        root: &str,
        rel: &str,
        conversation_id: Option<i64>,
    ) -> Result<Vec<FileOperation>> {
        let abs = Self::resolve_in_workspace(root, rel)?;
        let abs_str = abs.to_string_lossy().to_string();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,op_id,project_id,conversation_id,tool_name,operation,rel_path,
                    abs_path,status,author,before_path,after_path,trash_path,detail,created_at,reason
             FROM file_operations
             WHERE abs_path = ?1 AND status = 'completed'
               AND operation IN ('write','edit','restore')
               AND before_path IS NOT NULL
               AND (?2 IS NULL OR conversation_id = ?2)
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![abs_str, conversation_id], |r| Self::row_to_op(r))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Restore a file to the "before" snapshot of a previous operation.
    /// `op_id` selects the version; when omitted, the newest restorable
    /// version of the file in this conversation is used. The current content
    /// is itself snapshotted first, so restores stay undoable/chainable.
    pub fn restore_version(
        &self,
        root: &str,
        rel: &str,
        op_id: Option<&str>,
        meta: &FileOpMeta,
    ) -> Result<String> {
        let abs = Self::resolve_in_workspace(root, rel)?;
        let abs_str = abs.to_string_lossy().to_string();

        let target = match op_id {
            Some(id) => {
                let op = self.get_operation(id)?;
                if op.abs_path != abs_str {
                    bail!("Operation {} does not target {}", id, rel);
                }
                if op.before_path.is_none() {
                    bail!(
                        "Operation {} has no previous-version backup (the file was created by it)",
                        id
                    );
                }
                op
            }
            None => self
                .versions_for_path(root, rel, meta.conversation_id)?
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("No restorable version found for {}", rel))?,
        };

        let before_snap = target
            .before_path
            .as_ref()
            .ok_or_else(|| anyhow!("Selected version has no backup snapshot"))?;
        let data = fs::read(before_snap)
            .with_context(|| format!("Backup snapshot missing: {}", before_snap))?;

        let new_op = Self::new_op_id();
        // Snapshot the current content so the restore itself is reversible.
        let mut before_rel: Option<String> = None;
        if abs.exists() {
            let cur = fs::read(&abs)?;
            let bp = self.snapshot(&new_op, "before", &cur)?;
            before_rel = Some(bp.to_string_lossy().to_string());
        }
        let ap = self.snapshot(&new_op, "after", &data)?;
        let after_rel = Some(ap.to_string_lossy().to_string());

        let parent = abs.parent().ok_or_else(|| anyhow!("No parent dir"))?;
        fs::create_dir_all(parent)?;
        let tmp = parent.join(format!(".auralyne_tmp_{}", new_op));
        let write_res = (|| -> Result<()> {
            fs::write(&tmp, &data)?;
            fs::rename(&tmp, &abs)?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            self.record_op(
                &new_op,
                meta,
                "restore",
                rel,
                &abs_str,
                "failed",
                before_rel.as_deref(),
                None,
                None,
                Some(&format!("restore write failed: {}", e)),
            )?;
            return Err(e.context("Restore write failed"));
        }

        self.record_op(
            &new_op,
            meta,
            "restore",
            rel,
            &abs_str,
            "completed",
            before_rel.as_deref(),
            after_rel.as_deref(),
            None,
            Some(&format!("restore of {}", target.op_id)),
        )?;
        Ok(format!(
            "Restored {} to the version from {} (op {})",
            rel, target.created_at, target.op_id
        ))
    }

    /// Short notice appended to write/edit tool results when a previous
    /// version was backed up, telling the model the user can ask for a
    /// restore at any time.
    pub fn backup_notice(&self, op_id: &str, rel_path: &str) -> String {
        match self.get_operation(op_id) {
            Ok(op) if op.before_path.is_some() => format!(
                "\n\n[FileSafety] The previous version of {} was backed up (version_id={}). The user can ask at any time to restore this file to a previous version - call list_file_versions to see the available versions, then restore_file_version with the chosen version_id.",
                rel_path, op.op_id
            ),
            _ => String::new(),
        }
    }

    // ------------------------------------------------------------------
    // Backups / snapshots
    // ------------------------------------------------------------------

    pub(crate) fn backup_dir(&self, op_id: &str) -> PathBuf {
        self.base.join("backups").join(op_id)
    }

    pub(crate) fn trash_dir(&self, op_id: &str) -> PathBuf {
        self.base.join("trash").join(op_id)
    }

    pub(crate) fn snapshot(&self, op_id: &str, name: &str, data: &[u8]) -> Result<PathBuf> {
        let dir = self.backup_dir(op_id);
        fs::create_dir_all(&dir)?;
        let p = dir.join(name);
        // Write atomically too.
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &p)?;
        Ok(p)
    }

    // ------------------------------------------------------------------
    // Core mutating operations (the ONLY entry points)
    // ------------------------------------------------------------------
}

pub(crate) fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

pub(crate) fn dir_size(p: &Path) -> u64 {
    if p.is_file() {
        return fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                total += dir_size(&path);
            } else {
                total += fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

// ---------------------------------------------------------------------------
// Line diff for the UI tool-call detail view
// ---------------------------------------------------------------------------

/// Build a compact JSON line-diff between two file contents:
/// `{"added":N,"removed":M,"truncated":bool,"lines":[{"t":"+"|"-"|" ","x":"..."}]}`.
/// Uses common prefix/suffix trimming so the payload only covers the changed
/// region plus a few context lines — safe to store per tool call. Returns
/// `None` when there is nothing to show (both sides empty or identical).
pub(crate) fn diff_lines_json(before: Option<&str>, after: Option<&str>) -> Option<String> {
    let b: Vec<&str> = before.unwrap_or("").lines().collect();
    let a: Vec<&str> = after.unwrap_or("").lines().collect();
    if b.is_empty() && a.is_empty() {
        return None;
    }

    // Common prefix / suffix (never overlapping).
    let mut p = 0usize;
    while p < b.len() && p < a.len() && b[p] == a[p] {
        p += 1;
    }
    let mut s = 0usize;
    while s < b.len() - p && s < a.len() - p && b[b.len() - 1 - s] == a[a.len() - 1 - s] {
        s += 1;
    }
    let b_mid = &b[p..b.len() - s];
    let a_mid = &a[p..a.len() - s];
    let added = a_mid.len();
    let removed = b_mid.len();
    if added == 0 && removed == 0 {
        return None;
    }

    const CTX: usize = 3;
    const MAX_LINES: usize = 600;
    const MAX_LINE_CHARS: usize = 1000;

    let mut lines: Vec<serde_json::Value> = Vec::new();
    let mut truncated = false;
    macro_rules! push_line {
        ($t:expr, $text:expr) => {{
            if lines.len() >= MAX_LINES {
                truncated = true;
                false
            } else {
                let clipped: String = $text.chars().take(MAX_LINE_CHARS).collect();
                lines.push(serde_json::json!({ "t": $t, "x": clipped }));
                true
            }
        }};
    }

    // Context before the change (up to CTX lines of common prefix).
    for i in p.saturating_sub(CTX)..p {
        if !push_line!(" ", b[i]) { break; }
    }
    // Removed then added (unified-diff order).
    if !truncated {
        for l in b_mid {
            if !push_line!("-", l) { break; }
        }
    }
    if !truncated {
        for l in a_mid {
            if !push_line!("+", l) { break; }
        }
    }
    // Context after the change.
    if !truncated {
        for i in (a.len() - s)..(a.len() - s + CTX).min(a.len()) {
            if !push_line!(" ", a[i]) { break; }
        }
    }

    Some(serde_json::json!({
        "added": added,
        "removed": removed,
        "truncated": truncated,
        "lines": lines,
    }).to_string())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------


