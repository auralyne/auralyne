//! Paste Vault — storage and lifecycle for large pasted texts.
//!
//! Architecture:
//! - `paste_documents` = the physical document (file under `data/pastes/`).
//! - `paste_refs` = conversation ↔ document links (a document may later be
//!   referenced by several conversations).
//! - `paste_read_ranges` = line ranges successfully returned to the model,
//!   tracked per (paste, conversation) so read progress is precise.
//!
//! Status lifecycle:
//!   available → unread → partially_read → fully_read
//!   any active status → expired (TTL) | trashed (manual delete)
//!   expired|trashed → (restore) → recomputed read state
//! `available` means "saved but never sent in a message"; `unread` means
//! "referenced by a conversation but no successful read yet".

use std::fs;
use std::path::PathBuf;

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::file_safety::{FileOpMeta, FileSafety};
use crate::core::Database;

pub const DEFAULT_TTL_DAYS: i64 = 30;
pub const MAX_READ_LINES: usize = 400;
pub const MAX_READ_CHARS: usize = 24_000;
pub const UI_PREVIEW_LINES: usize = 300;
pub const MAX_SEARCH_MATCHES: usize = 60;
pub const SEARCH_CONTEXT_LINES: usize = 2;

/// Statuses in which the document content can still be read.
const ACTIVE_STATUSES: &[&str] = &["available", "unread", "partially_read", "fully_read"];

#[derive(Debug, Clone, Serialize)]
pub struct PasteDocument {
    pub id: String,
    pub filename: String,
    pub character_count: i64,
    pub size_bytes: i64,
    pub line_count: i64,
    pub status: String,
    pub created_at: String,
    pub expires_at: String,
    pub last_accessed_at: Option<String>,
    /// True when the document has not been referenced by any sent message yet
    /// (or is pending for the queried conversation).
    pub pending: bool,
    /// True when the queried conversation already references this document.
    pub referenced: bool,
    /// Number of distinct lines already returned to the model in the queried
    /// conversation (coverage, overlaps merged).
    pub lines_covered: i64,
    #[serde(skip)]
    pub storage_path: String,
    #[serde(skip)]
    pub sha256: String,
}

#[derive(Debug, Default)]
pub struct ReconcileReport {
    pub expired: usize,
    pub missing: Vec<String>,
    pub corrupt: Vec<String>,
}

pub struct PasteVault {
    base: PathBuf,
}

static GLOBAL: std::sync::OnceLock<PasteVault> = std::sync::OnceLock::new();

pub(crate) fn doc_pending_conv(db: &Database, paste_id: &str) -> Option<i64> {
    let conn = db.lock_conn();
    conn.query_row(
        "SELECT pending_conversation_id FROM paste_documents WHERE id = ?1",
        params![paste_id],
        |r| r.get::<_, Option<i64>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
}

/// Same line semantics as edit_engine::line_starts: "a\n" = 1 line,
/// "a\n\n" = 2 lines, "" = 0 lines.
pub(crate) fn count_lines(content: &str) -> usize {
    if content.is_empty() {
        return 0;
    }
    let mut n = 1usize;
    for b in content.bytes() {
        if b == b'\n' {
            n += 1;
        }
    }
    if content.ends_with('\n') {
        n - 1
    } else {
        n
    }
}

/// Byte range [start, end) covering 1-based lines `s..=e` (inclusive).
pub(crate) fn line_range_chars(content: &str, s: usize, e: usize) -> (usize, usize) {
    // Collect line start offsets (same semantics as count_lines).
    let mut starts = vec![0usize];
    for (i, b) in content.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    if starts.last() == Some(&content.len()) {
        starts.pop();
    }
    let total = starts.len();
    let s = s.max(1).min(total.max(1));
    let e = e.max(s).min(total.max(s));
    if total == 0 {
        return (0, 0);
    }
    let start = starts[s - 1];
    let end = if e < total { starts[e] } else { content.len() };
    (start, end)
}

/// "N | text" numbered lines, matching edit_engine::numbered_view style.
pub(crate) fn number_lines(slice: &str, first_line: usize) -> String {
    let total_width = 6; // enough for paste line numbers in practice
    let mut out = String::with_capacity(slice.len() + slice.len() / 4);
    for (i, raw) in slice.lines().enumerate() {
        let text = raw.strip_suffix('\r').unwrap_or(raw);
        out.push_str(&format!(
            "{:>width$} | {}\n",
            first_line + i,
            text,
            width = total_width
        ));
    }
    out
}

/// Merge 1-based inclusive ranges and return the count of covered lines.
pub(crate) fn merge_ranges(ranges: &[(usize, usize)]) -> usize {
    if ranges.is_empty() {
        return 0;
    }
    let mut sorted = ranges.to_vec();
    sorted.sort();
    let mut covered = 0usize;
    let mut cur_s = sorted[0].0;
    let mut cur_e = sorted[0].1;
    for &(s, e) in &sorted[1..] {
        if s <= cur_e + 1 {
            cur_e = cur_e.max(e);
        } else {
            covered += cur_e - cur_s + 1;
            cur_s = s;
            cur_e = e;
        }
    }
    covered + cur_e - cur_s + 1
}

/// Describe which portions remain unread, compactly.
pub(crate) fn describe_unread(db: &Database, paste_id: &str, conv_id: i64, total: usize) -> String {
    let conn = db.lock_conn();
    let mut stmt = match conn.prepare(
        "SELECT line_start, line_end FROM paste_read_ranges
         WHERE paste_id = ?1 AND conversation_id = ?2 ORDER BY line_start",
    ) {
        Ok(s) => s,
        Err(_) => return String::new(),
    };
    let ranges = stmt
        .query_map(params![paste_id, conv_id], |r| {
            Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize))
        })
        .map(|it| it.filter_map(|r| r.ok()).collect::<Vec<_>>())
        .unwrap_or_default();
    if ranges.is_empty() {
        return String::new();
    }
    // Compute complement intervals.
    let mut sorted = ranges;
    sorted.sort();
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut next = 1usize;
    for &(s, e) in &sorted {
        if s > next {
            gaps.push((next, s - 1));
        }
        next = next.max(e + 1);
    }
    if next <= total {
        gaps.push((next, total));
    }
    if gaps.is_empty() {
        return " — fully read.".to_string();
    }
    let shown: Vec<String> = gaps
        .iter()
        .take(8)
        .map(|(s, e)| format!("{}-{}", s, e))
        .collect();
    let mut suffix = String::new();
    if gaps.len() > 8 {
        suffix = format!(" (+{} more)", gaps.len() - 8);
    }
    format!(" — unread ranges: {}{}", shown.join(", "), suffix)
}

mod lifecycle;
mod conversations;
mod tools;
mod admin;
#[cfg(test)]
mod tests;

