use super::*;

impl Database {
    pub fn create_or_update_task_state(
        &self,
        conversation_id: i64,
        original_request: &str,
        status: TaskStatus,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        // Check if task state already exists
        let existing = conn.query_row(
            "SELECT id FROM task_state WHERE conversation_id = ?1",
            params![conversation_id],
            |row| row.get::<_, i64>(0),
        );

        match existing {
            Ok(id) => {
                // Update existing
                conn.execute(
                    "UPDATE task_state SET status = ?1, updated_at = ?2, iteration_count = iteration_count + 1 WHERE id = ?3",
                    params![status.as_str(), now, id],
                )?;
                Ok(id)
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // Create new
                conn.execute(
                    "INSERT INTO task_state (conversation_id, original_request, status, iteration_count, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?4)",
                    params![conversation_id, original_request, status.as_str(), now],
                )?;
                Ok(conn.last_insert_rowid())
            }
            Err(e) => Err(e.into()),
        }
    }



    pub fn add_file_modification(
        &self,
        conversation_id: i64,
        file_path: &str,
        hash: &str,
        status: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        // Get current modified_files
        let current: Option<String> = conn
            .query_row(
                "SELECT modified_files FROM task_state WHERE conversation_id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )
            .ok();

        let mut modifications: Vec<FileModification> = if let Some(json_str) = current {
            serde_json::from_str(&json_str).unwrap_or_default()
        } else {
            Vec::new()
        };

        // Add new modification
        modifications.push(FileModification {
            path: file_path.to_string(),
            hash: hash.to_string(),
            status: status.to_string(),
            timestamp: Utc::now(),
        });

        // Serialize back
        let json_str = serde_json::to_string(&modifications)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "UPDATE task_state SET modified_files = ?1, updated_at = ?2 WHERE conversation_id = ?3",
            params![json_str, now, conversation_id],
        )?;

        Ok(())
    }

    pub fn add_error(&self, conversation_id: i64, error_message: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        let current: Option<String> = conn
            .query_row(
                "SELECT errors_encountered FROM task_state WHERE conversation_id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )
            .ok();

        let mut errors: Vec<String> = if let Some(json_str) = current {
            serde_json::from_str(&json_str).unwrap_or_default()
        } else {
            Vec::new()
        };

        errors.push(error_message.to_string());

        let json_str = serde_json::to_string(&errors)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "UPDATE task_state SET errors_encountered = ?1, updated_at = ?2 WHERE conversation_id = ?3",
            params![json_str, now, conversation_id],
        )?;

        Ok(())
    }


    pub fn set_task_status(&self, conversation_id: i64, status: TaskStatus) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE task_state SET status = ?1, updated_at = ?2 WHERE conversation_id = ?3",
            params![status.as_str(), now, conversation_id],
        )?;

        Ok(())
    }


}
