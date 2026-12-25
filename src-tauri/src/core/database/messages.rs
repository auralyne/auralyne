use super::*;

impl Database {
    pub fn save_summary(
        &self,
        conversation_id: i64,
        summary: &crate::conversation_summary::ConversationSummary,
        message_range: &crate::conversation_summary::MessageRange,
        tokens_estimate: usize,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        let summary_json = serde_json::to_string(summary)
            .map_err(|e| anyhow::anyhow!("Failed to serialize summary: {}", e))?;

        // Get next version number
        let mut stmt = conn.prepare(
            "SELECT COALESCE(MAX(summary_version), 0) + 1 FROM conversation_summaries WHERE conversation_id = ?1"
        )?;
        let next_version: i64 = stmt.query_row(params![conversation_id], |row| row.get(0))?;

        conn.execute(
            "INSERT INTO conversation_summaries 
             (conversation_id, summary, summary_version, covered_message_id_start, covered_message_id_end, summary_tokens_estimate, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                conversation_id,
                summary_json,
                next_version,
                message_range.start_id,
                message_range.end_id,
                tokens_estimate,
                now,
            ],
        )?;

        let summary_id = conn.last_insert_rowid();

        // Update conversation metadata
        conn.execute(
            "INSERT INTO conversation_metadata (conversation_id, current_summary_id, total_compactions, last_compaction_at)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(conversation_id) DO UPDATE SET
                current_summary_id = ?2,
                total_compactions = total_compactions + 1,
                last_compaction_at = ?3",
            params![conversation_id, summary_id, now],
        )?;

        Ok(summary_id)
    }

    pub fn get_latest_summary(
        &self,
        conversation_id: i64,
    ) -> Result<Option<crate::conversation_summary::ConversationSummary>> {
        let conn = self.conn.lock().unwrap();

        let mut stmt = conn.prepare(
            "SELECT summary FROM conversation_summaries 
             WHERE conversation_id = ?1 AND replaced_at IS NULL
             ORDER BY summary_version DESC LIMIT 1",
        )?;

        let result = stmt.query_row(params![conversation_id], |row| {
            let summary_json: String = row.get(0)?;
            Ok(summary_json)
        });

        match result {
            Ok(summary_json) => {
                let summary: crate::conversation_summary::ConversationSummary =
                    serde_json::from_str(&summary_json)
                        .map_err(|e| anyhow::anyhow!("Failed to deserialize summary: {}", e))?;
                Ok(Some(summary))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }





    // --- Tool Call CRUD ---


    pub fn add_tool_call_simple(
        &self,
        conversation_id: i64,
        message_id: Option<i64>,
        id: &str,
        tool_name: &str,
        description: &str,
        arguments: Option<&serde_json::Value>,
        state: &str,
        result: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        let args_str = arguments
            .map(|a| serde_json::to_string(a))
            .transpose()
            .map_err(|e| anyhow::anyhow!("Failed to serialize arguments: {}", e))?;
        let completed_at = if state == "Completed" || state == "Failed" {
            Some(Utc::now().to_rfc3339())
        } else {
            None
        };

        conn.execute(
            "INSERT INTO tool_calls (id, conversation_id, message_id, tool_name, description, arguments, state, result, error, created_at, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                conversation_id,
                message_id,
                tool_name,
                description,
                args_str,
                state,
                result,
                error,
                Utc::now().to_rfc3339(),
                completed_at,
            ],
        )?;

        Ok(())
    }

    pub fn update_tool_call_state(
        &self,
        id: &str,
        state: &str,
        result: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        let completed_at = if state == "Completed" || state == "Failed" {
            Some(Utc::now().to_rfc3339())
        } else {
            None
        };

        conn.execute(
            "UPDATE tool_calls SET state = ?1, result = ?2, error = ?3, completed_at = ?4 WHERE id = ?5",
            params![state, result, error, completed_at, id],
        )?;

        Ok(())
    }

    /// Tag a tool call with its TaskFlow step id (NULL/empty clears it).
    pub fn set_tool_call_taskflow_step(&self, id: &str, step: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tool_calls SET taskflow_step = ?1 WHERE id = ?2",
            params![step, id],
        )?;
        Ok(())
    }

    /// Tag every still-untagged tool call belonging to the given assistant
    /// messages (one generation's tool-loop iterations). Used by TaskFlow
    /// to retro-tag calls made before the plan was declared. `task_plan`
    /// itself is plan management, never plan work - it is excluded so it
    /// cannot surface as an operation.
    pub fn tag_untagged_tool_calls(
        &self,
        conversation_id: i64,
        message_ids: &[i64],
        step: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        for mid in message_ids {
            conn.execute(
                "UPDATE tool_calls SET taskflow_step = ?1
                 WHERE conversation_id = ?2 AND message_id = ?3 AND taskflow_step IS NULL
                   AND tool_name != 'task_plan'",
                params![step, conversation_id, mid],
            )?;
        }
        Ok(())
    }

    /// Persist a TaskFlow plan snapshot. Each plan is one row updated in
    /// place as it mutates; returns the row id (existing id when plan_id>0,
    /// otherwise the newly inserted row id).
    pub fn save_taskflow_plan(
        &self,
        conversation_id: i64,
        message_id: Option<i64>,
        plan_id: i64,
        plan_json: &str,
        version: i64,
    ) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        if plan_id > 0 {
            conn.execute(
                "UPDATE taskflow_plans SET plan_json = ?1, version = ?2, updated_at = ?3 WHERE id = ?4",
                params![plan_json, version, now, plan_id],
            )?;
            Ok(plan_id)
        } else {
            conn.execute(
                "INSERT INTO taskflow_plans (conversation_id, message_id, plan_json, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![conversation_id, message_id, plan_json, version, now],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }

    /// All TaskFlow plans of a conversation, oldest first. Returns
    /// (id, message_id, plan_json, version) tuples.
    pub fn get_taskflow_plans(
        &self,
        conversation_id: i64,
    ) -> Result<Vec<(i64, Option<i64>, String, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, message_id, plan_json, version FROM taskflow_plans
             WHERE conversation_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt
            .query_map(params![conversation_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Attach a compact line-diff JSON payload to a completed tool call
    /// (file-modifying tools only). Used by the UI diff badges/detail view.
    pub fn set_tool_call_diff(&self, id: &str, diff: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tool_calls SET diff = ?1 WHERE id = ?2",
            params![diff, id],
        )?;
        Ok(())
    }

    pub fn update_tool_call_message_id(&self, id: &str, message_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tool_calls SET message_id = ?1 WHERE id = ?2",
            params![message_id, id],
        )?;
        Ok(())
    }

    pub fn get_tool_calls_for_message(&self, message_id: i64) -> Result<Vec<ToolCall>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, message_id, tool_name, description, arguments, state, result, error, created_at, completed_at, diff, taskflow_step
             FROM tool_calls WHERE message_id = ?1 ORDER BY created_at ASC"
        )?;

        let tool_calls = stmt
            .query_map(params![message_id], |row| {
                let created_str: String = row.get(9)?;
                let completed_str: Option<String> = row.get(10)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                let completed_at = completed_str.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .ok()
                });

                let state_str: String = row.get(6)?;
                // Rows written by add_tool_call_simple store the bare variant
                // name ("Completed"), while add_tool_call stores the JSON
                // encoding ('"Completed"'). Accept both.
                let state = serde_json::from_str(&state_str).unwrap_or_else(|_| {
                    match state_str.trim_matches('"') {
                        "Running" => ToolCallState::Running,
                        "Completed" => ToolCallState::Completed,
                        "Failed" => ToolCallState::Failed,
                        _ => ToolCallState::Pending,
                    }
                });

                let args_str: Option<String> = row.get(5)?;
                let arguments = args_str.and_then(|s| serde_json::from_str(&s).ok());

                Ok(ToolCall {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    message_id: row.get(2)?,
                    tool_name: row.get(3)?,
                    description: row.get(4)?,
                    arguments,
                    state,
                    result: row.get(7)?,
                    error: row.get(8)?,
                    created_at,
                    completed_at,
                    diff: row.get(11)?,
                    taskflow_step: row.get(12)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(tool_calls)
    }

    // --- Attachment CRUD ---

    pub fn add_attachment(&self, attachment: &Attachment) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "INSERT INTO attachments (id, conversation_id, original_name, stored_path, mime_type, extension, size_bytes, created_at, sha256, extraction_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &attachment.id,
                attachment.conversation_id,
                &attachment.original_name,
                &attachment.file_path,
                &attachment.mime_type,
                &attachment.extension,
                attachment.size_bytes,
                Utc::now().to_rfc3339(),
                &attachment.sha256,
                "pending",
            ],
        )?;

        // Enable tools for this conversation when a file is attached.
        // NOTE: run the UPDATE on the already-held connection — calling
        // self.set_tools_enabled() here would deadlock (std Mutex is not
        // reentrant) and freeze the whole backend on every attachment.
        conn.execute(
            "UPDATE conversations SET tools_enabled = 1 WHERE id = ?1",
            params![attachment.conversation_id],
        )?;

        Ok(())
    }

    pub fn get_attachments_for_conversation(
        &self,
        conversation_id: i64,
    ) -> Result<Vec<Attachment>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, original_name, stored_path, mime_type, extension, size_bytes, sha256
             FROM attachments WHERE conversation_id = ?1 ORDER BY created_at ASC"
        )?;

        let attachments = stmt
            .query_map(params![conversation_id], |row| {
                Ok(Attachment {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    original_name: row.get(2)?,
                    file_path: row.get(3)?,
                    mime_type: row.get(4)?,
                    extension: row.get(5)?,
                    size_bytes: row.get(6)?,
                    sha256: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(attachments)
    }


    pub fn delete_attachment(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM attachments WHERE id = ?1", params![id])?;
        Ok(())
    }

    // --- File Processing Pipeline ---

    pub fn process_text_file(&self, path: &str) -> Result<String> {
        use std::fs::File;
        use std::io::Read;

        let mut file = File::open(path).map_err(|e| anyhow::anyhow!("Cannot open file: {}", e))?;
        let mut content = String::new();

        file.read_to_string(&mut content)
            .map_err(|e| anyhow::anyhow!("Cannot read file as text: {}", e))?;

        // Basic validation - check if it's mostly printable ASCII/UTF-8
        let non_printable = content
            .chars()
            .filter(|c| !c.is_ascii() && !c.is_control())
            .count();
        if non_printable > content.len() / 10 {
            return Err(anyhow::anyhow!("File appears to be binary, not text"));
        }

        Ok(content)
    }



    pub fn extract_file_content(
        &self,
        temp_attachment: &TempAttachment,
    ) -> Result<AttachmentContent> {
        // Documents (pdf, office, odf, epub, eml, rtf, sqlite, ...) go through
        // the universal extractor; plain text/code is read directly.
        let is_text = TEXT_EXTENSIONS.contains(&temp_attachment.extension.as_str());
        let is_document = crate::documents::is_document_extension(&temp_attachment.extension);

        if !is_text && !is_document {
            return Err(anyhow::anyhow!(
                "Unsupported file type: {}",
                temp_attachment.extension
            ));
        }

        // Hard size ceiling: extraction loads the whole file (or archive)
        // into memory. Attachments added via drag & drop bypass the dialog's
        // 50 MB validation, so guard here too — a multi-GB file would
        // otherwise stall send_message before inference ever starts.
        const MAX_EXTRACT_BYTES: u64 = 50 * 1024 * 1024;
        if temp_attachment.size_bytes > MAX_EXTRACT_BYTES {
            return Err(anyhow::anyhow!(
                "File too large to process ({} MB > 50 MB limit)",
                temp_attachment.size_bytes / (1024 * 1024)
            ));
        }

        let (content_type, mut extracted_text) = if is_text {
            (
                AttachmentContentType::Text,
                Some(self.process_text_file(&temp_attachment.original_path)?),
            )
        } else {
            let text = crate::documents::extract_document_text(
                std::path::Path::new(&temp_attachment.original_path),
            )
            .map_err(|e| anyhow::anyhow!("Document extraction failed: {}", e))?;
            let ct = if temp_attachment.extension == "pdf" {
                AttachmentContentType::Pdf
            } else {
                AttachmentContentType::Text
            };
            (ct, Some(text))
        };

        // Cap extracted text: a 50 MB source file would otherwise flood the
        // context window (documents are already capped inside the extractor).
        const MAX_TEXT_CHARS: usize = 200_000;
        if let Some(ref mut text) = extracted_text {
            if text.chars().count() > MAX_TEXT_CHARS {
                let mut truncated: String = text.chars().take(MAX_TEXT_CHARS).collect();
                truncated.push_str("\n\n[... file content truncated ...]");
                *text = truncated;
            }
        }

        let metadata = serde_json::json!({
            "original_name": temp_attachment.original_name,
            "size_bytes": temp_attachment.size_bytes,
            "mime_type": temp_attachment.mime_type,
            "extension": temp_attachment.extension,
        });

        Ok(AttachmentContent {
            attachment_id: temp_attachment.id.clone(),
            content_type,
            extracted_text,
            metadata,
            status: AttachmentStatus::Processed,
            error_message: None,
        })
    }

    pub fn get_tool_calls_for_conversation(&self, conversation_id: i64) -> Result<Vec<ToolCall>> {
        let conn = self.conn.lock().unwrap();

        let mut stmt = match conn.prepare(
            "SELECT id, conversation_id, message_id, tool_name, description, arguments, state, result, error, created_at, completed_at, diff, taskflow_step
             FROM tool_calls WHERE conversation_id = ?1 ORDER BY created_at ASC"
        ) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[DB] Failed to prepare tool_calls query: {}", e);
                return Ok(vec![]);
            }
        };

        let tool_calls = stmt.query_map(params![conversation_id], |row| {
            let created_str: String = row.get(9)?;
            let completed_str: Option<String> = row.get(10)?;

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let completed_at = completed_str
                .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                .map(|dt| dt.with_timezone(&Utc));

            let state_str: String = row.get(6)?;
            // Same dual-format tolerance as get_tool_calls_for_message.
            let state: ToolCallState = serde_json::from_str(&state_str).unwrap_or_else(|_| {
                match state_str.trim_matches('"') {
                    "Running" => ToolCallState::Running,
                    "Completed" => ToolCallState::Completed,
                    "Failed" => ToolCallState::Failed,
                    _ => ToolCallState::Pending,
                }
            });

            let args_str: Option<String> = row.get(5)?;
            let arguments = args_str.and_then(|s| serde_json::from_str(&s).ok());

            Ok(ToolCall {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_id: row.get(2)?,
                tool_name: row.get(3)?,
                description: row.get(4)?,
                arguments,
                state,
                result: row.get(7)?,
                error: row.get(8)?,
                created_at,
                completed_at,
                diff: row.get(11)?,
                taskflow_step: row.get(12)?,
            })
        });

        match tool_calls {
            Ok(rows) => {
                let collected = rows.collect::<Result<Vec<_>, _>>();
                match collected {
                    Ok(calls) => Ok(calls),
                    Err(e) => {
                        eprintln!("[DB] Failed to collect tool calls: {}", e);
                        Ok(vec![])
                    }
                }
            }
            Err(e) => {
                eprintln!("[DB] Failed to query tool calls: {}", e);
                Ok(vec![])
            }
        }
    }

    // --- Project Management ---
}

impl Database {
    /// Set or clear the thumbs rating on a message. rating: 1 = up,
    /// -1 = down, anything else clears (NULL).
    pub fn rate_message(&self, message_id: i64, rating: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let value = match rating {
            1 => Some(1i64),
            -1 => Some(-1i64),
            _ => None,
        };
        conn.execute(
            "UPDATE messages SET rating = ?2 WHERE id = ?1",
            params![message_id, value],
        )?;
        Ok(())
    }
}

impl Database {
    /// Id of the most recent assistant message in a conversation — used as
    /// the rating target for live bubbles that don't know their DB id yet.
    pub fn last_assistant_message_id(&self, conversation_id: i64) -> Result<Option<i64>> {
        let conn = self.conn.lock().unwrap();
        let id = conn.query_row(
            "SELECT id FROM messages WHERE conversation_id = ?1 AND role = 'assistant' ORDER BY id DESC LIMIT 1",
            params![conversation_id],
            |r| r.get::<_, i64>(0),
        );
        match id {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Database {
        Database::new(std::path::PathBuf::from(":memory:")).expect("in-memory db")
    }

    #[test]
    fn rate_message_sets_and_clears_rating() {
        let db = mem_db();
        let conv = db.create_conversation("chat", "m").unwrap();
        let mid = db.add_message(conv, "assistant", "hello", None).unwrap();

        db.rate_message(mid, 1).unwrap();
        let msgs = db.get_messages(conv).unwrap();
        assert_eq!(msgs[0].rating, Some(1));

        db.rate_message(mid, -1).unwrap();
        let msgs = db.get_messages(conv).unwrap();
        assert_eq!(msgs[0].rating, Some(-1));

        // Any other value clears the rating.
        db.rate_message(mid, 0).unwrap();
        let msgs = db.get_messages(conv).unwrap();
        assert_eq!(msgs[0].rating, None);
    }

    #[test]
    fn last_assistant_message_id_returns_latest_or_none() {
        let db = mem_db();
        let conv = db.create_conversation("chat", "m").unwrap();
        assert_eq!(db.last_assistant_message_id(conv).unwrap(), None);

        let u = db.add_message(conv, "user", "hi", None).unwrap();
        assert_eq!(db.last_assistant_message_id(conv).unwrap(), None,
            "user message must not be returned");
        let _ = u;

        let a1 = db.add_message(conv, "assistant", "one", None).unwrap();
        let a2 = db.add_message(conv, "assistant", "two", None).unwrap();
        assert_eq!(db.last_assistant_message_id(conv).unwrap(), Some(a2));
        assert!(a2 > a1);
    }
}

impl Database {
    /// Delete a single message. tool_calls rows referencing it cascade.
    /// Bumps the parent conversation's updated_at so the sidebar re-sorts.
    pub fn delete_message(&self, message_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let conv_id: Option<i64> = conn
            .query_row(
                "SELECT conversation_id FROM messages WHERE id = ?1",
                params![message_id],
                |r| r.get(0),
            )
            .ok();
        conn.execute("DELETE FROM messages WHERE id = ?1", params![message_id])?;
        if let Some(cid) = conv_id {
            conn.execute(
                "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
                params![cid, Utc::now().to_rfc3339()],
            )?;
        }
        Ok(())
    }
}

impl Database {
    /// Delete a message and every later message in the same conversation
    /// ("delete from here"). tool_calls cascade via message_id. Returns the
    /// number of rows removed.
    pub fn delete_messages_from(&self, message_id: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let conv_id: i64 = conn.query_row(
            "SELECT conversation_id FROM messages WHERE id = ?1",
            params![message_id],
            |r| r.get(0),
        )?;
        let n = conn.execute(
            "DELETE FROM messages WHERE conversation_id = ?1 AND id >= ?2",
            params![conv_id, message_id],
        )?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![conv_id, Utc::now().to_rfc3339()],
        )?;
        Ok(n)
    }
}
