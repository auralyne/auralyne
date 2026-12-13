use super::*;

impl PasteVault {
    pub fn attach_to_message(
        &self,
        db: &Database,
        id: &str,
        conv_id: i64,
    ) -> Result<PasteDocument> {
        let doc = match self.get_accessible(db, id, Some(conv_id)) {
            Ok(d) => d,
            Err(_) => {
                // Fallback: unassigned pending document (pending_conversation_id
                // IS NULL and no refs yet) can be claimed by this conversation.
                let candidate = self
                    .get(db, id)?
                    .ok_or_else(|| anyhow!("Paste document not found: {}", id))?;
                if !ACTIVE_STATUSES.contains(&candidate.status.as_str()) {
                    bail!("Paste document is {}: {}", candidate.status, id);
                }
                let conn = db.lock_conn();
                let unassigned: bool = conn
                    .query_row(
                        "SELECT pending_conversation_id IS NULL FROM paste_documents WHERE id = ?1",
                        params![id],
                        |r| r.get(0),
                    )
                    .unwrap_or(false);
                let has_refs: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM paste_refs WHERE paste_id = ?1)",
                        params![id],
                        |r| r.get(0),
                    )
                    .unwrap_or(false);
                if !(unassigned && !has_refs) {
                    return Err(anyhow!(
                        "Paste document is not accessible from this conversation: {}",
                        id
                    ));
                }
                drop(conn);
                candidate
            }
        };
        // Verify the physical file early so a corrupt/missing document is
        // reported in the message instead of failing later inside a tool call.
        let _ = self.read_content(&doc)?;

        {
            let conn = db.lock_conn();
            conn.execute(
                "INSERT OR IGNORE INTO paste_refs (paste_id, conversation_id, created_at)
                 VALUES (?1, ?2, ?3)",
                params![id, conv_id, Utc::now().to_rfc3339()],
            )?;
            conn.execute(
                "UPDATE paste_documents SET pending_conversation_id = NULL,
                 status = CASE WHEN status = 'available' THEN 'unread' ELSE status END
                 WHERE id = ?1",
                params![id],
            )?;
        }
        self.get(db, id)?
            .ok_or_else(|| anyhow!("Paste document vanished"))
    }

    /// Assign unassigned pending documents to a conversation. Used when a
    /// document was pasted on the welcome screen (no conversation yet) and a
    /// conversation is created afterwards — keeps the doc visible in the
    /// composer of that conversation until it is sent.
    pub fn assign_pending(&self, db: &Database, ids: &[String], conv_id: i64) -> Result<()> {
        let conn = db.lock_conn();
        for id in ids {
            conn.execute(
                "UPDATE paste_documents SET pending_conversation_id = ?2
                 WHERE id = ?1 AND pending_conversation_id IS NULL
                   AND NOT EXISTS(SELECT 1 FROM paste_refs WHERE paste_id = ?1)",
                params![id, conv_id],
            )?;
        }
        Ok(())
    }

    /// Ids embedded in a stored message reference block (`paste_id="..."`).
    /// Used to re-link documents when a message is regenerated.
    pub fn ids_in_content(content: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = content;
        while let Some(pos) = rest.find("paste_id=\"") {
            rest = &rest[pos + "paste_id=\"".len()..];
            match rest.find('"') {
                Some(end) => {
                    let id = &rest[..end];
                    if !id.is_empty() && !out.iter().any(|x| x == id) {
                        out.push(id.to_string());
                    }
                    rest = &rest[end..];
                }
                None => break,
            }
        }
        out
    }

    // ------------------------------------------------------------------
    // Listing
    // ------------------------------------------------------------------

    /// Documents visible to a conversation: referenced by it, pending for it,
    /// or unassigned pending documents (when conv_id is None).
    pub fn list_for_conversation(
        &self,
        db: &Database,
        conv_id: Option<i64>,
    ) -> Result<Vec<PasteDocument>> {
        let conn = db.lock_conn();
        let sql = format!(
            "SELECT {} FROM paste_documents d
             WHERE d.status != 'trashed'
               AND (
                 (?1 IS NOT NULL AND (
                    d.pending_conversation_id = ?1
                    OR EXISTS(SELECT 1 FROM paste_refs r WHERE r.paste_id = d.id AND r.conversation_id = ?1)
                 ))
                 OR (?1 IS NULL AND d.pending_conversation_id IS NULL
                     AND NOT EXISTS(SELECT 1 FROM paste_refs r WHERE r.paste_id = d.id))
               )
             ORDER BY d.created_at DESC",
            Self::DOC_COLUMNS_D
        );
        let mut stmt = conn.prepare(&sql)?;
        let docs = stmt
            .query_map(params![conv_id], Self::row_to_doc)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);

        let mut out = Vec::new();
        for mut doc in docs {
            let (referenced, pending) = match conv_id {
                Some(cid) => {
                    let conn = db.lock_conn();
                    let referenced: bool = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM paste_refs WHERE paste_id = ?1 AND conversation_id = ?2)",
                            params![doc.id, cid],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    let pending_for: bool = conn
                        .query_row(
                            "SELECT pending_conversation_id = ?2 FROM paste_documents WHERE id = ?1",
                            params![doc.id, cid],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    (referenced, pending_for)
                }
                None => {
                    let conn = db.lock_conn();
                    let has_refs: bool = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM paste_refs WHERE paste_id = ?1)",
                            params![doc.id],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    (false, !has_refs)
                }
            };
            doc.referenced = referenced;
            doc.pending = pending || (!referenced && conv_id.is_none());
            doc.lines_covered = match conv_id {
                Some(cid) => self.coverage(db, &doc.id, cid).0 as i64,
                None => 0,
            };
            out.push(doc);
        }
        Ok(out)
    }

    // ------------------------------------------------------------------
    // Read coverage
    // ------------------------------------------------------------------

    /// Merged coverage of successfully returned line ranges for one
    /// (paste, conversation) pair. Returns (covered_lines, total_lines).
    pub fn coverage(&self, db: &Database, paste_id: &str, conv_id: i64) -> (usize, usize) {
        let conn = db.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT line_start, line_end FROM paste_read_ranges
             WHERE paste_id = ?1 AND conversation_id = ?2 ORDER BY line_start",
        ) {
            Ok(s) => s,
            Err(_) => return (0, 0),
        };
        let ranges = stmt
            .query_map(params![paste_id, conv_id], |r| {
                Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize))
            })
            .map(|it| it.filter_map(|r| r.ok()).collect::<Vec<_>>())
            .unwrap_or_default();
        let total = conn
            .query_row(
                "SELECT line_count FROM paste_documents WHERE id = ?1",
                params![paste_id],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0) as usize;
        (merge_ranges(&ranges), total)
    }

    /// Coverage aggregated over ALL conversations (drives document status).
    pub(crate) fn coverage_all(&self, db: &Database, paste_id: &str) -> usize {
        let conn = db.lock_conn();
        let mut stmt = match conn
            .prepare("SELECT line_start, line_end FROM paste_read_ranges WHERE paste_id = ?1")
        {
            Ok(s) => s,
            Err(_) => return 0,
        };
        let ranges = stmt
            .query_map(params![paste_id], |r| {
                Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize))
            })
            .map(|it| it.filter_map(|r| r.ok()).collect::<Vec<_>>())
            .unwrap_or_default();
        merge_ranges(&ranges)
    }

    pub(crate) fn record_read_range(
        &self,
        db: &Database,
        paste_id: &str,
        conv_id: i64,
        start: usize,
        end: usize,
    ) -> Result<()> {
        let conn = db.lock_conn();
        conn.execute(
            "INSERT INTO paste_read_ranges (paste_id, conversation_id, line_start, line_end, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![paste_id, conv_id, start as i64, end as i64, Utc::now().to_rfc3339()],
        )?;
        conn.execute(
            "UPDATE paste_documents SET last_accessed_at = ?2 WHERE id = ?1",
            params![paste_id, Utc::now().to_rfc3339()],
        )?;
        drop(conn);
        self.refresh_status(db, paste_id)
    }

    /// Recompute the document status from aggregate coverage. Only touches
    /// read-state statuses; lifecycle states (available/expired/trashed) are
    /// managed elsewhere.
    pub(crate) fn refresh_status(&self, db: &Database, paste_id: &str) -> Result<()> {
        let doc = match self.get(db, paste_id)? {
            Some(d) => d,
            None => return Ok(()),
        };
        if !matches!(
            doc.status.as_str(),
            "unread" | "partially_read" | "fully_read"
        ) {
            return Ok(());
        }
        let covered = self.coverage_all(db, paste_id);
        let total = doc.line_count.max(0) as usize;
        let new_status = if total == 0 || covered >= total {
            "fully_read"
        } else if covered > 0 {
            "partially_read"
        } else {
            "unread"
        };
        if new_status != doc.status {
            let conn = db.lock_conn();
            conn.execute(
                "UPDATE paste_documents SET status = ?2 WHERE id = ?1",
                params![paste_id, new_status],
            )?;
        }
        Ok(())
    }

    /// True when every line of the document was already returned to the model
    /// in this conversation. Empty documents are trivially satisfied.
    pub fn is_fully_covered(&self, db: &Database, paste_id: &str, conv_id: i64) -> bool {
        let (covered, total) = self.coverage(db, paste_id, conv_id);
        total == 0 || covered >= total
    }

    // ------------------------------------------------------------------
    // Model-facing reads (tools)
    // ------------------------------------------------------------------

    /// Shared guard for model reads: access + active status + integrity.
    pub(crate) fn prepare_model_read(
        &self,
        db: &Database,
        paste_id: &str,
        conv_id: i64,
    ) -> Result<PasteDocument> {
        let doc = self.get_accessible(db, paste_id, Some(conv_id))?;
        // Touch last_accessed for info/search too.
        {
            let conn = db.lock_conn();
            let _ = conn.execute(
                "UPDATE paste_documents SET last_accessed_at = ?2 WHERE id = ?1",
                params![paste_id, Utc::now().to_rfc3339()],
            );
        }
        Ok(doc)
    }
}
