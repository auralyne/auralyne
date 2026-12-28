use super::*;

pub(crate) async fn dispatch_tool_call(
    tool_name: &str,
    args_json: Option<&serde_json::Value>,
    state: State<'_, AppState>,
    conv_id: i64,
    window: &tauri::Window,
    screen_image: &mut Option<String>,
) -> String {
    // Content arguments may arrive as an array of lines (models use this to
    // avoid escaping '\n' inside JSON strings) - join them into a string.
    // Then repair degenerate mid-token line breaks instead of rejecting.
    let normalized = normalize_line_array_args(tool_name, args_json);
    let base_args = normalized.as_ref().or(args_json);
    let repaired = base_args.and_then(|a| repair_token_split_breaks(tool_name, Some(a)));
    let args_json = repaired.as_ref().or(base_args);
    if let Some(err) = sanitize_tool_arguments(tool_name, args_json) {
        return err;
    }
    // Screen-capture tools: re-validate availability at execution time so a
    // stale call (Vision disabled or model switched after the request was
    // built) is rejected instead of capturing the screen anyway.
    if tool_name == "list_monitors" || tool_name == "capture_screen" {
        return dispatch_screen_tool(tool_name, args_json, &state, screen_image).await;
    }
    // Any tool other than ask_user breaks the consecutive-question streak.
    if tool_name != "ask_user" {
        ask_user_streaks()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&conv_id);
    }
    match tool_name {
        "get_project_info" => {
            match crate::commands::project::get_project_info(conv_id, state.clone()).await {
                Ok(info) => serde_json::to_string_pretty(&info)
                    .unwrap_or_else(|_| "Failed to serialize project info".to_string()),
                Err(e) => format!("Error getting project info: {}", e),
            }
        }
        "list_files" => {
            let path_filter = args_json
                .and_then(|a| a.get("path_filter"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let extension_filter = args_json
                .and_then(|a| a.get("extension_filter"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let project = args_json
                .and_then(|a| a.get("project"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            // Surface the absolute root: tools that need absolute paths
            // (MCP open_binary, run_command) must join it with the relative
            // paths below — without it small models guess and mangle
            // separators/spaces in Windows paths.
            let project_root = crate::edit_engine::resolve_project(
                state.db.as_ref(),
                conv_id,
                project.as_deref(),
            )
            .map(|p| p.root_path)
            .unwrap_or_default();
            match crate::commands::project::list_files(
                conv_id,
                path_filter,
                extension_filter,
                project,
                state.clone(),
            )
            .await
            {
                Ok(files) => {
                    // Return compact deduplicated paths only - full ProjectFile
                    // structs waste thousands of prompt tokens on every turn.
                    // Cap the listing: a huge project would otherwise serialize
                    // tens of thousands of paths into one tool result.
                    const MAX_LISTED_FILES: usize = 5000;
                    let mut seen = std::collections::HashSet::new();
                    let total = files.len();
                    let mut paths: Vec<String> = files
                        .iter()
                        .take(MAX_LISTED_FILES)
                        .map(|f| f.relative_path.replace('\\', "/"))
                        .filter(|p| seen.insert(p.clone()))
                        .collect();
                    if total > MAX_LISTED_FILES {
                        paths.push(format!(
                            "[… {} more file(s) not shown — use path_filter or extension_filter to narrow …]",
                            total - MAX_LISTED_FILES
                        ));
                    }
                    let mut out = String::new();
                    if !project_root.is_empty() {
                        out.push_str(&format!("Project root: {}\n", project_root));
                    }
                    out.push_str(
                        &serde_json::to_string_pretty(&paths)
                            .unwrap_or_else(|_| "Failed to serialize files".to_string()),
                    );
                    out
                }
                Err(e) => format!("Error listing files: {}", e),
            }
        }
        "read_file" => {
            let relative_path = args_json
                .and_then(|a| a.get("relative_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let line_start = args_json
                .and_then(|a| a.get("line_start"))
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            let line_end = args_json
                .and_then(|a| a.get("line_end"))
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            let project = args_json
                .and_then(|a| a.get("project"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match crate::commands::project::read_file(
                conv_id,
                relative_path,
                line_start,
                line_end,
                project,
                state.clone(),
            )
            .await
            {
                Ok(content) => content,
                Err(e) => format!("Error reading file: {}", e),
            }
        }
        "read_paste" | "get_paste_info" | "search_paste" => {
            let paste_id = args_json
                .and_then(|a| a.get("paste_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let vault = crate::paste_vault::PasteVault::global();
            match tool_name {
                "read_paste" => {
                    let line_start = args_json
                        .and_then(|a| a.get("line_start"))
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    let line_end = args_json
                        .and_then(|a| a.get("line_end"))
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    vault
                        .tool_read(state.db.as_ref(), &paste_id, conv_id, line_start, line_end)
                        .unwrap_or_else(|e| format!("Error: {}", e))
                }
                "get_paste_info" => vault
                    .tool_info(state.db.as_ref(), &paste_id, conv_id)
                    .unwrap_or_else(|e| format!("Error: {}", e)),
                "search_paste" => {
                    let query = args_json
                        .and_then(|a| a.get("query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let context_lines = args_json
                        .and_then(|a| a.get("context_lines"))
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    vault
                        .tool_search(state.db.as_ref(), &paste_id, conv_id, &query, context_lines)
                        .unwrap_or_else(|e| format!("Error: {}", e))
                }
                _ => unreachable!(),
            }
        }
        "search_text" => {
            let query = args_json
                .and_then(|a| a.get("query"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let case_sensitive = args_json
                .and_then(|a| a.get("case_sensitive"))
                .and_then(|v| v.as_bool());
            match crate::commands::project::search_text(
                conv_id,
                query,
                case_sensitive,
                state.clone(),
            )
            .await
            {
                Ok(results) => serde_json::to_string_pretty(&results)
                    .unwrap_or_else(|_| "Failed to serialize search results".to_string()),
                Err(e) => format!("Error searching text: {}", e),
            }
        }
        "find_references" => {
            let symbol = args_json
                .and_then(|a| a.get("symbol"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match crate::commands::project::find_references(conv_id, symbol, state.clone()).await {
                Ok(results) => serde_json::to_string_pretty(&results)
                    .unwrap_or_else(|_| "Failed to serialize reference results".to_string()),
                Err(e) => format!("Error finding references: {}", e),
            }
        }
        "get_project_dependencies" => {
            match crate::commands::project::get_project_dependencies(conv_id, state.clone()).await {
                Ok(deps) => serde_json::to_string_pretty(&deps)
                    .unwrap_or_else(|_| "Failed to serialize dependencies".to_string()),
                Err(e) => format!("Error getting dependencies: {}", e),
            }
        }
        "apply_patch" => {
            let relative_path = args_json
                .and_then(|a| a.get("relative_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let old_content = args_json
                .and_then(|a| a.get("old_content"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let new_content = args_json
                .and_then(|a| a.get("new_content"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match crate::commands::project::apply_patch(
                conv_id,
                relative_path,
                old_content,
                new_content,
                state.clone(),
            )
            .await
            {
                Ok(result) => result,
                Err(e) => format!("Error applying patch: {}", e),
            }
        }
        "run_project_check" => {
            let check_type = args_json
                .and_then(|a| a.get("check_type"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match crate::commands::project::run_project_check(conv_id, check_type, state.clone())
                .await
            {
                Ok(result) => serde_json::to_string_pretty(&result)
                    .unwrap_or_else(|_| "Failed to serialize check result".to_string()),
                Err(e) => format!("Error running project check: {}", e),
            }
        }
        "internet_search" => {
            if !crate::net::is_online() {
                return "Error: no internet connection — web search is unavailable while offline.".to_string();
            }
            let query = args_json
                .and_then(|a| a.get("query"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let time_range = args_json
                .and_then(|a| a.get("time_range"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mode = args_json
                .and_then(|a| a.get("mode"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match crate::commands::web::duckduckgo_search(query, time_range, mode, state.clone())
                .await
            {
                Ok(result) => serde_json::to_string_pretty(&result)
                    .unwrap_or_else(|_| "Failed to serialize search results".to_string()),
                Err(e) => format!("Error performing DuckDuckGo search: {}", e),
            }
        }
        "open_webpage" => {
            if !crate::net::is_online() {
                return "Error: no internet connection — opening web pages is unavailable while offline.".to_string();
            }
            let urls = args_json
                .and_then(|a| a.get("urls"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_else(Vec::new);
            let include_metadata = args_json
                .and_then(|a| a.get("include_metadata"))
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match crate::commands::web::open_webpage(urls, include_metadata, state.clone()).await {
                Ok(result) => serde_json::to_string_pretty(&result)
                    .unwrap_or_else(|_| "Failed to serialize webpage content".to_string()),
                Err(e) => format!("Error opening webpage: {}", e),
            }
        }
        // ---- Workspace cross-conversation tools ----
        // All of them require the current conversation to belong to a
        // workspace and stay strictly inside its boundary.
        "list_project_chats" | "search_project_chats" | "get_project_chat_summary"
        | "read_project_chat" | "get_project_memory" | "update_project_memory"
        | "search_project_knowledge" | "read_workspace_file" => {
            let db = state.db.as_ref();
            let workspace = match db.get_workspace_for_conversation(conv_id) {
                Ok(Some(ws)) => ws,
                Ok(None) => {
                    return "Error: this chat does not belong to a workspace. \
                            These tools are only available inside a workspace chat."
                        .to_string();
                }
                Err(e) => return format!("Error resolving workspace: {}", e),
            };
            let ws_id = workspace.id;

            match tool_name {
                "list_project_chats" => {
                    match db.get_workspace_chats(ws_id) {
                        Ok(chats) => {
                            let list: Vec<serde_json::Value> = chats
                                .iter()
                                .map(|c| serde_json::json!({
                                    "id": c.id,
                                    "title": c.title,
                                    "updated_at": c.updated_at,
                                    "is_current": c.id == conv_id,
                                }))
                                .collect();
                            serde_json::to_string_pretty(&list)
                                .unwrap_or_else(|_| "Failed to serialize chats".to_string())
                        }
                        Err(e) => format!("Error listing workspace chats: {}", e),
                    }
                }
                "search_project_chats" => {
                    let query = args_json
                        .and_then(|a| a.get("query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let limit = args_json
                        .and_then(|a| a.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(20)
                        .min(100) as usize;
                    match db.search_workspace_messages(ws_id, &query, limit * 2 + 10) {
                        Ok(hits) => {
                            // Exclude the current conversation: these tools
                            // exist to consult OTHER chats of the workspace.
                            let filtered: Vec<_> =
                                hits.into_iter().filter(|h| h.conversation_id != conv_id).take(limit).collect();
                            serde_json::to_string_pretty(&filtered)
                                .unwrap_or_else(|_| "Failed to serialize search hits".to_string())
                        }
                        Err(e) => format!("Error searching workspace chats: {}", e),
                    }
                }
                "get_project_chat_summary" => {
                    let chat_ref = args_json
                        .and_then(|a| a.get("chat"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    match db.find_workspace_chat(ws_id, &chat_ref) {
                        Ok(Some(chat)) => {
                            let summary = db.get_latest_summary_text(chat.id).unwrap_or(None);
                            let msg_count = db
                                .get_messages_bounded(chat.id, 0, 0, 1)
                                .map(|(_, t)| t)
                                .unwrap_or(0);
                            serde_json::json!({
                                "conversation_id": chat.id,
                                "title": chat.title,
                                "message_count": msg_count,
                                "summary": summary,
                            })
                            .to_string()
                        }
                        Ok(None) => format!(
                            "Error: no unique chat matching '{}' found in this workspace",
                            chat_ref
                        ),
                        Err(e) => format!("Error resolving chat: {}", e),
                    }
                }
                "read_project_chat" => {
                    let chat_ref = args_json
                        .and_then(|a| a.get("chat"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let offset = args_json
                        .and_then(|a| a.get("offset"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize;
                    let limit = args_json
                        .and_then(|a| a.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(20)
                        .min(60) as usize;
                    match db.find_workspace_chat(ws_id, &chat_ref) {
                        Ok(Some(chat)) => {
                            if chat.id == conv_id {
                                return "Error: cannot read the current chat with this tool; \
                                        use your own context instead."
                                    .to_string();
                            }
                            match db.get_messages_bounded(chat.id, offset, limit, 2000) {
                                Ok((messages, total)) => {
                                    let out: Vec<serde_json::Value> = messages
                                        .iter()
                                        .map(|m| serde_json::json!({
                                            "message_id": m.id,
                                            "role": m.role,
                                            "created_at": m.created_at.to_rfc3339(),
                                            "content": m.content,
                                        }))
                                        .collect();
                                    serde_json::json!({
                                        "conversation_id": chat.id,
                                        "title": chat.title,
                                        "total_messages": total,
                                        "offset": offset,
                                        "returned": out.len(),
                                        "messages": out,
                                    })
                                    .to_string()
                                }
                                Err(e) => format!("Error reading chat: {}", e),
                            }
                        }
                        Ok(None) => format!(
                            "Error: no unique chat matching '{}' found in this workspace",
                            chat_ref
                        ),
                        Err(e) => format!("Error resolving chat: {}", e),
                    }
                }
                "get_project_memory" => {
                    let include_obsolete = args_json
                        .and_then(|a| a.get("include_obsolete"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    match db.list_workspace_memory(ws_id, include_obsolete) {
                        Ok(mem) => serde_json::to_string_pretty(&mem)
                            .unwrap_or_else(|_| "Failed to serialize memory".to_string()),
                        Err(e) => format!("Error reading workspace memory: {}", e),
                    }
                }
                "update_project_memory" => {
                    let memory_key = args_json
                        .and_then(|a| a.get("memory_key"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let category = args_json
                        .and_then(|a| a.get("category"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("fact")
                        .to_string();
                    let content = args_json
                        .and_then(|a| a.get("content"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if memory_key.trim().is_empty() || content.trim().is_empty() {
                        return "Error: memory_key and content are required".to_string();
                    }
                    if !["fact", "decision", "extracted", "hypothesis"].contains(&category.as_str()) {
                        return "Error: invalid category (fact|decision|extracted|hypothesis)".to_string();
                    }
                    // AI writes always land as 'proposed' — never 'confirmed'.
                    match db.upsert_workspace_memory(
                        ws_id,
                        &memory_key,
                        &category,
                        &content,
                        "medium",
                        Some(conv_id),
                        None,
                        "proposed",
                    ) {
                        Ok(id) => format!(
                            "Memory proposal recorded (id {}). It stays 'proposed' until the user validates it.",
                            id
                        ),
                        Err(e) => format!("Error updating workspace memory: {}", e),
                    }
                }
                "search_project_knowledge" => {
                    let query = args_json
                        .and_then(|a| a.get("query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let limit = args_json
                        .and_then(|a| a.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(20)
                        .min(100) as usize;
                    let hits = db.search_workspace_messages(ws_id, &query, limit * 2 + 10);
                    let mem = db.search_workspace_memory(ws_id, &query, limit);
                    match (hits, mem) {
                        (Ok(h), Ok(m)) => {
                            let filtered: Vec<_> = h
                                .into_iter()
                                .filter(|hit| hit.conversation_id != conv_id)
                                .take(limit)
                                .collect();
                            serde_json::json!({
                                "chat_hits": filtered,
                                "memory_hits": m,
                            })
                            .to_string()
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            format!("Error searching workspace knowledge: {}", e)
                        }
                    }
                }
                "read_workspace_file" => {
                    let file_ref = args_json
                        .and_then(|a| a.get("file"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if file_ref.trim().is_empty() {
                        return "Error: 'file' (id or name) is required".to_string();
                    }
                    let db_owned = state.db.clone();
                    let result = tokio::time::timeout(
                        std::time::Duration::from_secs(60),
                        tokio::task::spawn_blocking(move || -> Result<String, String> {
                            let ws_file = db_owned
                                .as_ref()
                                .find_workspace_file(ws_id, &file_ref)
                                .map_err(|e| e.to_string())?
                                .ok_or_else(|| {
                                    format!("No workspace file matching '{}'", file_ref)
                                })?;
                            let temp = crate::core::TempAttachment {
                                id: ws_file.id.clone(),
                                original_path: ws_file.file_path.clone(),
                                original_name: ws_file.original_name.clone(),
                                size_bytes: ws_file.size_bytes.max(0) as u64,
                                mime_type: ws_file.mime_type.clone(),
                                extension: ws_file.extension.clone(),
                                status: crate::core::AttachmentStatus::Ready,
                            };
                            let content = db_owned
                                .as_ref()
                                .extract_file_content(&temp)
                                .map_err(|e| format!("Extraction failed: {}", e))?;
                            let text = content.extracted_text.unwrap_or_default();
                            const MAX_CHARS: usize = 20_000;
                            let bounded = if text.chars().count() > MAX_CHARS {
                                let mut t: String = text.chars().take(MAX_CHARS).collect();
                                t.push_str("\n\n[... content truncated ...]");
                                t
                            } else {
                                text
                            };
                            Ok(format!(
                                "File: {} ({}, {} bytes)\n\n{}",
                                ws_file.original_name, ws_file.extension, ws_file.size_bytes, bounded
                            ))
                        }),
                    )
                    .await;
                    match result {
                        Ok(Ok(Ok(text))) => text,
                        Ok(Ok(Err(e))) => format!("Error reading workspace file: {}", e),
                        Ok(Err(e)) => format!("Error reading workspace file: {}", e),
                        Err(_) => "Error: reading the file timed out".to_string(),
                    }
                }
                _ => unreachable!(),
            }
        }
        "list_skills" | "search_skills" | "get_skill_info" | "read_skill"
        | "list_subskills" | "read_subskill" => {
            let mgr = crate::skills::SkillManager::global();
            let db = state.db.as_ref();
            match tool_name {
                "list_skills" => {
                    let query = args_json
                        .and_then(|a| a.get("query"))
                        .and_then(|v| v.as_str());
                    mgr.tool_list(db, query).unwrap_or_else(|e| format!("Error: {}", e))
                }
                "search_skills" => {
                    let query = args_json
                        .and_then(|a| a.get("query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    mgr.tool_search(db, &query).unwrap_or_else(|e| format!("Error: {}", e))
                }
                "get_skill_info" => {
                    let skill_id = args_json
                        .and_then(|a| a.get("skill_id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    mgr.tool_info(db, &skill_id).unwrap_or_else(|e| format!("Error: {}", e))
                }
                "read_skill" => {
                    let skill_id = args_json
                        .and_then(|a| a.get("skill_id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let file = args_json
                        .and_then(|a| a.get("file"))
                        .and_then(|v| v.as_str());
                    mgr.tool_read(&skill_id, file).unwrap_or_else(|e| format!("Error: {}", e))
                }
                "list_subskills" => {
                    let skill_id = args_json
                        .and_then(|a| a.get("skill_id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    mgr.tool_list_subskills(&skill_id).unwrap_or_else(|e| format!("Error: {}", e))
                }
                "read_subskill" => {
                    let skill_id = args_json
                        .and_then(|a| a.get("skill_id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    mgr.tool_read_subskill(&skill_id).unwrap_or_else(|e| format!("Error: {}", e))
                }
                _ => unreachable!(),
            }
        }
        "ask_user" => {
            // Poll THIS conversation's cancellation token: a global flag
            // would let a stop in another chat interrupt this wait (and
            // vice versa).
            let cancel = state
                .cancel_token(conv_id)
                .unwrap_or_else(|| std::sync::Arc::new(tokio::sync::Mutex::new(false)));
            ask_user_blocking(args_json, window, conv_id, &cancel).await
        }
        "task_plan" => crate::taskflow::handle_task_plan(
            args_json,
            state.db.as_ref(),
            conv_id,
            Some(window),
        ),
        _ => {
            // Route remaining tools (write_file, edit_file, run_command,
            // search_in_files, create_directory, ...) to the ToolExecutor
            let args_str = args_json
                .map(|v| serde_json::to_string(v).unwrap_or_default())
                .unwrap_or_default();
            match state
                .tool_executor
                .execute_by_name(tool_name, &args_str, conv_id)
                .await
            {
                Ok(result) => result,
                Err(e) => format!("Tool execution error: {}", e),
            }
        }
    }
}

/// Exec-time gate for screen-capture tools. Re-checks BOTH conditions on
/// every call: Vision setting enabled AND the currently loaded model
/// verifiably supports image input. A call emitted before the user
/// disabled Vision or switched to a text-only model is rejected here.
async fn screen_tools_guard(state: &State<'_, AppState>) -> Option<String> {
    let enabled = state.engine_guard().await.screen_tools_enabled();
    if enabled {
        None
    } else {
        Some(
            "Error: screen capture is unavailable - the selected model does not support \
             image input or the Vision setting is disabled. Do not retry; answer without \
             screen capture or ask the user to enable Vision / pick a vision model."
                .to_string(),
        )
    }
}

async fn dispatch_screen_tool(
    tool_name: &str,
    args_json: Option<&serde_json::Value>,
    state: &State<'_, AppState>,
    screen_image: &mut Option<String>,
) -> String {
    if let Some(err) = screen_tools_guard(state).await {
        return err;
    }
    match tool_name {
        "list_monitors" => match crate::vision::list_monitors() {
            Ok(monitors) => serde_json::to_string_pretty(&monitors)
                .unwrap_or_else(|_| "Failed to serialize monitor list".to_string()),
            Err(e) => format!("Error listing monitors: {}", e),
        },
        "capture_screen" => {
            let monitor_id = args_json
                .and_then(|a| a.get("monitor_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let include_cursor = args_json
                .and_then(|a| a.get("include_cursor"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            // Resolution is selected internally from the configured
            // context window — the model cannot override it via arguments.
            // Use the engine's real spawn ctx: current_config can be 0
            // (Auto) while the fit engine picks the actual n_ctx.
            let context_tokens = state.engine_guard().await.get_context_length();
            match crate::vision::capture_monitor(&monitor_id, include_cursor, context_tokens) {
                Ok(cap) => {
                    *screen_image = Some(cap.data_url);
                    serde_json::to_string_pretty(&cap.info)
                        .unwrap_or_else(|_| "Screenshot captured".to_string())
                }
                Err(e) => e,
            }
        }
        _ => unreachable!(),
    }
}
