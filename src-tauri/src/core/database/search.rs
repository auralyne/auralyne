use super::*;

impl Database {
    /// Full-text search over messages, strictly scoped to one workspace.
    /// Returns conversation/message ids, titles, snippets and dates.
    pub fn search_workspace_messages(
        &self,
        workspace_id: i64,
        query: &str,
        limit: usize,
    ) -> Result<Vec<WorkspaceSearchHit>> {
        // Sanitize the query into safe FTS5 terms (alphanumeric tokens ANDed).
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
            .take(8)
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts_query = terms.join(" AND ");

        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.conversation_id, c.title, m.id, m.role, m.created_at,
                    snippet(messages_fts, 0, '<<', '>>', ' … ', 24) AS snippet
             FROM messages_fts
             JOIN messages m ON m.id = messages_fts.rowid
             JOIN conversations c ON c.id = m.conversation_id
             WHERE messages_fts MATCH ?1 AND c.workspace_id = ?2
             ORDER BY rank
             LIMIT ?3",
        )?;

        let rows = stmt
            .query_map(params![fts_query, workspace_id, limit as i64], |row| {
                let created_str: String = row.get(4)?;
                Ok(WorkspaceSearchHit {
                    conversation_id: row.get(0)?,
                    conversation_title: row.get(1)?,
                    message_id: row.get(2)?,
                    role: row.get(3)?,
                    snippet: row.get(5)?,
                    created_at: Self::ws_ts(&created_str),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Global conversation search: title substring OR full-text match on
    /// message content (messages_fts). Returns the same Conversation shape
    /// as get_conversations, most recently updated first.
    pub fn search_conversations(&self, query: &str, limit: usize) -> Result<Vec<Conversation>> {
        let q = query.trim();
        if q.is_empty() {
            return self.get_conversations();
        }

        // Same FTS5 term sanitization as the workspace search.
        let terms: Vec<String> = q
            .split_whitespace()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
            .take(8)
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect();
        let fts_query = terms.join(" AND ");

        let mut matched: std::collections::HashSet<i64> = std::collections::HashSet::new();
        {
            let conn = self.conn.lock().unwrap();
            // Title substring matches (SQLite LIKE is ASCII case-insensitive).
            {
                let like = format!("%{}%", q);
                let mut stmt = conn.prepare(
                    "SELECT id FROM conversations WHERE title LIKE ?1",
                )?;
                let rows = stmt.query_map(params![like], |r| r.get::<_, i64>(0))?;
                for id in rows.flatten() {
                    matched.insert(id);
                }
            }
            // Full-text matches on message content.
            if !fts_query.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT DISTINCT m.conversation_id
                     FROM messages_fts
                     JOIN messages m ON m.id = messages_fts.rowid
                     WHERE messages_fts MATCH ?1",
                )?;
                let rows = stmt.query_map(params![fts_query], |r| r.get::<_, i64>(0))?;
                for id in rows.flatten() {
                    matched.insert(id);
                }
            }
        }

        // Reuse get_conversations for the full row shape + ordering, then
        // retain matches. Conversation counts are modest; the previous stub
        // already loaded all of them on every keystroke anyway.
        let all = self.get_conversations()?;
        let mut out: Vec<Conversation> = all
            .into_iter()
            .filter(|c| matched.contains(&c.id))
            .collect();
        out.truncate(limit);
        Ok(out)
    }

    /// Rebuild the entire messages_fts index from the messages table.
    /// Used for maintenance and after any suspected desynchronization.
    pub fn rebuild_messages_fts(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("INSERT INTO messages_fts(messages_fts) VALUES('rebuild')", [])?;
        Ok(())
    }

    // ----- Inter-conversation access (workspace tools) -----

    /// Resolve a chat inside a workspace by numeric id or (unique,
    /// case-insensitive) title. Returns None when absent or ambiguous.
    pub fn find_workspace_chat(
        &self,
        workspace_id: i64,
        chat_ref: &str,
    ) -> Result<Option<Conversation>> {
        let chats = self.get_workspace_chats(workspace_id)?;
        let r = chat_ref.trim();
        if let Ok(id) = r.parse::<i64>() {
            return Ok(chats.into_iter().find(|c| c.id == id));
        }
        let lower = r.to_lowercase();
        let exact: Vec<&Conversation> = chats
            .iter()
            .filter(|c| c.title.to_lowercase() == lower)
            .collect();
        if exact.len() == 1 {
            return Ok(exact.into_iter().next().map(|c| c.clone()));
        }
        // Unique substring fallback.
        let partial: Vec<&Conversation> = chats
            .iter()
            .filter(|c| c.title.to_lowercase().contains(&lower))
            .collect();
        if partial.len() == 1 {
            return Ok(partial.into_iter().next().map(|c| c.clone()));
        }
        Ok(None)
    }

    /// Bounded message read for cross-conversation tools: returns at most
    /// `limit` messages starting at `offset` (0-based, chronological).
    /// Content is truncated per-message to keep tool results inside the
    /// context budget.
    pub fn get_messages_bounded(
        &self,
        conversation_id: i64,
        offset: usize,
        limit: usize,
        max_chars_per_message: usize,
    ) -> Result<(Vec<Message>, usize)> {
        let conn = self.conn.lock().unwrap();
        let total: usize = conn.query_row(
            "SELECT COUNT(*) FROM messages WHERE conversation_id = ?1",
            params![conversation_id],
            |r| r.get::<_, i64>(0),
        )? as usize;

        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, reasoning_content, tool_call_id, rating, created_at
             FROM messages WHERE conversation_id = ?1 ORDER BY id ASC LIMIT ?2 OFFSET ?3",
        )?;
        let messages = stmt
            .query_map(params![conversation_id, limit as i64, offset as i64], |row| {
                let created_str: String = row.get(7)?;
                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                let mut content: String = row.get(3)?;
                if content.chars().count() > max_chars_per_message {
                    let truncated: String = content.chars().take(max_chars_per_message).collect();
                    content = format!("{}… [truncated]", truncated);
                }
                Ok(Message {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    role: row.get(2)?,
                    content,
                    reasoning_content: row.get(4)?,
                    tool_call_id: row.get(5)?,
                    rating: row.get(6)?,
                    created_at,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((messages, total))
    }

    /// Latest (highest-version, non-replaced) summary for a conversation,
    /// returned as raw JSON text for tool output.
    pub fn get_latest_summary_text(&self, conversation_id: i64) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT summary FROM conversation_summaries
             WHERE conversation_id = ?1 AND replaced_at IS NULL
             ORDER BY summary_version DESC LIMIT 1",
        )?;
        let result = stmt.query_row(params![conversation_id], |row| row.get::<_, String>(0));
        match result {
            Ok(s) => Ok(Some(s)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Delete a conversation and every row scoped to it.
    ///
    /// NOTE: `PRAGMA foreign_keys` is intentionally NOT enabled globally —
    /// the ON DELETE CASCADE clauses are decorative, so cleanup is explicit
    /// and transactional here. messages_fts entries are removed by the
    /// messages_fts_ad trigger when the messages themselves are deleted.
    pub fn delete_conversation(&self, id: i64) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // messages_fts rows are removed by the messages_fts_ad trigger when
        // messages are deleted below — deleting them manually first would
        // make the trigger's FTS5 'delete' command hit an already-removed
        // entry and corrupt the index.
        tx.execute("DELETE FROM tool_calls WHERE conversation_id = ?1", params![id])?;
        tx.execute("DELETE FROM attachments WHERE conversation_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM conversation_projects WHERE conversation_id = ?1",
            params![id],
        )?;
        // conversation_metadata.current_summary_id -> conversation_summaries
        // is NO ACTION, and conversation_summaries.replaced_by_id is a
        // self-reference: break both links before deleting the summaries.
        tx.execute(
            "UPDATE conversation_metadata SET current_summary_id = NULL WHERE current_summary_id IN (SELECT id FROM conversation_summaries WHERE conversation_id = ?1)",
            params![id],
        )?;
        tx.execute(
            "UPDATE conversation_summaries SET replaced_by_id = NULL WHERE replaced_by_id IN (SELECT id FROM conversation_summaries WHERE conversation_id = ?1)",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM conversation_summaries WHERE conversation_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM conversation_metadata WHERE conversation_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM task_state WHERE conversation_id = ?1", params![id])?;
        tx.execute("DELETE FROM paste_refs WHERE conversation_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM paste_read_ranges WHERE conversation_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM conversation_skills WHERE conversation_id = ?1",
            params![id],
        )?;
        // Workspace knowledge keeps its rows but loses the dead source link.
        tx.execute(
            "UPDATE workspace_memory SET source_conversation_id = NULL, source_message_id = NULL, updated_at = ?2 WHERE source_conversation_id = ?1",
            params![id, Utc::now().to_rfc3339()],
        )?;
        tx.execute(
            "UPDATE workspace_memory_proposals SET source_conversation_id = NULL, source_message_id = NULL WHERE source_conversation_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM messages WHERE conversation_id = ?1", params![id])?;
        tx.execute(
            "UPDATE inference_metrics SET conversation_id = NULL WHERE conversation_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        tx.commit()?;

        Ok(())
    }

    /// Delete every conversation. Returns the number removed.
    pub fn delete_all_conversations(&self) -> Result<usize> {
        let ids: Vec<i64> = {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn.prepare("SELECT id FROM conversations")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let count = ids.len();
        for id in ids {
            self.delete_conversation(id)?;
        }
        Ok(count)
    }

    /// Delete conversations whose `updated_at` is older than `retention_days`.
    /// `except_id` spares one conversation (e.g. the one currently open).
    /// Returns the number removed. `retention_days <= 0` disables the purge.
    pub fn purge_old_conversations(
        &self,
        retention_days: i32,
        except_id: Option<i64>,
    ) -> Result<usize> {
        if retention_days <= 0 {
            return Ok(0);
        }
        let cutoff = (Utc::now() - chrono::Duration::days(retention_days as i64)).to_rfc3339();
        let ids: Vec<i64> = {
            let conn = self.conn.lock().unwrap();
            // Pinned conversations are exempt: pinning means "keep this".
            let sql = if except_id.is_some() {
                "SELECT id FROM conversations WHERE updated_at < ?1 AND id != ?2 AND COALESCE(pinned, 0) = 0"
            } else {
                "SELECT id FROM conversations WHERE updated_at < ?1 AND COALESCE(pinned, 0) = 0"
            };
            let mut stmt = conn.prepare(sql)?;
            let ids = if let Some(ex) = except_id {
                stmt.query_map(params![cutoff, ex], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<i64>>>()?
            } else {
                stmt.query_map(params![cutoff], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<i64>>>()?
            };
            ids
        };
        let count = ids.len();
        for id in ids {
            self.delete_conversation(id)?;
        }
        Ok(count)
    }



    // --- Task State Management ---
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Database {
        Database::new(std::path::PathBuf::from(":memory:")).expect("in-memory db")
    }

    #[test]
    fn search_conversations_matches_title_and_message_content() {
        let db = mem_db();
        let c1 = db.create_conversation("Rust debugging", "m").unwrap();
        let c2 = db.create_conversation("Gardening tips", "m").unwrap();
        let c3 = db.create_conversation("Misc", "m").unwrap();
        db.add_message(c1, "user", "how do I fix borrow checker errors", None)
            .unwrap();
        db.add_message(c2, "user", "when to plant tomatoes", None).unwrap();
        db.add_message(c3, "user", "tell me about compilers", None).unwrap();

        // Title match.
        let hits = db.search_conversations("rust", 50).unwrap();
        assert!(hits.iter().any(|c| c.id == c1), "title match missing");
        assert!(!hits.iter().any(|c| c.id == c3), "unrelated conv matched");

        // Content (FTS) match: 'tomatoes' appears only in c2's message.
        let hits = db.search_conversations("tomatoes", 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, c2);

        // Multi-term AND.
        let hits = db.search_conversations("plant tomatoes", 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, c2);

        // Empty query returns everything (legacy behaviour).
        let hits = db.search_conversations("   ", 50).unwrap();
        assert_eq!(hits.len(), 3);

        // No match -> empty.
        let hits = db.search_conversations("zzzznope", 50).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn purge_old_conversations_spares_pinned() {
        let db = Database::new(std::path::PathBuf::from(":memory:")).expect("db");
        let old = db.create_conversation("old", "m").unwrap();
        let pinned = db.create_conversation("pinned", "m").unwrap();
        // Age both beyond any retention window.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE conversations SET updated_at = '2000-01-01T00:00:00Z' WHERE id IN (?1, ?2)",
                params![old, pinned],
            )
            .unwrap();
        }
        db.set_conversation_pinned(pinned, true).unwrap();

        let n = db.purge_old_conversations(30, None).unwrap();
        assert_eq!(n, 1, "only the unpinned old chat should be purged");
        assert!(db.get_conversation(old).unwrap().is_none());
        assert!(db.get_conversation(pinned).unwrap().is_some());
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn pinned_conversations_sort_first() {
        let db = Database::new(std::path::PathBuf::from(":memory:")).expect("db");
        let c1 = db.create_conversation("first", "m").unwrap();
        let c2 = db.create_conversation("second", "m").unwrap();
        let c3 = db.create_conversation("third", "m").unwrap();
        // Message activity makes c3 the most recent.
        db.add_message(c3, "user", "hi", None).unwrap();

        let all = db.get_conversations().unwrap();
        assert_eq!(all[0].id, c3, "most recent first before pinning");

        db.set_conversation_pinned(c1, true).unwrap();
        let all = db.get_conversations().unwrap();
        assert_eq!(all[0].id, c1, "pinned conversation must sort first");
        assert!(all[0].pinned);
        assert_eq!(all[1].id, c3, "recency preserved among unpinned");

        db.set_conversation_pinned(c1, false).unwrap();
        let all = db.get_conversations().unwrap();
        assert_eq!(all[0].id, c3);
        assert!(!all.iter().any(|c| c.pinned));

        // Workspace chats honor the same ordering.
        let ws = db.create_workspace("w", "", "", "", "").unwrap();
        db.move_conversation_to_workspace(c2, Some(ws)).unwrap();
        db.set_conversation_pinned(c2, true).unwrap();
        let chats = db.get_workspace_chats(ws).unwrap();
        assert_eq!(chats[0].id, c2);
        assert!(chats[0].pinned);
        let _ = c1;
    }
}

#[cfg(test)]
mod duplicate_tests {
    use super::*;

    #[test]
    fn duplicate_copies_messages_and_metadata() {
        let db = Database::new(std::path::PathBuf::from(":memory:")).expect("db");
        let src = db.create_conversation("Original", "m1").unwrap();
        db.add_message(src, "user", "hello", Some("thinking")).unwrap();
        db.add_message_with_tool_call_id(src, "assistant", "hi there", None, Some("call_1"))
            .unwrap();
        db.add_message_with_tool_call_id(src, "tool", "tool output", None, Some("call_1"))
            .unwrap();
        db.set_conversation_pinned(src, true).unwrap();

        let copy = db.duplicate_conversation(src, "Original (copy)").unwrap();
        assert_ne!(copy, src);

        let conv = db.get_conversation(copy).unwrap().unwrap();
        assert_eq!(conv.title, "Original (copy)");
        assert_eq!(conv.model, "m1");
        assert!(!conv.pinned, "fork must not inherit the pin");

        let msgs = db.get_messages(copy).unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0].role, "user");
        assert_eq!(msgs[0].reasoning_content.as_deref(), Some("thinking"));
        assert_eq!(msgs[1].tool_call_id.as_deref(), Some("call_1"));
        assert_eq!(msgs[2].role, "tool");

        // Source untouched.
        assert_eq!(db.get_messages(src).unwrap().len(), 3);
    }
}

impl Database {
    /// Aggregate token usage for one conversation: completed inference
    /// runs only. Returns (runs, prompt_tokens, generated_tokens).
    pub fn conversation_token_stats(&self, conversation_id: i64) -> Result<(i64, i64, i64)> {
        let conn = self.conn.lock().unwrap();
        let row = conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(prompt_tokens), 0),
                    COALESCE(SUM(generated_tokens), 0)
             FROM inference_metrics
             WHERE conversation_id = ?1 AND status = 'completed'",
            params![conversation_id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
        )?;
        Ok(row)
    }
}
