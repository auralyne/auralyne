use super::*;

impl Database {
    pub fn create_project(&self, name: &str, root_path: &str) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        // Deactivate any existing active project
        conn.execute("UPDATE projects SET is_active = 0 WHERE is_active = 1", [])?;

        conn.execute(
            "INSERT INTO projects (name, root_path, created_at, last_accessed_at, is_active) VALUES (?1, ?2, ?3, ?3, 1)",
            params![name, root_path, now],
        )?;

        Ok(conn.last_insert_rowid())
    }

    pub fn get_active_project(&self) -> Result<Option<Project>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, created_at, last_accessed_at, is_active FROM projects WHERE is_active = 1"
        )?;

        let result = stmt.query_row([], |row| {
            let created_str: String = row.get(3)?;
            let accessed_str: String = row.get(4)?;

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let last_accessed_at = DateTime::parse_from_rfc3339(&accessed_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                root_path: row.get(2)?,
                created_at,
                last_accessed_at,
                is_active: row.get(5)?,
            })
        });

        match result {
            Ok(project) => Ok(Some(project)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }


    pub fn get_all_projects(&self) -> Result<Vec<Project>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, created_at, last_accessed_at, is_active FROM projects ORDER BY last_accessed_at DESC"
        )?;

        let projects = stmt
            .query_map([], |row| {
                let created_str: String = row.get(3)?;
                let accessed_str: String = row.get(4)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                let last_accessed_at = DateTime::parse_from_rfc3339(&accessed_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    root_path: row.get(2)?,
                    created_at,
                    last_accessed_at,
                    is_active: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(projects)
    }

    pub fn get_project(&self, project_id: i64) -> Result<Option<Project>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, created_at, last_accessed_at, is_active FROM projects WHERE id = ?1"
        )?;

        let project = stmt.query_row(params![project_id], |row| {
            let created_str: String = row.get(3)?;
            let accessed_str: String = row.get(4)?;

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let last_accessed_at = DateTime::parse_from_rfc3339(&accessed_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                root_path: row.get(2)?,
                created_at,
                last_accessed_at,
                is_active: row.get::<_, i64>(5)? != 0,
            })
        });

        match project {
            Ok(p) => Ok(Some(p)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn set_active_project(&self, project_id: i64) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        // Deactivate all projects
        conn.execute("UPDATE projects SET is_active = 0", [])?;

        // Activate the specified project
        conn.execute(
            "UPDATE projects SET is_active = 1, last_accessed_at = ?1 WHERE id = ?2",
            params![now, project_id],
        )?;

        Ok(())
    }

    pub fn close_project(&self, project_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE projects SET is_active = 0 WHERE id = ?1",
            params![project_id],
        )?;

        Ok(())
    }

    pub fn delete_project(&self, project_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        // This will cascade delete all project_files due to foreign key
        conn.execute("DELETE FROM projects WHERE id = ?1", params![project_id])?;

        Ok(())
    }

    // --- Project Files Index ---

    pub fn add_project_file(
        &self,
        project_id: i64,
        relative_path: &str,
        file_name: &str,
        extension: Option<&str>,
        size_bytes: Option<i64>,
        modified_time: Option<&str>,
        sha256: Option<&str>,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "INSERT INTO project_files (project_id, relative_path, file_name, extension, size_bytes, modified_time, sha256, last_indexed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![project_id, relative_path, file_name, extension, size_bytes, modified_time, sha256, now],
        )?;

        Ok(conn.last_insert_rowid())
    }

    pub fn get_project_files(&self, project_id: i64) -> Result<Vec<ProjectFile>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, relative_path, file_name, extension, size_bytes, modified_time, sha256, is_excluded, last_indexed_at
             FROM project_files WHERE project_id = ?1 AND is_excluded = 0 ORDER BY relative_path ASC"
        )?;

        let files = stmt
            .query_map(params![project_id], |row| {
                let indexed_str: String = row.get(9)?;

                let last_indexed_at = DateTime::parse_from_rfc3339(&indexed_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(ProjectFile {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    file_name: row.get(3)?,
                    extension: row.get(4)?,
                    size_bytes: row.get(5)?,
                    modified_time: row.get(6)?,
                    sha256: row.get(7)?,
                    is_excluded: row.get(8)?,
                    last_indexed_at,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(files)
    }

    pub fn count_project_files(&self, project_id: i64) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM project_files WHERE project_id = ?1 AND is_excluded = 0",
            params![project_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    pub fn update_project_file(
        &self,
        file_id: i64,
        relative_path: &str,
        size_bytes: Option<i64>,
        modified_time: Option<&str>,
        sha256: Option<&str>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE project_files SET relative_path = ?1, size_bytes = ?2, modified_time = ?3, sha256 = ?4, last_indexed_at = ?5 WHERE id = ?6",
            params![relative_path, size_bytes, modified_time, sha256, now, file_id],
        )?;

        Ok(())
    }

    pub fn delete_project_file(&self, file_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM project_files WHERE id = ?1", params![file_id])?;
        Ok(())
    }

    pub fn get_file_by_path(
        &self,
        project_id: i64,
        relative_path: &str,
    ) -> Result<Option<ProjectFile>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, relative_path, file_name, extension, size_bytes, modified_time, sha256, is_excluded, last_indexed_at
             FROM project_files WHERE project_id = ?1 AND relative_path = ?2"
        )?;

        let result = stmt.query_row(params![project_id, relative_path], |row| {
            let indexed_str: String = row.get(9)?;

            let last_indexed_at = DateTime::parse_from_rfc3339(&indexed_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            Ok(ProjectFile {
                id: row.get(0)?,
                project_id: row.get(1)?,
                relative_path: row.get(2)?,
                file_name: row.get(3)?,
                extension: row.get(4)?,
                size_bytes: row.get(5)?,
                modified_time: row.get(6)?,
                sha256: row.get(7)?,
                is_excluded: row.get(8)?,
                last_indexed_at,
            })
        });

        match result {
            Ok(file) => Ok(Some(file)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }


    // --- Conversation Tools Management ---

    pub fn set_tools_enabled(&self, conversation_id: i64, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET tools_enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, conversation_id],
        )?;
        Ok(())
    }

    pub fn get_tools_enabled(&self, conversation_id: i64) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT tools_enabled FROM conversations WHERE id = ?1")?;
        let enabled: i64 = stmt.query_row(params![conversation_id], |row| row.get(0))?;
        Ok(enabled != 0)
    }

    pub fn link_project_to_conversation(
        &self,
        conversation_id: i64,
        project_id: i64,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO conversation_projects (conversation_id, project_id, created_at) VALUES (?1, ?2, ?3)",
            params![conversation_id, project_id, now],
        )?;
        Ok(())
    }

    /// Remove the link between a conversation and a project (detach).
    /// The project itself is kept — only the per-conversation attachment goes away.
    pub fn unlink_project_from_conversation(
        &self,
        conversation_id: i64,
        project_id: i64,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM conversation_projects WHERE conversation_id = ?1 AND project_id = ?2",
            params![conversation_id, project_id],
        )?;
        Ok(())
    }


    /// All projects linked to a conversation, in attachment order.
    pub fn get_conversation_projects(&self, conversation_id: i64) -> Result<Vec<Project>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.root_path, p.created_at, p.last_accessed_at, p.is_active
             FROM projects p
             INNER JOIN conversation_projects cp ON p.id = cp.project_id
             WHERE cp.conversation_id = ?1
             ORDER BY cp.created_at ASC, cp.id ASC",
        )?;

        let projects = stmt
            .query_map(params![conversation_id], |row| {
                let created_str: String = row.get(3)?;
                let last_accessed_str: String = row.get(4)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                let last_accessed_at = DateTime::parse_from_rfc3339(&last_accessed_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    root_path: row.get(2)?,
                    created_at,
                    last_accessed_at,
                    is_active: row.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(projects)
    }

    // ==================== Workspaces ====================
}
