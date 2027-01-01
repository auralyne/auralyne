use super::*;

mod actions;
mod media_tools;

/// Pre-write bracket fixing is only sound for Python files: the codefix
/// scanner understands Python comments (`#`), strings and block keywords.
/// Applying it to other languages corrupts real content — CSS `#id {`
/// selectors lose their opening brace to the "comment" rule, JS/TS `//`
/// comments and template literals produce phantom brackets, HTML text
/// apostrophes fake strings — which is how valid files ended up with
/// eaten `}` lines and `}` appended after `</html>`.
fn is_python_file(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    matches!(
        name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref(),
        Some("py" | "pyi")
    )
}

/// Balance-fix `text` when `path` is a Python file. Returns the (possibly
/// fixed) text plus human-readable fix labels for the tool result.
fn fix_code_text<'a>(path: &str, text: &'a str) -> (std::borrow::Cow<'a, str>, Vec<String>) {
    if !is_python_file(path) {
        return (std::borrow::Cow::Borrowed(text), Vec::new());
    }
    let r = crate::codefix::balance_python(text);
    if r.code == text {
        (std::borrow::Cow::Borrowed(text), Vec::new())
    } else {
        (std::borrow::Cow::Owned(r.code), r.fixes)
    }
}

pub struct ToolExecutor {
    pub db: Arc<Database>,
    pub session: Arc<TokioMutex<SessionContext>>,
    /// Media generation manager, wired once AppState exists (the executor
    /// is built before the manager inside AppState::new). Until set, the
    /// media tools return a clean "unavailable" error.
    media: std::sync::OnceLock<Arc<crate::media::manager::MediaManager>>,
}

impl ToolExecutor {
    pub fn new(db: Arc<Database>, session: Arc<TokioMutex<SessionContext>>) -> Self {
        Self {
            db,
            session,
            media: std::sync::OnceLock::new(),
        }
    }

    /// Wire the media manager (called once from main after AppState init).
    pub fn set_media(&self, media: Arc<crate::media::manager::MediaManager>) {
        let _ = self.media.set(media);
    }

    pub(crate) fn media(&self) -> Option<&Arc<crate::media::manager::MediaManager>> {
        self.media.get()
    }


    pub(crate) async fn execute_write_file(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;

        let content = args
            .get("content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid content"))?;

        // Pre-flight: balance brackets / missing call parens in code files
        // so a mangled snippet doesn't land on disk broken.
        let (content, fix_notes) = fix_code_text(relative_path, content);
        let content: &str = content.as_ref();

        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let preview = approval_preview(
            &project.root_path, relative_path, Some(content),
        );
        crate::permissions::authorize_file_tool(
            self.db.as_ref(), conv_id, "write_file",
            &format!("write_file {}", relative_path),
            Some(preview),
        ).await.map_err(|e| anyhow::anyhow!(e))?;

        // All writes go through the file-safety layer: workspace containment,
        // mandatory backup, atomic rename, persistent history.
        let meta = crate::file_safety::FileOpMeta {
            project_id: project.id,
            project_root: project.root_path.clone(),
            conversation_id: Some(conv_id),
            tool_name: "write_file".to_string(),
            author: "ai".to_string(),
            reason: last_user_request(self.db.as_ref(), conv_id),
        };
        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let op_id = safety
            .write_file(&project.root_path, relative_path, content, &meta, None)
            .map_err(|e| anyhow::anyhow!("Safe write failed: {}", e))?;
        let notice = safety.backup_notice(&op_id, relative_path);
        let fix_note = if fix_notes.is_empty() {
            String::new()
        } else {
            format!(" [auto-fixed: {}]", fix_notes.join(", "))
        };

        Ok(format!(
            "File written successfully: {}{}{}",
            relative_path, notice, fix_note
        ))
    }

    pub(crate) async fn execute_edit_file(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;

        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;
        let edits_json = serde_json::to_string_pretty(args)
            .unwrap_or_else(|_| args.to_string());
        let preview = approval_preview(&project.root_path, relative_path, Some(&edits_json));
        crate::permissions::authorize_file_tool(
            self.db.as_ref(), conv_id, "edit_file",
            &format!("edit_file {}", relative_path),
            Some(preview),
        ).await.map_err(|e| anyhow::anyhow!(e))?;

        // Pre-flight: balance replacement/insertion text in Python files.
        // Matching fields (old_string/old_text/expected_content) are NEVER
        // touched — they must match the file byte-for-byte.
        let mut fixed_args = args.clone();
        let mut fix_notes: Vec<String> = Vec::new();
        if is_python_file(relative_path) {
            for key in ["new_string", "new_text", "new_content", "content"] {
                if let Some(s) = fixed_args.get(key).and_then(|v| v.as_str()) {
                    let r = crate::codefix::balance_python(s);
                    let fixed = if r.code == s {
                        std::borrow::Cow::Borrowed(s)
                    } else {
                        std::borrow::Cow::Owned(r.code)
                    };
                    if !r.fixes.is_empty() {
                        fix_notes.extend(r.fixes);
                        fixed_args[key] = serde_json::Value::String(fixed.into_owned());
                    }
                }
            }
        }
        let args_ref = if fix_notes.is_empty() { args } else { &fixed_args };

        crate::edit_engine::apply_edit_for_conversation(
            self.db.as_ref(),
            conv_id,
            relative_path,
            args_ref,
        )
        .await
        .map(|res| {
            if fix_notes.is_empty() {
                res
            } else {
                format!("{} [auto-fixed: {}]", res, fix_notes.join(", "))
            }
        })
        .map_err(|e| anyhow::anyhow!(e))
    }

    pub(crate) async fn execute_create_directory(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;

        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let preview = approval_preview(&project.root_path, relative_path, None);
        crate::permissions::authorize_file_tool(
            self.db.as_ref(), conv_id, "create_directory",
            &format!("create_directory {}", relative_path),
            Some(preview),
        ).await.map_err(|e| anyhow::anyhow!(e))?;

        // Directory creation goes through the safety layer (history + containment).
        let meta = crate::file_safety::FileOpMeta {
            project_id: project.id,
            project_root: project.root_path.clone(),
            conversation_id: Some(conv_id),
            tool_name: "create_directory".to_string(),
            author: "ai".to_string(),
            reason: last_user_request(self.db.as_ref(), conv_id),
        };
        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        safety
            .create_dir(&project.root_path, relative_path, &meta)
            .map_err(|e| anyhow::anyhow!("Safe mkdir failed: {}", e))?;

        Ok(format!("Directory created successfully: {}", relative_path))
    }

    pub(crate) async fn execute_delete_path(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;

        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let mut preview = approval_preview(&project.root_path, relative_path, None);
        preview.push_str("

The file or folder will be moved to the internal trash (recoverable).");
        crate::permissions::authorize_file_tool(
            self.db.as_ref(), conv_id, "delete_path",
            &format!("delete_path {}", relative_path),
            Some(preview),
        ).await.map_err(|e| anyhow::anyhow!(e))?;

        // Deletion ALWAYS goes to the internal trash — recoverable by the user.
        let meta = crate::file_safety::FileOpMeta {
            project_id: project.id,
            project_root: project.root_path.clone(),
            conversation_id: Some(conv_id),
            tool_name: "delete_path".to_string(),
            author: "ai".to_string(),
            reason: last_user_request(self.db.as_ref(), conv_id),
        };
        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        safety
            .delete_path(&project.root_path, relative_path, &meta)
            .map_err(|e| anyhow::anyhow!("Safe delete failed: {}", e))?;

        Ok(format!(
            "Moved to Auralyne trash (recoverable): {}",
            relative_path
        ))
    }

    /// List files/folders currently in Auralyne's internal trash (deleted
    /// via delete_path or the UI). Optional `query` filters on the original
    /// path; results are newest-first and capped at `limit` (default 30).
    pub(crate) async fn execute_list_deleted_files(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .map(|s| s.to_lowercase());
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(30) as usize;

        // Scope to the conversation's project when one is attached; trash
        // items carry project_id, everything else is global.
        let project_id = args
            .get("project")
            .and_then(|v| v.as_str())
            .and_then(|name| {
                crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, Some(name)).ok()
            })
            .map(|p| p.id)
            .or_else(|| {
                crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, None)
                    .ok()
                    .map(|p| p.id)
            });

        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let items = safety
            .list_trash()
            .map_err(|e| anyhow::anyhow!("Failed to list trash: {}", e))?;

        let filtered: Vec<_> = items
            .into_iter()
            .filter(|t| {
                project_id.map_or(true, |pid| t.project_id == pid)
                    && query.as_ref().map_or(true, |q| {
                        t.rel_path.to_lowercase().contains(q.as_str())
                            || t.original_abs.to_lowercase().contains(q.as_str())
                    })
            })
            .take(limit)
            .collect();

        if filtered.is_empty() {
            return Ok("Trash is empty (no recoverable deleted files).".to_string());
        }
        let mut out = format!("Deleted files in trash ({} shown):\n", filtered.len());
        for t in &filtered {
            let kind = if t.is_dir { "dir " } else { "file" };
            let size = if t.is_dir {
                String::new()
            } else {
                format!(" | {} bytes", t.size_bytes)
            };
            out.push_str(&format!(
                "- op_id={} | {} | {} | deleted {}{}\n",
                t.op_id, t.rel_path, kind, t.deleted_at, size
            ));
        }
        out.push_str("Use restore_deleted_file with op_id (or path) to bring one back.");
        Ok(out)
    }

    /// Restore a file/folder from Auralyne's internal trash. Accepts either
    /// the op_id returned by list_deleted_files or a path fragment matched
    /// against the most recently deleted item.
    pub(crate) async fn execute_restore_deleted_file(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let op_id_arg = args
            .get("op_id")
            .or_else(|| args.get("version_id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let path_arg = args
            .get("path")
            .or_else(|| args.get("relative_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_lowercase());

        if op_id_arg.is_none() && path_arg.is_none() {
            return Err(anyhow::anyhow!(
                "Missing op_id or path: call list_deleted_files first"
            ));
        }

        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        // Resolve op_id: explicit, or latest trash item matching the path.
        let op_id = match op_id_arg {
            Some(id) => id,
            None => {
                let q = path_arg.unwrap();
                let items = safety
                    .list_trash()
                    .map_err(|e| anyhow::anyhow!("Failed to list trash: {}", e))?;
                items
                    .iter()
                    .find(|t| {
                        t.rel_path.to_lowercase().contains(q.as_str())
                            || t.original_abs.to_lowercase().contains(q.as_str())
                    })
                    .map(|t| t.op_id.clone())
                    .ok_or_else(|| {
                        anyhow::anyhow!("No deleted file matching '{}' in trash", q)
                    })?
            }
        };

        // Verify scope when a project is attached: refuse to restore items
        // belonging to a different project.
        if let Ok(project) =
            crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, None)
        {
            if let Ok(op) = safety.get_operation(&op_id) {
                if op.project_id != project.id {
                    return Err(anyhow::anyhow!(
                        "That deleted file belongs to a different project"
                    ));
                }
            }
        }

        safety
            .restore_trash(&op_id)
            .map_err(|e| anyhow::anyhow!("Restore failed: {}", e))?;

        Ok(format!(
            "Restored deleted item {}. The file is back at its original location.",
            op_id
        ))
    }

    /// List restorable versions of a file (backups taken before each
    /// write/edit), newest first, scoped to this conversation.
    pub(crate) async fn execute_list_file_versions(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;
        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let versions = safety
            .versions_for_path(&project.root_path, relative_path, Some(conv_id))
            .map_err(|e| anyhow::anyhow!("Failed to list versions: {}", e))?;

        if versions.is_empty() {
            return Ok(format!(
                "No previous versions of {} in this conversation.",
                relative_path
            ));
        }
        let mut out = format!(
            "Restorable versions of {} ({} total, newest first):\n",
            relative_path,
            versions.len()
        );
        for v in versions.iter().take(20) {
            let reason = v
                .reason
                .as_deref()
                .map(|r| format!(" | request: \"{}\"", r))
                .unwrap_or_default();
            out.push_str(&format!(
                "- version_id={} | {} | via {} | {}{}\n",
                v.op_id, v.created_at, v.tool_name, v.operation, reason
            ));
        }
        if versions.len() > 20 {
            out.push_str(&format!("... and {} more.\n", versions.len() - 20));
        }
        out.push_str("Use restore_file_version with relative_path and version_id to restore one.");
        Ok(out)
    }

    /// Restore a file to a previous backed-up version. Without version_id,
    /// restores the newest version in this conversation.
    pub(crate) async fn execute_restore_file_version(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;
        let op_id = args
            .get("version_id")
            .or_else(|| args.get("op_id"))
            .and_then(|v| v.as_str());
        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let meta = crate::file_safety::FileOpMeta {
            project_id: project.id,
            project_root: project.root_path.clone(),
            conversation_id: Some(conv_id),
            tool_name: "restore_file_version".to_string(),
            author: "ai".to_string(),
            reason: last_user_request(self.db.as_ref(), conv_id),
        };
        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let result = safety
            .restore_version(&project.root_path, relative_path, op_id, &meta)
            .map_err(|e| anyhow::anyhow!("Restore failed: {}", e))?;

        Ok(format!(
            "{}\nThe file was restored from a backed-up version; the content it had just before the restore was itself saved as a new version.",
            result
        ))
    }

    pub(crate) async fn execute_run_command(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let command = args
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid command"))?;

        let working_directory = args.get("working_directory").and_then(|v| v.as_str());
        // Model-supplied timeout is clamped: an unbounded value would let a
        // hung command stall the whole agentic loop for hours.
        let timeout = args
            .get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(60)
            .clamp(1, 600);

        // Central permission gate: denylist + Ask/Standard/Bypass modes +
        // persistent category grants + user approval flow.
        crate::permissions::authorize_command(self.db.as_ref(), conv_id, command, "")
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        if let Some(d) = working_directory {
            crate::edit_engine::validate_relative_path(d).map_err(|e| anyhow::anyhow!(e))?;
        }

        let project_arg = args.get("project").and_then(|v| v.as_str());
        // Resolve project and working directory — through the safety layer so
        // symlinks/junctions cannot escape the workspace. A shell command
        // does not inherently need a project (`which blender`, `git
        // --version`, system checks): when none is attached and none was
        // requested, run it in the user's home directory instead of
        // erroring out. The permission gate above still applies.
        let project = match crate::edit_engine::resolve_project(
            self.db.as_ref(),
            conv_id,
            project_arg,
        ) {
            Ok(p) => Some(p),
            Err(e) => {
                if project_arg.map(|s| !s.trim().is_empty()).unwrap_or(false) {
                    return Err(anyhow::anyhow!(e));
                }
                None
            }
        };
        let work_dir = match &project {
            Some(project) => {
                let resolve_dir = |d: &str| -> Result<std::path::PathBuf> {
                    crate::file_safety::FileSafety::resolve_dir_in_workspace(
                        &project.root_path,
                        d,
                    )
                    .map_err(|e| anyhow::anyhow!(e))
                };
                match working_directory {
                    Some(d) => match resolve_dir(d) {
                        Ok(p) => p,
                        Err(first_err) => {
                            // Models often prefix the project folder name itself
                            // (e.g. "MyProject" or "myproject/src"). Strip that
                            // leading component — case-insensitively — and retry
                            // once before failing.
                            let normalized = d.replace('\\', "/");
                            let normalized = normalized
                                .trim_start_matches("./")
                                .trim_start_matches('/');
                            let root_name = std::path::Path::new(&project.root_path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("")
                                .to_string();
                            let mut parts = normalized.split('/');
                            let stripped = if parts
                                .next()
                                .map(|p| {
                                    !p.is_empty() && p.eq_ignore_ascii_case(&root_name)
                                })
                                .unwrap_or(false)
                            {
                                let rest = parts.collect::<Vec<_>>().join("/");
                                if rest.is_empty() {
                                    ".".to_string()
                                } else {
                                    rest
                                }
                            } else {
                                return Err(first_err);
                            };
                            resolve_dir(&stripped).map_err(|_| first_err)?
                        }
                    },
                    None => resolve_dir(".")?,
                }
            }
            None => {
                // No project attached: run under the user's home directory.
                // `working_directory` was already validated as a relative
                // path (no "..", no absolute), so joining it under home is
                // contained; canonicalize falls back to home on failure.
                let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
                match working_directory {
                    Some(d) => {
                        let candidate = home.join(d);
                        std::fs::canonicalize(&candidate).unwrap_or(home)
                    }
                    None => home,
                }
            }
        };

        // Run command with timeout; partial output is kept on timeout.
        let mut output = run_shell_command(command, &work_dir, timeout)
            .await
            .map_err(|e| anyhow::anyhow!(e))?;

        // Surface filesystem-risk warnings to the model/user (non-blocking —
        // the command allowlist already ran above). Reuse the project
        // resolved above: a second resolve_project repeated the DB lookup
        // and workspace canonicalization on every single command.
        if let Some(project) = &project {
            let (risky, warnings) = crate::file_safety::FileSafety::analyze_command_risk(
                command,
                &work_dir,
                &project.root_path,
            );
            if risky {
                output.push_str(&format!(
                    "\n\n[filesystem-safety] Warnings: {}",
                    warnings.join("; ")
                ));
            }
        }
        Ok(output)
    }

    /// Execute a tool call by name with raw arguments
    /// Real `list_files` implementation for the by-name fallback path —
    /// previously returned a placeholder string, so recovery loops saw
    /// fake output instead of the project tree.
    pub(crate) async fn execute_list_files(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        if let Err(e) =
            crate::commands::project::ensure_project_indexed(self.db.as_ref(), &project).await
        {
            println!("[TOOLS] Self-heal before list_files failed: {}", e);
        }

        let mut files = self.db.get_project_files(project.id)?;

        if let Some(filter) = args.get("path_filter").and_then(|v| v.as_str()) {
            if !filter.is_empty() {
                let normalized = filter.replace('\\', "/");
                files.retain(|f| f.relative_path.replace('\\', "/").contains(&normalized));
            }
        }
        if let Some(filter) = args.get("extension_filter").and_then(|v| v.as_str()) {
            if !filter.is_empty() {
                files.retain(|f| f.extension.as_deref() == Some(filter));
            }
        }

        if files.is_empty() {
            return Ok(format!("Project root: {}\nNo files found in project index", project.root_path));
        }
        let listing = files
            .iter()
            .take(500)
            .map(|f| f.relative_path.replace('\\', "/"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(format!(
            "Project root: {}\n{} file(s):\n{}",
            project.root_path,
            files.len(),
            listing
        ))
    }

    /// Real `read_file` implementation for the by-name fallback path.
    pub(crate) async fn execute_read_file(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let relative_path = args
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid relative_path"))?;
        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        if let Err(e) =
            crate::commands::project::ensure_project_indexed(self.db.as_ref(), &project).await
        {
            println!("[TOOLS] Self-heal before read_file failed: {}", e);
        }

        let line_start = args
            .get("line_start")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);
        let line_end = args
            .get("line_end")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);

        let full_path = PathBuf::from(&project.root_path).join(relative_path);
        // Containment check — never read outside the project root.
        let root = PathBuf::from(&project.root_path);
        let contained = full_path
            .canonicalize()
            .ok()
            .zip(root.canonicalize().ok())
            .map(|(f, r)| f.starts_with(&r))
            .unwrap_or(false);
        if !contained {
            return Err(anyhow::anyhow!(
                "Path escapes project root or does not exist: {}",
                relative_path
            ));
        }

        // Binary/compound documents (pdf, office, odf, epub, eml, rtf, sqlite)
        // are extracted to text instead of read as raw bytes — mirrors the
        // read_file Tauri command in commands/project.rs.
        let ext = full_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if crate::documents::is_document_extension(&ext) {
            let extract_path = full_path.clone();
            let extracted = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                tokio::task::spawn_blocking(move || {
                    crate::documents::extract_document_text(&extract_path)
                }),
            )
            .await
            .map_err(|_| anyhow::anyhow!("Extraction of '{}' timed out (60s)", relative_path))?
            .map_err(|e| anyhow::anyhow!("Extraction task failed for '{}': {}", relative_path, e))?
            .map_err(|e| anyhow::anyhow!("Cannot extract '{}': {}", relative_path, e))?;
            // Apply the same line-range/numbered-view logic as text files so
            // large documents can be read progressively instead of flooding
            // the context with the full extraction on every call.
            // When the model gives no explicit range on a large document,
            // return only the first chunk and tell it how to continue.
            const DOC_CHUNK_LINES: usize = 500;
            let total_lines = crate::edit_engine::line_count(&extracted);
            let (eff_start, eff_end, truncated_doc) = match (line_start, line_end) {
                (None, None) if total_lines > DOC_CHUNK_LINES => {
                    (Some(1), Some(DOC_CHUNK_LINES), true)
                }
                _ => (line_start, line_end, false),
            };
            let mut out = format!(
                "Document: {}\nFormat: .{} (extracted text)\n",
                relative_path, ext
            );
            let view = crate::edit_engine::numbered_view(
                &extracted,
                relative_path,
                eff_start,
                eff_end,
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            out.push_str(&view);
            if truncated_doc {
                out.push_str(&format!(
                    "\n[Document continues: {} more line(s) not shown. Call read_file again with line_start={} to read the next chunk, or use search_in_files to locate a specific passage first.]\n",
                    total_lines - DOC_CHUNK_LINES,
                    DOC_CHUNK_LINES + 1
                ));
            }
            return Ok(out);
        }

        // Guard the read itself: read_to_string materializes the whole
        // file, so refuse absurd sizes up front (search_in_files and
        // outline_file cover large-file workflows).
        if std::fs::metadata(&full_path)
            .map(|m| m.len() > 256 * 1024 * 1024)
            .unwrap_or(false)
        {
            return Err(anyhow::anyhow!(
                "File too large to read into context (>256MB): {}. Use search_in_files to locate a passage or outline_file for symbols.",
                relative_path
            ));
        }
        let content = match fs::read_to_string(&full_path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                return Err(anyhow::anyhow!(
                    "'{}' is a binary file — its content cannot be read as text. Use run_command or dedicated tools on it instead.",
                    relative_path
                ));
            }
            Err(e) => return Err(anyhow::anyhow!("Failed to read file: {}", e)),
        };

        // Chunked reads, same policy as the document path: a bare
        // read_file on a huge file used to return EVERY line numbered,
        // flooding the context. Default to the first chunk and tell the
        // model how to page through the rest; clamp over-wide explicit
        // ranges the same way.
        const TEXT_CHUNK_LINES: usize = 600;
        const MAX_RETURN_LINES: usize = 2000;
        let total_lines = crate::edit_engine::line_count(&content);
        let (eff_start, eff_end) = match (line_start, line_end) {
            (None, None) if total_lines > TEXT_CHUNK_LINES => {
                (Some(1), Some(TEXT_CHUNK_LINES))
            }
            (Some(s), e) => {
                let requested = e.unwrap_or(total_lines);
                let capped = s.saturating_add(MAX_RETURN_LINES - 1).min(total_lines);
                (Some(s), Some(requested.min(capped)))
            }
            (None, Some(e)) => (Some(1), Some(e.min(MAX_RETURN_LINES).min(total_lines))),
            // Small file, no range: return it whole, as before.
            (None, None) => (None, None),
        };
        let clamped = if line_start.is_none() && line_end.is_none() {
            // Bare read on a big file: the first-chunk default applies.
            total_lines > TEXT_CHUNK_LINES
        } else {
            // Explicit range: clamped only when we returned less than asked.
            let requested_end = line_end.unwrap_or(total_lines).min(total_lines);
            eff_end.map(|e| e < requested_end).unwrap_or(false)
        };
        let mut out = crate::edit_engine::numbered_view(
            &content,
            relative_path,
            eff_start,
            eff_end,
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        if clamped {
            let next = eff_end.map(|e| e + 1).unwrap_or(1);
            out.push_str(&format!(
                "\n[Output capped. Call read_file again with line_start={} to continue.]\n",
                next
            ));
        }
        Ok(out)
    }

    /// List files matching a glob pattern (`**/*.rs`, `*.test.js`, ...).
    /// Uses the project index so it stays fast on large trees.
    pub(crate) async fn execute_find_files(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let pattern = args
            .get("pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("**/*");
        let path_filter = args.get("path_filter").and_then(|v| v.as_str());
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(200)
            .min(1000) as usize;
        let project_arg = args.get("project").and_then(|v| v.as_str());

        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        if let Err(e) =
            crate::commands::project::ensure_project_indexed(self.db.as_ref(), &project).await
        {
            println!("[FIND] Self-heal before find_files failed: {}", e);
        }

        let files = self.db.get_project_files(project.id)?;
        let has_slash = pattern.contains('/');

        let mut matches: Vec<String> = files
            .iter()
            .map(|f| f.relative_path.replace('\\', "/"))
            .filter(|p| {
                if let Some(filter) = path_filter {
                    if !filter.is_empty() && !p.contains(filter) {
                        return false;
                    }
                }
                // Patterns without '/' also match the bare file name.
                glob_match(pattern, p)
                    || (!has_slash
                        && p.rsplit('/')
                            .next()
                            .map(|n| glob_match(pattern, n))
                            .unwrap_or(false))
            })
            .collect();
        matches.sort();
        matches.dedup();

        let total = matches.len();
        // The project root is printed once so the model can build ABSOLUTE
        // paths for tools that require them (MCP open_binary, run_command)
        // instead of guessing separators/spacing on Windows paths.
        let mut out = format!(
            "Project root: {}\n{} file(s) matching '{}':\n",
            project.root_path, total, pattern
        );
        for p in matches.iter().take(limit) {
            out.push_str(p);
            out.push('\n');
        }
        if total > limit {
            out.push_str(&format!(
                "... and {} more (raise 'limit').\n",
                total - limit
            ));
        }
        Ok(out)
    }
}

/// Build the approval preview block for a file-mutating tool call:
/// absolute path plus a truncated view of what will be written/applied.
fn approval_preview(project_root: &str, relative_path: &str, body: Option<&str>) -> String {
    let abs = std::path::Path::new(project_root)
        .join(relative_path)
        .display()
        .to_string();
    match body {
        Some(b) if !b.is_empty() => {
            let truncated: String = b.chars().take(3000).collect();
            let suffix = if b.chars().count() > 3000 { "
… (truncated)" } else { "" };
            format!("{}

{}{}", abs, truncated, suffix)
        }
        _ => abs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_fix_only_applies_to_python() {
        // Python files keep the pre-write balance pass.
        assert!(is_python_file("main.py"));
        assert!(is_python_file("src/deep/mod.pyi"));
        assert!(is_python_file(r"C:\proj\script.PY"));
        // Everything else must pass through untouched: the codefix scanner
        // is Python-oriented and corrupts CSS `#id {` selectors, JS `//`
        // comments, HTML apostrophes, etc.
        for p in [
            "index.html", "style.css", "app.js", "main.ts", "data.json",
            "conf.yaml", "Dockerfile", "Makefile", "script.sh", "view.vue",
        ] {
            assert!(!is_python_file(p), "{p} must not be auto-balanced");
        }
    }
}
