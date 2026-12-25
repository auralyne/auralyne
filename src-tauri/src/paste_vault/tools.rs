use super::*;

impl PasteVault {
    pub fn tool_read(
        &self,
        db: &Database,
        paste_id: &str,
        conv_id: i64,
        line_start: Option<usize>,
        line_end: Option<usize>,
    ) -> Result<String, String> {
        let doc = self
            .prepare_model_read(db, paste_id, conv_id)
            .map_err(|e| e.to_string())?;
        let content = self.read_content(&doc).map_err(|e| e.to_string())?;
        let total = doc.line_count.max(0) as usize;

        if total == 0 {
            return Ok(format!(
                "[PasteVault] paste_id=\"{}\" name=\"{}\" — empty document (0 lines, 0 chars).",
                doc.id, doc.filename
            ));
        }

        let mut s = line_start.unwrap_or(1);
        let mut e = line_end.unwrap_or_else(|| s.saturating_add(MAX_READ_LINES - 1).min(total));
        if s < 1 {
            s = 1;
        }
        if s > total {
            return Err(format!(
                "Invalid line_start {}: document has only {} line(s).",
                s, total
            ));
        }
        e = e.min(total);
        if e < s {
            e = s;
        }

        // Enforce per-call limits: shrink the range until it fits both the
        // line cap and the character cap.
        loop {
            let (cs, ce) = line_range_chars(&content, s, e);
            let slice = &content[cs..ce];
            let n_lines = e - s + 1;
            if n_lines <= MAX_READ_LINES && slice.len() <= MAX_READ_CHARS {
                break;
            }
            if e > s {
                // Reduce end proportionally to the overflow.
                let overflow = if n_lines > MAX_READ_LINES {
                    n_lines - MAX_READ_LINES
                } else {
                    // char overflow: estimate lines to drop (~4 chars/token is
                    // irrelevant here; drop 10% of the range each pass)
                    ((e - s + 1) / 10).max(1)
                };
                e = e.saturating_sub(overflow).max(s);
            } else {
                break;
            }
        }

        let (cs, ce) = line_range_chars(&content, s, e);
        let mut slice = &content[cs..ce];
        // A single line can exceed MAX_READ_CHARS on its own — the shrink
        // loop above cannot narrow below one line, so truncate here.
        if slice.len() > MAX_READ_CHARS {
            let mut end = MAX_READ_CHARS;
            while !slice.is_char_boundary(end) {
                end -= 1;
            }
            slice = &slice[..end];
        }
        let mut out = String::with_capacity(slice.len() + 1024);
        out.push_str(&format!(
            "[PasteVault] paste_id=\"{}\" name=\"{}\" status={}\n",
            doc.id, doc.filename, doc.status
        ));
        out.push_str(&format!(
            "Document lines: {} total | returned lines {}-{} of {}\n",
            total, s, e, total
        ));
        // Numbered view of the slice.
        let numbered = number_lines(slice, s);
        out.push_str(&numbered);
        out.push('\n');

        // Record coverage BEFORE formatting the footer so it is accurate.
        if let Err(err) = self.record_read_range(db, &doc.id, conv_id, s, e) {
            out.push_str(&format!(
                "\n[PasteVault] warning: could not record read range: {}",
                err
            ));
        }

        let (covered, _) = self.coverage(db, &doc.id, conv_id);
        let unread = describe_unread(db, &doc.id, conv_id, total);
        out.push_str(&format!(
            "\n[PasteVault] read coverage for this conversation: {} / {} lines.{}",
            covered, total, unread
        ));
        if e < total {
            out.push_str(&format!(
                "\n[PasteVault] More content available: call read_paste with line_start={} to continue.",
                e + 1
            ));
        }
        Ok(out)
    }

    /// `get_paste_info` tool implementation.
    pub fn tool_info(&self, db: &Database, paste_id: &str, conv_id: i64) -> Result<String, String> {
        let doc = self
            .prepare_model_read(db, paste_id, conv_id)
            .map_err(|e| e.to_string())?;
        let (covered, total) = self.coverage(db, &doc.id, conv_id);
        let info = serde_json::json!({
            "paste_id": doc.id,
            "filename": doc.filename,
            "character_count": doc.character_count,
            "size_bytes": doc.size_bytes,
            "line_count": doc.line_count,
            "status": doc.status,
            "estimated_tokens": doc.character_count / 4,
            "lines_read_this_conversation": covered,
            "lines_total": total,
            "read_percent": if total > 0 { covered * 100 / total } else { 100 },
            "created_at": doc.created_at,
            "expires_at": doc.expires_at,
            "last_accessed_at": doc.last_accessed_at,
        });
        Ok(serde_json::to_string_pretty(&info).unwrap_or_else(|_| "{}".to_string()))
    }

    /// `search_paste` tool implementation: case-insensitive substring search
    /// returning matching lines with context. Does NOT count as reading.
    pub fn tool_search(
        &self,
        db: &Database,
        paste_id: &str,
        conv_id: i64,
        query: &str,
        context_lines: Option<usize>,
    ) -> Result<String, String> {
        let doc = self
            .prepare_model_read(db, paste_id, conv_id)
            .map_err(|e| e.to_string())?;
        if query.trim().is_empty() {
            return Err("search_paste requires a non-empty query".to_string());
        }
        let content = self.read_content(&doc).map_err(|e| e.to_string())?;
        let total = doc.line_count.max(0) as usize;
        if total == 0 {
            return Ok(format!(
                "[PasteVault] paste_id=\"{}\" — empty document, no matches.",
                doc.id
            ));
        }
        let ctx = context_lines.unwrap_or(SEARCH_CONTEXT_LINES).min(10);
        let needle = query.to_lowercase();
        let lines: Vec<&str> = content.lines().collect();
        let mut matches: Vec<usize> = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if l.to_lowercase().contains(&needle) {
                matches.push(i + 1);
                if matches.len() >= MAX_SEARCH_MATCHES {
                    break;
                }
            }
        }
        if matches.is_empty() {
            return Ok(format!(
                "[PasteVault] paste_id=\"{}\" — no match for {:?} ({} lines searched).",
                doc.id, query, total
            ));
        }

        let mut out = String::new();
        out.push_str(&format!(
            "[PasteVault] paste_id=\"{}\" name=\"{}\" — {} match(es) for {:?} (showing up to {})\n",
            doc.id,
            doc.filename,
            matches.len(),
            query,
            MAX_SEARCH_MATCHES
        ));
        let mut emitted: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut char_count = 0usize;
        'outer: for &m in &matches {
            let lo = m.saturating_sub(ctx).max(1);
            let hi = (m + ctx).min(total);
            for n in lo..=hi {
                if !emitted.insert(n) {
                    continue;
                }
                let text = lines.get(n - 1).copied().unwrap_or("");
                let marker = if n == m { ">" } else { " " };
                let line = format!("{}{:>5} | {}\n", marker, n, text);
                char_count += line.len();
                if char_count > MAX_READ_CHARS {
                    out.push_str("[... search output truncated ...]\n");
                    break 'outer;
                }
                out.push_str(&line);
            }
            out.push('\n');
        }
        out.push_str(&format!(
            "\n[PasteVault] Use read_paste with line_start/line_end around a match to read the surrounding content. Searching does not count as reading the document."
        ));
        Ok(out)
    }

    // ------------------------------------------------------------------
    // UI-facing read (preview) — does NOT record read ranges
    // ------------------------------------------------------------------

    pub fn read_for_display(
        &self,
        db: &Database,
        paste_id: &str,
        conv_id: Option<i64>,
        line_start: Option<usize>,
        line_end: Option<usize>,
    ) -> Result<String, String> {
        let doc = self
            .get_accessible(db, paste_id, conv_id)
            .map_err(|e| e.to_string())?;
        let content = self.read_content(&doc).map_err(|e| e.to_string())?;
        let total = doc.line_count.max(0) as usize;
        if total == 0 {
            return Ok("(empty document)".to_string());
        }
        let s = line_start.unwrap_or(1).max(1).min(total);
        let e = line_end
            .unwrap_or_else(|| s.saturating_add(UI_PREVIEW_LINES - 1).min(total))
            .min(total)
            .max(s);
        let (cs, ce) = line_range_chars(&content, s, e);
        Ok(number_lines(&content[cs..ce], s))
    }

    // ------------------------------------------------------------------
    // Delete / restore / expiration
    // ------------------------------------------------------------------
}
