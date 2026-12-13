use super::*;

impl PasteVault {
    pub(crate) fn trash_doc(&self, db: &Database, doc: &PasteDocument, new_status: &str) -> Result<()> {
        let safety = FileSafety::global().lock().unwrap();
        let meta = FileOpMeta {
            project_id: 0,
            project_root: self.base.to_string_lossy().to_string(),
            conversation_id: doc_pending_conv(db, &doc.id),
            tool_name: "paste_vault".to_string(),
            author: "user".to_string(),
            reason: None,
        };
        let op_id = safety
            .delete_path(&self.base.to_string_lossy(), &doc.storage_path, &meta)
            .map_err(|e| anyhow!("Failed to move paste to trash: {}", e))?;
        drop(safety);
        let conn = db.lock_conn();
        conn.execute(
            "UPDATE paste_documents SET status = ?2, trash_op_id = ?3 WHERE id = ?1",
            params![doc.id, new_status, op_id],
        )?;
        Ok(())
    }

    /// Manual delete: file goes to the FileSafety trash (restorable).
    pub fn delete(&self, db: &Database, paste_id: &str, conv_id: Option<i64>) -> Result<()> {
        let doc = self.get_accessible(db, paste_id, conv_id)?;
        if doc.status == "trashed" {
            return Ok(());
        }
        self.trash_doc(db, &doc, "trashed")
    }

    /// Restore an expired/trashed document: file comes back from the trash,
    /// TTL is renewed and the read state is recomputed.
    pub fn restore(&self, db: &Database, paste_id: &str) -> Result<()> {
        let doc = self
            .get(db, paste_id)?
            .ok_or_else(|| anyhow!("Paste document not found: {}", paste_id))?;
        if !matches!(doc.status.as_str(), "expired" | "trashed") {
            bail!("Paste document is not expired or trashed: {}", doc.status);
        }
        let trash_op_id: Option<String> = {
            let conn = db.lock_conn();
            conn.query_row(
                "SELECT trash_op_id FROM paste_documents WHERE id = ?1",
                params![paste_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten()
        };
        let op_id = trash_op_id.ok_or_else(|| anyhow!("No trash record for paste"))?;
        {
            let safety = FileSafety::global().lock().unwrap();
            safety
                .restore_trash(&op_id)
                .map_err(|e| anyhow!("Failed to restore paste from trash: {}", e))?;
        }
        // Verify the file is back and intact before marking it active.
        let _ = self.read_content(&doc)?;

        let has_refs: bool = {
            let conn = db.lock_conn();
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM paste_refs WHERE paste_id = ?1)",
                params![paste_id],
                |r| r.get(0),
            )?
        };
        let covered = self.coverage_all(db, paste_id);
        let total = doc.line_count.max(0) as usize;
        let new_status = if !has_refs {
            "available"
        } else if total == 0 || covered >= total {
            "fully_read"
        } else if covered > 0 {
            "partially_read"
        } else {
            "unread"
        };
        let conn = db.lock_conn();
        conn.execute(
            "UPDATE paste_documents SET status = ?2, trash_op_id = NULL,
             expires_at = ?3 WHERE id = ?1",
            params![
                paste_id,
                new_status,
                (Utc::now() + Duration::days(DEFAULT_TTL_DAYS)).to_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Move every active document past its `expires_at` into the trash.
    /// Documents whose file cannot be moved are left untouched (never delete
    /// when the state is uncertain). Returns the number expired.
    pub fn expire_overdue(&self, db: &Database) -> Result<usize> {
        let now = Utc::now().to_rfc3339();
        let docs = {
            let conn = db.lock_conn();
            let mut stmt = conn.prepare(&format!(
                "SELECT {} FROM paste_documents
                 WHERE status IN ('available','unread','partially_read','fully_read')
                   AND expires_at < ?1",
                Self::DOC_COLUMNS
            ))?;
            let rows = stmt
                .query_map(params![now], Self::row_to_doc)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };
        let mut count = 0;
        for doc in docs {
            match self.trash_doc(db, &doc, "expired") {
                Ok(_) => count += 1,
                Err(e) => {
                    eprintln!("[PasteVault] Failed to expire {}: {}", doc.id, e);
                }
            }
        }
        Ok(count)
    }

    /// Startup reconciliation: expire overdue documents and verify integrity
    /// of the remaining active ones. Missing/corrupt files are reported but
    /// their status is left unchanged — reads will fail with a clear error
    /// rather than silently losing data.
    pub fn reconcile(&self, db: &Database) -> Result<ReconcileReport> {
        let mut report = ReconcileReport::default();
        report.expired = self.expire_overdue(db)?;

        let docs = {
            let conn = db.lock_conn();
            let mut stmt = conn.prepare(&format!(
                "SELECT {} FROM paste_documents WHERE status IN ('available','unread','partially_read','fully_read')",
                Self::DOC_COLUMNS
            ))?;
            let docs = stmt
                .query_map([], Self::row_to_doc)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            docs
        };
        for doc in docs {
            let abs = match self.abs_path(&doc.storage_path) {
                Ok(p) => p,
                Err(_) => {
                    report.missing.push(doc.id.clone());
                    continue;
                }
            };
            if !abs.exists() {
                report.missing.push(doc.id.clone());
                continue;
            }
            match fs::read(&abs) {
                Ok(bytes) => {
                    if FileSafety::hash_bytes(&bytes) != doc.sha256 {
                        report.corrupt.push(doc.id.clone());
                    }
                }
                Err(_) => report.missing.push(doc.id.clone()),
            }
        }
        Ok(report)
    }

    /// Purge vault rows whose conversation no longer exists (orphan refs and
    /// documents). Documents themselves are kept — they may be re-linked.
    pub fn cleanup_orphan_refs(&self, db: &Database) -> Result<usize> {
        let conn = db.lock_conn();
        let n = conn.execute(
            "DELETE FROM paste_refs WHERE conversation_id NOT IN (SELECT id FROM conversations)",
            [],
        )?;
        Ok(n)
    }
}
