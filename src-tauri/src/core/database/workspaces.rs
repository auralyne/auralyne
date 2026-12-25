use super::*;

impl Database {
    pub(crate) fn ws_ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    }

    pub(crate) fn workspace_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Workspace> {
        let created_str: String = row.get(6)?;
        let updated_str: String = row.get(7)?;
        let archived_str: Option<String> = row.get(8)?;
        Ok(Workspace {
            id: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
            instructions: row.get(3)?,
            icon: row.get(4)?,
            color: row.get(5)?,
            created_at: Self::ws_ts(&created_str),
            updated_at: Self::ws_ts(&updated_str),
            archived_at: archived_str.map(|s| Self::ws_ts(&s)),
            default_model: row.get(9)?,
        })
    }

    const WORKSPACE_COLS: &'static str =
        "id, name, description, instructions, icon, color, created_at, updated_at, archived_at, default_model";
    // Prefixed variant for queries that JOIN workspaces with another table
    // (conversations also has id/created_at/updated_at -> ambiguous otherwise).
    const WORKSPACE_COLS_W: &'static str =
        "w.id, w.name, w.description, w.instructions, w.icon, w.color, w.created_at, w.updated_at, w.archived_at, w.default_model";

    pub fn create_workspace(
        &self,
        name: &str,
        description: &str,
        instructions: &str,
        icon: &str,
        color: &str,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspaces (name, description, instructions, icon, color, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![name, description, instructions, icon, color, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn get_workspace(&self, id: i64) -> Result<Option<Workspace>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM workspaces WHERE id = ?1",
            Self::WORKSPACE_COLS
        ))?;
        let result = stmt.query_row(params![id], Self::workspace_from_row);
        match result {
            Ok(ws) => Ok(Some(ws)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn get_all_workspaces(&self, include_archived: bool) -> Result<Vec<Workspace>> {
        let conn = self.conn.lock().unwrap();
        let sql = if include_archived {
            format!(
                "SELECT {} FROM workspaces ORDER BY archived_at IS NOT NULL, updated_at DESC",
                Self::WORKSPACE_COLS
            )
        } else {
            format!(
                "SELECT {} FROM workspaces WHERE archived_at IS NULL ORDER BY updated_at DESC",
                Self::WORKSPACE_COLS
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], Self::workspace_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Partial update: `None` fields keep their current value.
    /// `default_model`: None = keep, Some("") = clear, Some(name) = set.
    pub fn update_workspace(
        &self,
        id: i64,
        name: Option<&str>,
        description: Option<&str>,
        instructions: Option<&str>,
        icon: Option<&str>,
        color: Option<&str>,
        default_model: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE workspaces SET
                name = COALESCE(?2, name),
                description = COALESCE(?3, description),
                instructions = COALESCE(?4, instructions),
                icon = COALESCE(?5, icon),
                color = COALESCE(?6, color),
                default_model = CASE WHEN ?8 IS NULL THEN default_model
                                     WHEN ?8 = '' THEN NULL ELSE ?8 END,
                updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                name,
                description,
                instructions,
                icon,
                color,
                Utc::now().to_rfc3339(),
                default_model
            ],
        )?;
        Ok(())
    }

    /// Apply a model to every chat of the workspace (used when the
    /// workspace default model is set so it runs "all the time").
    pub fn update_workspace_chats_model(&self, workspace_id: i64, model: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET model = ?2, updated_at = ?3 WHERE workspace_id = ?1",
            params![workspace_id, model, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn archive_workspace(&self, id: i64, archived: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE workspaces SET archived_at = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, if archived { Some(now.as_str()) } else { None }, now],
        )?;
        Ok(())
    }

    /// Delete a workspace AND all its conversations (with their messages,
    /// attachments, tool calls, task state and paste references), the same
    /// cleanup delete_conversation performs. Workspace-scoped knowledge and
    /// folder/file links are removed. Transactional: either everything
    /// happens or nothing does.
    pub fn delete_workspace(&self, id: i64) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // Chat ids are needed before deleting the conversations rows.
        let chat_ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM conversations WHERE workspace_id = ?1")?;
            let rows = stmt
                .query_map(params![id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        for chat_id in &chat_ids {
            // messages_fts rows are removed by the messages_fts_ad trigger
            // when messages are deleted below.
            tx.execute("DELETE FROM tool_calls WHERE conversation_id = ?1", params![chat_id])?;
            tx.execute("DELETE FROM attachments WHERE conversation_id = ?1", params![chat_id])?;
            tx.execute(
                "DELETE FROM conversation_projects WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            // conversation_metadata.current_summary_id and
            // conversation_summaries.replaced_by_id are NO ACTION FKs —
            // null them before deleting the summaries.
            tx.execute(
                "UPDATE conversation_metadata SET current_summary_id = NULL WHERE current_summary_id IN (SELECT id FROM conversation_summaries WHERE conversation_id = ?1)",
                params![chat_id],
            )?;
            tx.execute(
                "UPDATE conversation_summaries SET replaced_by_id = NULL WHERE replaced_by_id IN (SELECT id FROM conversation_summaries WHERE conversation_id = ?1)",
                params![chat_id],
            )?;
            tx.execute(
                "DELETE FROM conversation_summaries WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            tx.execute(
                "DELETE FROM conversation_metadata WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            tx.execute("DELETE FROM task_state WHERE conversation_id = ?1", params![chat_id])?;
            tx.execute("DELETE FROM paste_refs WHERE conversation_id = ?1", params![chat_id])?;
            tx.execute(
                "DELETE FROM paste_read_ranges WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            tx.execute(
                "DELETE FROM conversation_skills WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            tx.execute("DELETE FROM messages WHERE conversation_id = ?1", params![chat_id])?;
            tx.execute(
                "UPDATE inference_metrics SET conversation_id = NULL WHERE conversation_id = ?1",
                params![chat_id],
            )?;
            tx.execute("DELETE FROM conversations WHERE id = ?1", params![chat_id])?;
        }

        tx.execute("DELETE FROM workspace_projects WHERE workspace_id = ?1", params![id])?;
        tx.execute("DELETE FROM workspace_memory WHERE workspace_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM workspace_memory_proposals WHERE workspace_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM workspace_files WHERE workspace_id = ?1", params![id])?;
        tx.execute("DELETE FROM workspaces WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Workspace a conversation belongs to, if any.
    pub fn get_workspace_for_conversation(
        &self,
        conversation_id: i64,
    ) -> Result<Option<Workspace>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM workspaces w
             INNER JOIN conversations c ON c.workspace_id = w.id
             WHERE c.id = ?1",
            Self::WORKSPACE_COLS_W
        ))?;
        let result = stmt.query_row(params![conversation_id], Self::workspace_from_row);
        match result {
            Ok(ws) => Ok(Some(ws)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Create a chat inside a workspace. The workspace's shared folders are
    /// linked to the conversation so file tools work immediately; tools are
    /// enabled when at least one folder is shared.
    pub fn create_workspace_chat(
        &self,
        workspace_id: i64,
        title: &str,
        model: &str,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT INTO conversations (title, model, created_at, updated_at, tools_enabled, workspace_id)
             VALUES (?1, ?2, ?3, ?3, 0, ?4)",
            params![title, model, now, workspace_id],
        )?;
        let conv_id = tx.last_insert_rowid();

        // Share the workspace's folders with the new chat.
        let folders: Vec<i64> = {
            let mut stmt = tx.prepare(
                "SELECT project_id FROM workspace_projects WHERE workspace_id = ?1",
            )?;
            let rows = stmt
                .query_map(params![workspace_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        // Workspace chats always get tools enabled: even without shared
        // folders they have the cross-conversation workspace tools.
        for pid in &folders {
            tx.execute(
                "INSERT OR IGNORE INTO conversation_projects (conversation_id, project_id, created_at)
                 VALUES (?1, ?2, ?3)",
                params![conv_id, pid, now],
            )?;
        }
        tx.execute(
            "UPDATE conversations SET tools_enabled = 1 WHERE id = ?1",
            params![conv_id],
        )?;

        tx.commit()?;
        Ok(conv_id)
    }

    /// All chats belonging to a workspace, most recently updated first.
    pub fn get_workspace_chats(&self, workspace_id: i64) -> Result<Vec<Conversation>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT c.id, c.title, c.model, c.created_at, c.updated_at, c.tools_enabled,
                    (SELECT COUNT(*) FROM conversation_projects cp WHERE cp.conversation_id = c.id) AS project_count,
                    (SELECT COUNT(*) FROM attachments a WHERE a.conversation_id = c.id)
                  + (SELECT COUNT(*) FROM paste_documents pd WHERE pd.status != 'trashed'
                      AND (pd.pending_conversation_id = c.id
                           OR EXISTS(SELECT 1 FROM paste_refs pr WHERE pr.paste_id = pd.id AND pr.conversation_id = c.id))) AS file_count,
                    c.workspace_id,
                    (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count,
                    c.pinned
             FROM conversations c
             WHERE c.workspace_id = ?1
             ORDER BY c.pinned DESC, c.updated_at DESC",
        )?;

        let conversations = stmt
            .query_map(params![workspace_id], |row| {
                let created_str: String = row.get(3)?;
                let updated_str: String = row.get(4)?;
                let tools_enabled: i64 = row.get(5)?;

                Ok(Conversation {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model: row.get(2)?,
                    created_at: Self::ws_ts(&created_str),
                    updated_at: Self::ws_ts(&updated_str),
                    tools_enabled: tools_enabled != 0,
                    project_count: row.get(6).unwrap_or(0),
                    file_count: row.get(7).unwrap_or(0),
                    workspace_id: row.get(8).unwrap_or(None),
                    message_count: row.get(9).unwrap_or(0),
                    pinned: row.get::<_, i64>(10).unwrap_or(0) != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(conversations)
    }

    /// Pin or unpin a conversation. Pinned chats sort first in the sidebar.
    pub fn set_conversation_pinned(&self, id: i64, pinned: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET pinned = ?1 WHERE id = ?2",
            params![if pinned { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    /// Attach a conversation to a workspace, or detach it with `None`.
    /// FTS entries are untouched: search isolation is resolved through
    /// conversations.workspace_id at query time.
    pub fn move_conversation_to_workspace(
        &self,
        conversation_id: i64,
        workspace_id: Option<i64>,
    ) -> Result<()> {
        if let Some(ws_id) = workspace_id {
            if self.get_workspace(ws_id)?.is_none() {
                return Err(anyhow::anyhow!("Workspace {} not found", ws_id));
            }
        }
        let conn = self.conn.lock().unwrap();
        // Moving into a workspace grants the cross-conversation tools;
        // shared workspace folders are also linked so file tools resolve.
        if let Some(ws_id) = workspace_id {
            conn.execute(
                "UPDATE conversations SET workspace_id = ?2, tools_enabled = 1, updated_at = ?3 WHERE id = ?1",
                params![conversation_id, ws_id, Utc::now().to_rfc3339()],
            )?;
            let folders: Vec<i64> = conn
                .prepare("SELECT project_id FROM workspace_projects WHERE workspace_id = ?1")?
                .query_map(params![ws_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let now = Utc::now().to_rfc3339();
            for pid in folders {
                conn.execute(
                    "INSERT OR IGNORE INTO conversation_projects (conversation_id, project_id, created_at)
                     VALUES (?1, ?2, ?3)",
                    params![conversation_id, pid, now],
                )?;
            }
        } else {
            conn.execute(
                "UPDATE conversations SET workspace_id = NULL, updated_at = ?2 WHERE id = ?1",
                params![conversation_id, Utc::now().to_rfc3339()],
            )?;
        }
        Ok(())
    }

    pub fn update_workspace_instructions(
        &self,
        workspace_id: i64,
        instructions: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE workspaces SET instructions = ?2, updated_at = ?3 WHERE id = ?1",
            params![workspace_id, instructions, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    // ----- Workspace folders (shared physical projects) -----

    pub fn link_workspace_project(&self, workspace_id: i64, project_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let ws_exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
                params![workspace_id],
                |r| r.get::<_, i64>(0),
            )?
            > 0;
        let proj_exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get::<_, i64>(0),
            )?
            > 0;
        if !ws_exists {
            return Err(anyhow::anyhow!("Workspace {} not found", workspace_id));
        }
        if !proj_exists {
            return Err(anyhow::anyhow!("Project {} not found", project_id));
        }
        conn.execute(
            "INSERT OR IGNORE INTO workspace_projects (workspace_id, project_id, created_at)
             VALUES (?1, ?2, ?3)",
            params![workspace_id, project_id, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn unlink_workspace_project(&self, workspace_id: i64, project_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM workspace_projects WHERE workspace_id = ?1 AND project_id = ?2",
            params![workspace_id, project_id],
        )?;
        Ok(())
    }

    /// Folder projects shared by a workspace.
    pub fn get_workspace_projects(&self, workspace_id: i64) -> Result<Vec<Project>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.root_path, p.created_at, p.last_accessed_at, p.is_active
             FROM projects p
             INNER JOIN workspace_projects wp ON p.id = wp.project_id
             WHERE wp.workspace_id = ?1
             ORDER BY wp.created_at ASC",
        )?;
        let projects = stmt
            .query_map(params![workspace_id], |row| {
                let created_str: String = row.get(3)?;
                let last_accessed_str: String = row.get(4)?;
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    root_path: row.get(2)?,
                    created_at: Self::ws_ts(&created_str),
                    last_accessed_at: Self::ws_ts(&last_accessed_str),
                    is_active: row.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(projects)
    }

    // ----- Workspace files (shared documents readable by all chats) -----

    pub(crate) fn workspace_file_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceFile> {
        let created_str: String = row.get(8)?;
        Ok(WorkspaceFile {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            original_name: row.get(2)?,
            file_path: row.get(3)?,
            mime_type: row.get(4)?,
            extension: row.get(5)?,
            size_bytes: row.get(6)?,
            sha256: row.get(7)?,
            created_at: Self::ws_ts(&created_str),
        })
    }

    const WORKSPACE_FILE_COLS: &'static str =
        "id, workspace_id, original_name, file_path, mime_type, extension, size_bytes, sha256, created_at";

    pub fn add_workspace_file(&self, file: &WorkspaceFile) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workspace_files
                (id, workspace_id, original_name, file_path, mime_type, extension, size_bytes, sha256, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                &file.id,
                file.workspace_id,
                &file.original_name,
                &file.file_path,
                &file.mime_type,
                &file.extension,
                file.size_bytes,
                &file.sha256,
                file.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn get_workspace_files(&self, workspace_id: i64) -> Result<Vec<WorkspaceFile>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM workspace_files WHERE workspace_id = ?1 ORDER BY created_at ASC",
            Self::WORKSPACE_FILE_COLS
        ))?;
        let files = stmt
            .query_map(params![workspace_id], Self::workspace_file_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(files)
    }

    /// Find a workspace file by id or (case-insensitive) original name.
    /// Returns an error when the reference is ambiguous.
    pub fn find_workspace_file(
        &self,
        workspace_id: i64,
        reference: &str,
    ) -> Result<Option<WorkspaceFile>> {
        let files = self.get_workspace_files(workspace_id)?;
        let reference = reference.trim();
        // Exact id first, then exact name, then unique substring match.
        if let Some(f) = files.iter().find(|f| f.id == reference) {
            return Ok(Some(f.clone()));
        }
        let by_name: Vec<&WorkspaceFile> = files
            .iter()
            .filter(|f| f.original_name.eq_ignore_ascii_case(reference))
            .collect();
        if by_name.len() == 1 {
            return Ok(Some(by_name[0].clone()));
        }
        if by_name.len() > 1 {
            return Err(anyhow::anyhow!(
                "Multiple workspace files named '{}' — use the file id instead",
                reference
            ));
        }
        let needle = reference.to_lowercase();
        let partial: Vec<WorkspaceFile> = files
            .into_iter()
            .filter(|f| f.original_name.to_lowercase().contains(&needle))
            .collect();
        match partial.len() {
            0 => Ok(None),
            1 => Ok(Some(partial.into_iter().next().unwrap())),
            _ => Err(anyhow::anyhow!(
                "Ambiguous file reference '{}' — several workspace files match",
                reference
            )),
        }
    }

    pub fn delete_workspace_file(&self, file_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workspace_files WHERE id = ?1", params![file_id])?;
        Ok(())
    }

    // ----- Workspace memory -----
}
