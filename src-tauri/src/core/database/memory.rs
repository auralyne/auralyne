use super::*;

impl Database {
    pub(crate) fn memory_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceMemory> {
        let created_str: String = row.get(9)?;
        let updated_str: String = row.get(10)?;
        Ok(WorkspaceMemory {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            memory_key: row.get(2)?,
            category: row.get(3)?,
            content: row.get(4)?,
            confidence: row.get(5)?,
            source_conversation_id: row.get(6)?,
            source_message_id: row.get(7)?,
            status: row.get(8)?,
            created_at: Self::ws_ts(&created_str),
            updated_at: Self::ws_ts(&updated_str),
        })
    }

    const MEMORY_COLS: &'static str =
        "id, workspace_id, memory_key, category, content, confidence, source_conversation_id, source_message_id, status, created_at, updated_at";

    /// Insert or update a memory entry keyed by (workspace_id, memory_key).
    ///
    /// Status rules (conflict-aware):
    /// - 'confirmed' is NEVER set through this path — confirmation requires
    ///   `set_workspace_memory_status` (explicit user action) or approval of
    ///   a memory proposal. An attempted 'confirmed' is stored as 'proposed'.
    /// - An already 'confirmed' entry is never demoted by a later upsert.
    pub fn upsert_workspace_memory(
        &self,
        workspace_id: i64,
        memory_key: &str,
        category: &str,
        content: &str,
        confidence: &str,
        source_conversation_id: Option<i64>,
        source_message_id: Option<i64>,
        status: &str,
    ) -> Result<i64> {
        let status = if status == "confirmed" { "proposed" } else { status };
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspace_memory
                (workspace_id, memory_key, category, content, confidence,
                 source_conversation_id, source_message_id, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT(workspace_id, memory_key) DO UPDATE SET
                category = excluded.category,
                content = excluded.content,
                confidence = excluded.confidence,
                source_conversation_id = COALESCE(excluded.source_conversation_id, workspace_memory.source_conversation_id),
                source_message_id = COALESCE(excluded.source_message_id, workspace_memory.source_message_id),
                status = CASE WHEN workspace_memory.status = 'confirmed'
                              THEN 'confirmed' ELSE excluded.status END,
                updated_at = excluded.updated_at",
            params![
                workspace_id, memory_key, category, content, confidence,
                source_conversation_id, source_message_id, status, now
            ],
        )?;
        let id: i64 = conn.query_row(
            "SELECT id FROM workspace_memory WHERE workspace_id = ?1 AND memory_key = ?2",
            params![workspace_id, memory_key],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn list_workspace_memory(
        &self,
        workspace_id: i64,
        include_obsolete: bool,
    ) -> Result<Vec<WorkspaceMemory>> {
        let conn = self.conn.lock().unwrap();
        let sql = if include_obsolete {
            format!(
                "SELECT {} FROM workspace_memory WHERE workspace_id = ?1 ORDER BY status, updated_at DESC",
                Self::MEMORY_COLS
            )
        } else {
            format!(
                "SELECT {} FROM workspace_memory WHERE workspace_id = ?1 AND status != 'obsolete' ORDER BY status, updated_at DESC",
                Self::MEMORY_COLS
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![workspace_id], Self::memory_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Explicit status transition — the only way a memory becomes
    /// 'confirmed' or 'obsolete'. Never called implicitly by AI writes.
    pub fn set_workspace_memory_status(&self, memory_id: i64, status: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE workspace_memory SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![memory_id, status, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn delete_workspace_memory(&self, memory_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workspace_memory WHERE id = ?1", params![memory_id])?;
        Ok(())
    }

    /// Case-insensitive substring search over memory keys and content.
    /// Returns up to `limit` entries, confirmed first.
    pub fn search_workspace_memory(
        &self,
        workspace_id: i64,
        query: &str,
        limit: usize,
    ) -> Result<Vec<WorkspaceMemory>> {
        let conn = self.conn.lock().unwrap();
        let like = format!("%{}%", query.replace('%', "").replace('_', ""));
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM workspace_memory
             WHERE workspace_id = ?1 AND status != 'obsolete'
               AND (content LIKE ?2 OR memory_key LIKE ?2)
             ORDER BY CASE status WHEN 'confirmed' THEN 0 WHEN 'proposed' THEN 1 ELSE 2 END,
                      updated_at DESC
             LIMIT ?3",
            Self::MEMORY_COLS
        ))?;
        let rows = stmt
            .query_map(params![workspace_id, like, limit as i64], Self::memory_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ----- Memory proposals -----

    pub(crate) fn proposal_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceMemoryProposal> {
        let created_str: String = row.get(8)?;
        Ok(WorkspaceMemoryProposal {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            memory_key: row.get(2)?,
            category: row.get(3)?,
            content: row.get(4)?,
            source_conversation_id: row.get(5)?,
            source_message_id: row.get(6)?,
            status: row.get(7)?,
            created_at: Self::ws_ts(&created_str),
        })
    }

    pub fn add_workspace_memory_proposal(
        &self,
        workspace_id: i64,
        memory_key: Option<&str>,
        category: &str,
        content: &str,
        source_conversation_id: Option<i64>,
        source_message_id: Option<i64>,
    ) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspace_memory_proposals
                (workspace_id, memory_key, category, content, source_conversation_id, source_message_id, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7)",
            params![
                workspace_id, memory_key, category, content,
                source_conversation_id, source_message_id, Utc::now().to_rfc3339()
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_workspace_memory_proposals(
        &self,
        workspace_id: i64,
        pending_only: bool,
    ) -> Result<Vec<WorkspaceMemoryProposal>> {
        let conn = self.conn.lock().unwrap();
        let sql = if pending_only {
            "SELECT id, workspace_id, memory_key, category, content, source_conversation_id, source_message_id, status, created_at
             FROM workspace_memory_proposals WHERE workspace_id = ?1 AND status = 'pending' ORDER BY created_at DESC"
        } else {
            "SELECT id, workspace_id, memory_key, category, content, source_conversation_id, source_message_id, status, created_at
             FROM workspace_memory_proposals WHERE workspace_id = ?1 ORDER BY created_at DESC"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt
            .query_map(params![workspace_id], Self::proposal_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Approve a proposal: it becomes a confirmed memory entry (the user
    /// explicitly validated it). Rejecting only marks the proposal.
    pub fn resolve_workspace_memory_proposal(
        &self,
        proposal_id: i64,
        approve: bool,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let proposal = conn
            .query_row(
                "SELECT workspace_id, memory_key, category, content, source_conversation_id, source_message_id
                 FROM workspace_memory_proposals WHERE id = ?1",
                params![proposal_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                    ))
                },
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    anyhow::anyhow!("Proposal {} not found", proposal_id)
                }
                other => anyhow::anyhow!(other),
            })?;

        if approve {
            let key = proposal
                .1
                .clone()
                .unwrap_or_else(|| format!("proposal-{}", proposal_id));
            conn.execute(
                "INSERT INTO workspace_memory
                    (workspace_id, memory_key, category, content, confidence,
                     source_conversation_id, source_message_id, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'medium', ?5, ?6, 'confirmed', ?7, ?7)
                 ON CONFLICT(workspace_id, memory_key) DO UPDATE SET
                    content = excluded.content,
                    category = excluded.category,
                    source_conversation_id = COALESCE(excluded.source_conversation_id, workspace_memory.source_conversation_id),
                    source_message_id = COALESCE(excluded.source_message_id, workspace_memory.source_message_id),
                    updated_at = excluded.updated_at",
                params![
                    proposal.0, key, proposal.2, proposal.3, proposal.4, proposal.5,
                    Utc::now().to_rfc3339()
                ],
            )?;
            conn.execute(
                "UPDATE workspace_memory_proposals SET status = 'approved' WHERE id = ?1",
                params![proposal_id],
            )?;
        } else {
            conn.execute(
                "UPDATE workspace_memory_proposals SET status = 'rejected' WHERE id = ?1",
                params![proposal_id],
            )?;
        }
        Ok(())
    }

    // ----- Cross-conversation FTS search -----
}
