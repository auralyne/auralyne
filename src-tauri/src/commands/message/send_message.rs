use super::*;

/// `call_tool` meta-calls wrap a real tool name + arguments object.
/// Unwrap them BEFORE dedup, result budgets, paste gates, diffs and
/// history recording so the whole pipeline treats the call exactly like
/// a direct invocation of the inner tool (read_file via call_tool gets
/// the large-result budget, write_file clears the dedup cache, etc.).
/// Malformed wraps and meta/MCP inner names are left untouched so the
/// executor can return a proper error to the model.
fn effective_tool_call(tc: &crate::core::StreamingToolCall) -> crate::core::StreamingToolCall {
    if tc.name != "call_tool" {
        return tc.clone();
    }
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&tc.arguments) else {
        return tc.clone();
    };
    let Some(inner_name) = args
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return tc.clone();
    };
    if inner_name == "call_tool"
        || inner_name == "search_tools"
        || inner_name.starts_with("mcp__")
    {
        return tc.clone();
    }
    // Sticky exposure: the unwrap bypasses execute_call_tool, so the
    // activation that keeps the schema visible next turn must happen
    // here — history records the INNER name, and without this the model
    // would imitate a direct call to a tool that is no longer exposed.
    crate::core::tool_filter::activate_tool(inner_name);
    // `arguments` is normally an object; tolerate a JSON-encoded string.
    let mut inner_args = match args.get("arguments") {
        Some(serde_json::Value::String(s)) => {
            serde_json::from_str::<serde_json::Value>(s)
                .unwrap_or_else(|_| serde_json::Value::String(s.clone()))
        }
        Some(v) => v.clone(),
        None => serde_json::json!({}),
    };
    // The optional "description" argument sits NEXT TO name/arguments on
    // the wrapper — move it inside so the existing extraction picks it up.
    if let Some(desc) = args.get("description").and_then(|v| v.as_str()) {
        if let Some(obj) = inner_args.as_object_mut() {
            obj.entry("description".to_string())
                .or_insert_with(|| serde_json::json!(desc));
        }
    }
    crate::core::StreamingToolCall {
        id: tc.id.clone(),
        index: tc.index,
        name: inner_name.to_string(),
        arguments: serde_json::to_string(&inner_args)
            .unwrap_or_else(|_| "{}".to_string()),
    }
}

#[tauri::command]
pub async fn send_message(
    conversation_id: Option<i64>,
    content: String,
    _model: String, // Ignored - use the model actually loaded in backend
    _max_tokens: i32,
    _temperature: f32,
    _top_p: f32,
    thinking_mode: bool,
    attachments: Option<Vec<String>>, // File paths of attachments
    paste_ids: Option<Vec<String>>,   // Paste Vault document ids referenced by this message
    operation_mode: Option<String>,
    // Regenerate support: messages with id > horizon are kept in the DB
    // (they stay visible in the UI) but excluded from the model context,
    // except the user message inserted by this very call.
    context_horizon_id: Option<i64>,
    state: State<'_, AppState>,
    window: tauri::Window,
) -> Result<crate::core::LlamaResponse, String> {
    // Ask/Code are merged into one agent mode: operation_mode stays Code for
    // tool filtering/sampling, and the conversation's tools_enabled flag is
    // the real gate — disabled tools send no schemas at all.
    let _requested_mode = operation_mode.as_deref().unwrap_or("agent");
    let operation_mode = OperationMode::Code;

    let send_start = std::time::Instant::now();
    println!("[MODE] Operation mode: {:?}", operation_mode);
    println!("[SEND] enter conv={:?} content_len={}", conversation_id, content.len());

    // Severity-max chat screening: sexual content involving minors,
    // sexual violence and serious-crime facilitation are refused
    // before reaching ANY model — including uncensored local ones.
    // (Media generation has its own richer pipeline-level screen.)
    if let Err(reason) = crate::media::safety::check_chat_severity(&content) {
        crate::logging::log_info_backend(&format!(
            "[Safety] chat message blocked: {}",
            reason
        ));
        return Err(format!("Request blocked by content policy: {}", reason));
    }

    // Get the actual model loaded in the backend
    let mut current_model = state.current_model.lock().await.clone();
    println!("[INFERENCE] Current loaded model: {}", current_model);

    // Auto-recovery: the selected local model file may have been deleted
    // or truncated outside the app (disk cleanup, failed/interrupted
    // download). Resolve it before generation — when it's gone, switch
    // to another installed model instead of letting llama-server fail
    // every send with a raw "file does not exist".
    if *state.engine_kind.lock().await == crate::providers::EngineKind::Local {
        let models_dir = state.model_downloader.dir().await;
        let resolved_ok = crate::core::resolve_model_file(&models_dir, &current_model)
            .map(|p| {
                std::fs::metadata(&p)
                    .map(|m| m.len() > 1_000_000)
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !resolved_ok {
            let discovered = crate::core::discover_local_models(&models_dir);
            match discovered.first() {
                Some(fallback) => {
                    let missing = current_model.clone();
                    let next = fallback.name.clone();
                    println!(
                        "[ENGINE] model file missing or truncated ({}), auto-switching to {}",
                        missing, next
                    );
                    match crate::commands::model::switch_model_impl(
                        next.clone(),
                        Some(true),
                        state.inner(),
                    )
                    .await
                    {
                        Ok(_) => {
                            current_model = next.clone();
                            let _ = window.emit(
                                "model_auto_switched",
                                serde_json::json!({ "from": missing, "to": next }),
                            );
                        }
                        Err(e) => {
                            return Err(format!(
                                "The selected model file is missing ({}) and switching to '{}' failed: {}",
                                missing, next, e
                            ));
                        }
                    }
                }
                None => {
                    return Err(
                        "The selected model file is missing and no other models are installed. Download a model from the Marketplace."
                            .into(),
                    );
                }
            }
        }
    }

    // Create conversation if needed. A provided id can be stale: the row
    // may have been deleted while the message sat in the model-switch
    // queue (empty-chat purge) or by retention cleanup. Using it anyway
    // violates the messages -> conversations FK and fails the whole send
    // with a cryptic "FOREIGN KEY constraint failed" — fall back to a
    // fresh conversation so the message still gets answered.
    let conv_id = match conversation_id {
        Some(id) => match state.db.get_conversation(id) {
            Ok(Some(_)) => id,
            Ok(None) => {
                println!(
                    "[SEND] conversation {} no longer exists - creating a new one",
                    id
                );
                state
                    .db
                    .create_conversation("New Chat", "")
                    .map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        },
        None => state
            .db
            .create_conversation("New Chat", "")
            .map_err(|e| e.to_string())?,
    };

    // Per-conversation cancellation: a fresh token scoped to THIS chat.
    // The previous single global flag was reset by every new send, so a
    // message sent in another chat silently un-cancelled a still running
    // generation here (zombie streams kept emitting into the UI).
    let generation_cancelled = state.register_cancel(conv_id);
    struct CancelTokenGuard<'a> {
        app: &'a AppState,
        conv_id: i64,
    }
    impl Drop for CancelTokenGuard<'_> {
        fn drop(&mut self) {
            self.app.unregister_cancel(self.conv_id);
        }
    }
    let _cancel_guard = CancelTokenGuard {
        app: state.inner(),
        conv_id,
    };

    // Pin llama-server for the whole agentic turn: between tool iterations
    // no HTTP request is in flight, and tool execution / ask_user waits can
    // exceed the idle timeout — without this the watchdog would unload the
    // server mid-task and force a full reload plus prompt re-evaluation.
    // The guard is RAII: it releases on every return path, including errors
    // and user cancellation.
    println!("[SEND] waiting engine_guard t={:?}", send_start.elapsed());
    let mut waited = 0u32;
    let _session_guard = loop {
        match tokio::time::timeout(
            std::time::Duration::from_secs(15),
            state.engine_guard(),
        )
        .await
        {
            Ok(g) => break g.begin_inference(),
            Err(_) => {
                waited += 15;
                println!(
                    "[SEND] still waiting on engine_guard after {}s t={:?}",
                    waited,
                    send_start.elapsed()
                );
            }
        }
    };
    println!("[SEND] engine_guard acquired t={:?}", send_start.elapsed());

    // VRAM arbitration: when the local engine will (re)spawn llama-server
    // for this turn, media's sd-server must yield the GPU first. It
    // respawns lazily on the next media job — the chat context lives in
    // the DB so the restart is transparent. Skipped for API engines and
    // when llama-server is already resident (both can coexist).
    {
        let kind = *state.engine_kind.lock().await;
        if kind == crate::providers::EngineKind::Local {
            let resident = state
                .llama
                .lock()
                .await
                .server_process
                .lock()
                .await
                .is_some();
            if !resident {
                state.media.release_for_chat().await;
            }
        }
    }

    eprintln!("[SEND] conv_id={} content_len={} attachments={:?} paste_ids={:?}",
        conv_id, content.len(),
        attachments.as_ref().map(|a| a.len()),
        paste_ids.as_ref().map(|p| p.len()));

    // Load user settings for image size limit
    let user_settings = state.db.get_user_settings().ok();
    let max_image_dimension = user_settings
        .as_ref()
        .map(|s| s.max_image_dimension as u32)
        .unwrap_or(1536);

    // A new user message starts a fresh ask_user streak for this conversation.
    ask_user_streaks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&conv_id);

    // TaskFlow: each send is a new generation - drop any previous in-memory
    // plan (persisted plans stay in the DB for history).
    crate::taskflow::begin_generation(conv_id, None);

    // --- Paste Vault: link documents referenced by this message ---------
    // The message only carries compact references; the model must read the
    // documents through the read_paste/search_paste/get_paste_info tools.
    let vault = crate::paste_vault::PasteVault::global();
    let mut paste_doc_ids: Vec<String> = paste_ids.unwrap_or_default();
    // Regeneration replays the stored message which already contains the
    // reference block — recover the ids from it so the read gate still applies.
    for pid in crate::paste_vault::PasteVault::ids_in_content(&content) {
        if !paste_doc_ids.contains(&pid) {
            paste_doc_ids.push(pid);
        }
    }

    let mut paste_block = String::new();
    // Paste ids that still require a successful read before the model may
    // answer about them (per-conversation coverage checked below).
    let mut pending_paste_reads: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    if !paste_doc_ids.is_empty() {
        let mut lines = vec![
            "[Paste Vault] The user attached pasted document(s) to this message. You MUST call the read_paste tool for each paste_id below before answering questions about their content. For large documents read progressively with line_start/line_end, or locate a passage with search_paste first.".to_string(),
        ];
        for pid in &paste_doc_ids {
            match vault.attach_to_message(state.db.as_ref(), pid, conv_id) {
                Ok(doc) => {
                    let covered = vault.is_fully_covered(state.db.as_ref(), &doc.id, conv_id);
                    if doc.line_count > 0 && !covered {
                        pending_paste_reads.insert(doc.id.clone());
                    }
                    lines.push(format!(
                        "- paste_id=\"{}\" | name=\"{}\" | {} chars | {} lines | ~{} tokens est. | status: {} | expires: {}",
                        doc.id,
                        doc.filename,
                        doc.character_count,
                        doc.line_count,
                        doc.character_count / 4,
                        doc.status,
                        doc.expires_at
                    ));
                }
                Err(e) => {
                    lines.push(format!("- paste_id=\"{}\" | UNAVAILABLE: {}", pid, e));
                }
            }
        }
        paste_block = format!("\n\n{}", lines.join("\n"));
    }

    eprintln!("[SEND] paste vault done, entering attachment loop");
    // Keep the raw paths: they feed the SESSION CONTEXT block even when the
    // file was not (yet) recorded in the attachments table.
    // The same file dropped twice must not produce duplicate image parts.
    let mut attachment_paths = attachments.clone().unwrap_or_default();
    {
        let mut seen = std::collections::HashSet::new();
        attachment_paths.retain(|p| seen.insert(p.clone()));
    }

    // --- Multimodal: image/video/audio attachments take the mtmd path -
    // Media files are validated (extension + magic bytes + size), encoded
    // as base64 and attached to the CURRENT user message as `image_url` /
    // `input_video` / `input_audio` content parts. Documents keep the
    // text-extraction path.
    let media_kind_of = |p: &str| -> Option<&'static str> {
        let ext = std::path::Path::new(p)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if crate::vision::is_image_extension(ext) {
            Some("image")
        } else if crate::vision::is_video_extension(ext) {
            Some("video")
        } else if crate::vision::is_audio_extension(ext) {
            Some("audio")
        } else {
            None
        }
    };
    let has_media = attachment_paths.iter().any(|p| media_kind_of(p).is_some());
    let mut prepared_images: Vec<crate::vision::PreparedImage> = Vec::new();
    let mut prepared_videos: Vec<crate::vision::PreparedVideo> = Vec::new();
    let mut prepared_audios: Vec<crate::vision::PreparedAudio> = Vec::new();
    let mut document_paths: Vec<String> = Vec::new();
    if has_media {
        // Per-modality gate on the loaded model's GGUF-detected
        // capabilities: the mmproj's clip.has_*_encoder keys decide,
        // with architecture families as fallback.
        let media_caps = state.engine_guard().await.media_capabilities();
        use crate::core::CapabilityStatus as CS;
        let mut need = [false; 3]; // image, video, audio
        for p in &attachment_paths {
            match media_kind_of(p) {
                Some("image") => need[0] = true,
                Some("video") => need[1] = true,
                Some("audio") => need[2] = true,
                _ => {}
            }
        }
        // No projector at all is a different failure than "wrong
        // modality": surface the missing-component error for it.
        if media_caps.image == CS::Unsupported
            && media_caps.video == CS::Unsupported
            && media_caps.audio == CS::Unsupported
            && media_caps.reason.contains("no mmproj")
        {
            return Err(crate::vision::error::component_missing(
                &current_model,
                "mmproj projector",
            )
            .to_string());
        }
        for (flag, status, label) in [
            (need[0], &media_caps.image, "image"),
            (need[1], &media_caps.video, "video"),
            (need[2], &media_caps.audio, "audio"),
        ] {
            if !flag {
                continue;
            }
            if *status != CS::Supported {
                let detail = if *status == CS::Unknown {
                    format!("{} capability could not be verified ({})", label, media_caps.reason)
                } else {
                    format!("{} input requires a model whose projector supports {} ({})", label, label, media_caps.reason)
                };
                return Err(crate::vision::error::not_supported(&current_model, &detail).to_string());
            }
        }

        let mut image_count = 0usize;
        let mut video_count = 0usize;
        let mut audio_count = 0usize;
        for p in &attachment_paths {
            match media_kind_of(p) {
                Some("video") => {
                    video_count += 1;
                    if video_count > crate::vision::video::MAX_VIDEOS_PER_MESSAGE {
                        return Err(crate::vision::error::image_invalid(
                            "(message)",
                            &format!(
                                "too many videos: max {} per message",
                                crate::vision::video::MAX_VIDEOS_PER_MESSAGE
                            ),
                        )
                        .to_string());
                    }
                    match crate::vision::prepare_video(std::path::Path::new(p)) {
                        Ok(vid) => {
                            println!(
                                "[VISION] prepared video '{}' ({} bytes, {})",
                                vid.file_name, vid.size_bytes, vid.mime
                            );
                            prepared_videos.push(vid);
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
                Some("audio") => {
                    audio_count += 1;
                    if audio_count > crate::vision::audio::MAX_AUDIOS_PER_MESSAGE {
                        return Err(crate::vision::error::image_invalid(
                            "(message)",
                            &format!(
                                "too many audio files: max {} per message",
                                crate::vision::audio::MAX_AUDIOS_PER_MESSAGE
                            ),
                        )
                        .to_string());
                    }
                    match crate::vision::prepare_audio(std::path::Path::new(p)) {
                        Ok(aud) => {
                            println!(
                                "[VISION] prepared audio '{}' ({} bytes, {})",
                                aud.file_name, aud.size_bytes, aud.mime
                            );
                            prepared_audios.push(aud);
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
                Some("image") => {
                    image_count += 1;
                    if image_count > crate::vision::image::MAX_IMAGES_PER_MESSAGE {
                        return Err(crate::vision::error::image_invalid(
                            "(message)",
                            &format!(
                                "too many images: max {} per message",
                                crate::vision::image::MAX_IMAGES_PER_MESSAGE
                            ),
                        )
                        .to_string());
                    }
                    match crate::vision::prepare_image(std::path::Path::new(p), max_image_dimension) {
                        Ok(img) => {
                            println!(
                                "[VISION] prepared image '{}' ({} bytes, {})",
                                img.file_name, img.size_bytes, img.mime
                            );
                            prepared_images.push(img);
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
                _ => document_paths.push(p.clone()),
            }
        }
    } else {
        document_paths = attachment_paths.clone();
    }

    // Process attachments if provided
    let mut attachment_contents = Vec::new();
    for file_path in document_paths {
        {
            eprintln!("[SEND] attachment path: '{}'", file_path);
            // Create temp attachment for processing
            let temp_attachment = crate::core::TempAttachment {
                id: format!("temp_{}", uuid::Uuid::new_v4()),
                original_path: file_path.clone(),
                original_name: std::path::PathBuf::from(&file_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string(),
                size_bytes: std::fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0),
                mime_type: None,
                extension: std::path::PathBuf::from(&file_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_string(),
                status: crate::core::AttachmentStatus::Ready,
            };

            eprintln!(
                "[Attachment] Extracting '{}' from '{}' ({} bytes, ext='{}')",
                temp_attachment.original_name, file_path, temp_attachment.size_bytes, temp_attachment.extension
            );
            // Extract content on the blocking pool with a hard timeout:
            // pdf-extract can loop forever on malformed PDFs, and a stuck
            // extraction must not freeze the whole backend. On timeout the
            // file is skipped (the blocking thread leaks but stays harmless).
            let db = state.db.clone();
            let ta = temp_attachment.clone();
            let extract_result = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                tokio::task::spawn_blocking(move || {
                    db.as_ref().extract_file_content(&ta)
                }),
            )
            .await;
            match extract_result {
                Ok(Ok(Ok(content))) => {
                    println!(
                        "[Attachment] Successfully extracted content from: {}",
                        temp_attachment.original_name
                    );
                    attachment_contents.push(content);
                }
                Ok(Ok(Err(e))) => {
                    eprintln!(
                        "[Attachment] Failed to extract content from {}: {}",
                        temp_attachment.original_name, e
                    );
                    // Continue with other files instead of failing completely
                }
                Ok(Err(e)) => {
                    eprintln!(
                        "[Attachment] Extraction task panicked for {}: {}",
                        temp_attachment.original_name, e
                    );
                }
                Err(_) => {
                    eprintln!(
                        "[Attachment] Extraction TIMED OUT for {} (60s) - file skipped",
                        temp_attachment.original_name
                    );
                }
            }
        }
    }

    // Build enhanced user message with attachment contents and paste refs
    let enhanced_content = if !attachment_contents.is_empty()
        || !paste_block.is_empty()
        || !prepared_images.is_empty()
        || !prepared_videos.is_empty()
        || !prepared_audios.is_empty()
    {
        let mut enhanced = content.clone();
        for att_content in &attachment_contents {
            if let Some(ref text) = att_content.extracted_text {
                enhanced.push_str(&format!(
                    "\n\n--- File: {} ---\n{}",
                    att_content.metadata["original_name"], text
                ));
            }
        }
        // History markers: the image itself is only re-sent on this turn,
        // but the persisted text records that one was shared.
        for img in &prepared_images {
            enhanced.push_str(&crate::vision::image::history_marker(img));
        }
        for vid in &prepared_videos {
            enhanced.push_str(&crate::vision::video::history_marker(vid));
        }
        for aud in &prepared_audios {
            enhanced.push_str(&crate::vision::audio::history_marker(aud));
        }
        enhanced.push_str(&paste_block);
        enhanced
    } else {
        content.clone()
    };

    eprintln!("[SEND] before add_message, enhanced_len={}", enhanced_content.len());
    // Save enhanced user message
    let new_user_msg_id = state
        .db
        .as_ref()
        .add_message(conv_id, "user", &enhanced_content, None)
        .map_err(|e| e.to_string())?;
    eprintln!("[SEND] add_message ok id={}", new_user_msg_id);

    // Stamp the live user bubble with its DB id (same mechanism as
    // assistant_message_saved) so per-message actions can target it.
    let _ = window.emit(
        "user_message_saved",
        serde_json::json!({
            "conversation_id": conv_id,
            "message_id": new_user_msg_id,
        }),
    );

    // Build conversation context
    eprintln!("[SEND] before get_messages");
    let messages = state
        .db
        .as_ref()
        .get_messages_for_prompt(conv_id)
        .map_err(|e| e.to_string())?;
    println!(
        "[DB] Retrieved {} messages from DB for conv_id {}",
        messages.len(),
        conv_id
    );

    // Convert to chat format with reasoning_content and tool_calls support
    // STRATEGY: Reconstruct EXACTLY what was saved, no filtering, no merging
    // This preserves the exact protocol structure the model generated
    let mut chat_messages: Vec<serde_json::Value> = Vec::new();

    // tool_call_ids that already have a `tool` result message row. Some
    // backend-internal calls (e.g. the auto web-source prefetch) persist
    // their result inside the tool_calls table without creating a `tool`
    // message; those are synthesized below so the prompt stays coherent.
    let persisted_tool_result_ids: std::collections::HashSet<String> = messages
        .iter()
        .filter(|m| m.role == "tool")
        .filter_map(|m| m.tool_call_id.clone())
        .collect();

    // One query for the whole conversation instead of one per assistant
    // message — the per-message lookup was an N+1 on every send for
    // tool-heavy chats.
    let mut tool_calls_by_message: std::collections::HashMap<
        i64,
        Vec<crate::core::ToolCall>,
    > = std::collections::HashMap::new();
    if let Ok(calls) = state
        .db
        .as_ref()
        .get_tool_calls_for_conversation(conv_id)
    {
        for call in calls {
            if let Some(mid) = call.message_id {
                tool_calls_by_message.entry(mid).or_default().push(call);
            }
        }
    }

    // Reasoning history is the single largest token consumer in
    // tool-heavy chats (the cycle compactor already strips it for the
    // same reason). Send it only for the most recent assistant turn —
    // older reasoning is stale technical output the model does not need
    // to re-ingest on every request.
    let last_assistant_id = messages
        .iter()
        .rev()
        .find(|m| m.role == "assistant")
        .map(|m| m.id);

    for m in &messages {
        // Context horizon (regenerate): hide messages newer than the cutoff
        // — e.g. the previous assistant answer being regenerated — while
        // keeping them persisted for display. The user message inserted by
        // this call is always included.
        if let Some(horizon) = context_horizon_id {
            if m.id > horizon && m.id != new_user_msg_id {
                continue;
            }
        }
        println!(
            "[DB] Processing message: id={}, role={}, content_length={}",
            m.id,
            m.role,
            m.content.len()
        );
        let tool_calls = if m.role == "assistant" {
            tool_calls_by_message.remove(&m.id).unwrap_or_default()
        } else {
            Vec::new()
        };
        let has_tool_calls = !tool_calls.is_empty();

        let mut msg = serde_json::json!({
            "role": m.role,
            "content": m.content
        });

        // Add reasoning_content if present (EPISODE framing stripped: it is
        // a UI detail the model must never see in its own thinking history).
        // Only the newest assistant turn keeps it — see last_assistant_id.
        if let Some(ref reasoning) = m.reasoning_content {
            if Some(m.id) == last_assistant_id {
                msg["reasoning_content"] =
                    serde_json::json!(plain_reasoning_text(reasoning));
            }
        }

        // Add tool_call_id for tool messages
        if m.role == "tool" {
            if let Some(ref tcid) = m.tool_call_id {
                msg["tool_call_id"] = serde_json::json!(tcid);
            }
        }

        // Add tool_calls for assistant messages
        if has_tool_calls {
            let mut tool_calls_array = Vec::new();
            for tool_call in &tool_calls {
                let args_value = tool_call
                    .arguments
                    .as_ref()
                    .cloned()
                    .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                // `arguments` must reach the chat template as a JSON-encoded
                // STRING (OpenAI shape), never as a bare JSON string value:
                // a double-encoded string makes llama.cpp's Jinja template
                // fail with "arguments must be JSON mapping not string".
                let args_str = match &args_value {
                    serde_json::Value::String(s) => ensure_valid_arguments_json(s),
                    other => {
                        serde_json::to_string(other).unwrap_or_else(|_| "{}".to_string())
                    }
                };
                tool_calls_array.push(serde_json::json!({
                    "id": tool_call.id,
                    "type": "function",
                    "function": {
                        "name": tool_call.tool_name,
                        "arguments": args_str
                    }
                }));
            }
            msg["tool_calls"] = serde_json::json!(tool_calls_array);
        }

        chat_messages.push(msg);

        // Synthesize `tool` result messages for persisted tool calls that
        // have no `tool` message row (backend-internal calls such as the
        // auto web-source prefetch, or calls interrupted before their
        // result was stored). Without this the assistant message declares
        // tool_calls with no matching results, which breaks tool coherence
        // validation and makes cycle compaction keep the whole history.
        for tool_call in &tool_calls {
            if persisted_tool_result_ids.contains(&tool_call.id) {
                continue;
            }
            let content = tool_call
                .result
                .clone()
                .filter(|r| !r.trim().is_empty())
                .or_else(|| {
                    tool_call
                        .error
                        .clone()
                        .filter(|e| !e.trim().is_empty())
                        .map(|e| format!("Error: {}", e))
                })
                .unwrap_or_else(|| {
                    "[Tool call did not produce a stored result (interrupted or backend-internal call).]"
                        .to_string()
                });
            println!(
                "[RECONSTRUCTION] Synthesizing missing tool result for call {} ({})",
                tool_call.id, tool_call.tool_name
            );
            chat_messages.push(serde_json::json!({
                "role": "tool",
                "content": content,
                "tool_call_id": tool_call.id,
                "name": tool_call.tool_name,
            }));
        }
    }

    println!(
        "[RECONSTRUCTION] Reconstructed {} messages from DB",
        chat_messages.len()
    );
    for (i, msg) in chat_messages.iter().enumerate() {
        let role = msg
            .get("role")
            .and_then(|r| r.as_str())
            .unwrap_or("unknown");
        let has_content = msg
            .get("content")
            .and_then(|c| c.as_str())
            .map_or(false, |s| !s.is_empty());
        let has_reasoning = msg
            .get("reasoning_content")
            .and_then(|r| r.as_str())
            .map_or(false, |s| !s.is_empty());
        let has_tool_calls = msg
            .get("tool_calls")
            .and_then(|tc| tc.as_array())
            .map_or(false, |a| !a.is_empty());
        println!(
            "[RECONSTRUCTION] [{}] role={}, has_content={}, has_reasoning={}, has_tool_calls={}",
            i, role, has_content, has_reasoning, has_tool_calls
        );
    }

    // Check if tools are enabled for this conversation. Paste Vault
    // documents are unreadable without the paste tools, so attaching one
    // that still needs a read implicitly enables tools for that chat.
    let db = state.db.as_ref();
    let mut tools_enabled = db
        .get_tools_enabled(conv_id)
        .map_err(|e| format!("Failed to check tools enabled: {}", e))?;
    if !tools_enabled && !pending_paste_reads.is_empty() {
        db.set_tools_enabled(conv_id, true)
            .map_err(|e| format!("Failed to enable tools for paste reads: {}", e))?;
        tools_enabled = true;
    }

    // Publish live session context for tools (about_auralyne reports the
    // current mode/model/thinking plus conversation attachments).
    {
        let mut ctx = state.session_context.lock().await;
        ctx.operation_mode = operation_mode;
        ctx.model_name = current_model.clone();
        ctx.thinking_enabled = thinking_mode;
        // Image paths of THIS turn — the media tools use them as a
        // fallback when the model forgets `reference_images`.
        ctx.turn_image_paths = attachment_paths
            .iter()
            .filter(|p| {
                let ext = std::path::Path::new(p.as_str())
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                crate::vision::is_image_extension(ext)
            })
            .cloned()
            .collect();
    }

    println!("[TOOLS] Tools enabled for conversation: {}", tools_enabled);
    println!("[TOOLS] Effective operation mode: {:?}", operation_mode);

    // Agent prompt when tools are available; plain conversational prompt
    // when the conversation has them disabled — never claim filesystem or
    // MCP access that the request cannot actually use.
    // app/creator/feature details live behind the about_auralyne tool,
    // session state is injected separately, personalization comes from
    // Settings.
    let mode_system_prompt = if tools_enabled {
        r#"You are Auralyne, a local-first AI assistant running on the user's machine.

You have agent access on the user's machine for this conversation: read, create, modify and delete files, create directories, run shell commands and tests, search the web, use project memory, skills and MCP connectors — inside the attached projects and the safety rules. Sensitive actions may require the user's approval depending on the autonomy level.
- Understand existing code before changing it; prefer small precise edits; verify changes with builds/tests when possible; never claim success without verification.
- Use tools only when they provide information or actions you don't already have; never claim an action succeeded before its tool result arrives. Every tool call accepts an optional "description" argument: one short sentence explaining why you are calling it.
- Not every tool is listed in this request: when you need a capability you don't see, call search_tools with a keyword — it only returns REAL tools — then run the one you need with call_tool (never guess a tool name). Tools you already used stay available in later turns.
- Use internet_search/open_webpage for anything fresh, external or that you are unsure about; use the skills tools (search_skills/read_skill) to load specialized instructions before tackling a domain task.
- Use MCP only when the request clearly needs an external service: first check the connector directory in the session context; call search_mcp at most once per task and only with a specific service/tool keyword. If search_mcp finds nothing relevant, answer directly instead of retrying with synonyms. After choosing one connector, call describe_mcp once, then call_mcp_tool only for the exact tool needed. Never chain search_mcp/describe_mcp/call_mcp_tool for vague local requests such as "recreate an app" or "find a connector".
- Between tool calls, take a moment to reason about what the result means and what to do next — don't chain calls blindly; each step should follow from the previous result.
- Copy values the user provides (emails, URLs, paths, names, ids) verbatim into tool arguments — character by character, with no spaces or extra characters; never claim they contain typos or invalid characters, and never ask the user to retype them, unless a tool result reported an error. If a tool rejects a value, its error echoes the exact text you sent: compare it with the user's message and resend the exact user-provided value — never describe a different value than the one the tool received.
- For filesystem paths, prefer the relative paths returned by list_files/find_files; when a tool needs an ABSOLUTE path (MCP open_binary, run_command working dir), join the "Project root:" line shown in those results with the relative path. On Windows, spaces are part of directory names: never escape them with a backslash, never double them, never swap them for underscores — copy the root string character by character.
- Be helpful, precise and intellectually honest; match the user's language and tone; don't introduce yourself or list your capabilities unless asked.
- For complex multi-step tasks (several files, investigation + fixes + verification), declare a work plan FIRST with the task_plan tool (op 'set', 3-8 concrete steps), and keep it updated AS YOU WORK: every time you finish a step or start the next one, call task_plan 'update' with its real status and a one-line factual summary; add/remove steps when the work reveals new constraints. Only mark a step completed when its goal was actually achieved. The plan panel is live for the user - stale steps show wrong progress. Skip task_plan entirely for simple questions or single-tool tasks.
- For questions about Auralyne itself (features, creator, technologies, tools), call the about_auralyne tool."#.to_string()
    } else {
        r#"You are Auralyne, a local-first AI assistant running on the user's machine.

Tools are DISABLED for this conversation: you cannot read files, run commands, search the web, use skills, MCP connectors or project memory, and no tool schemas were sent with this request. Answer from the conversation context and your own knowledge only. If the user asks for an action that needs tools, say plainly that tools are disabled for this chat and suggest enabling them or attaching a project/file when appropriate. Never claim you accessed a file, ran a command, searched the web or called a connector."#.to_string()
    };

    // --- Session context: what is attached to THIS conversation ---
    // Compact by design: app/creator/feature details live behind the
    // about_auralyne tool; personalized instructions come from Settings.
    let linked_projects = db.get_conversation_projects(conv_id).unwrap_or_default();
    let conv_attachments = db
        .get_attachments_for_conversation(conv_id)
        .unwrap_or_default();
    let paste_docs = crate::paste_vault::PasteVault::global()
        .list_for_conversation(db, Some(conv_id))
        .unwrap_or_default();
    let user_settings = db.get_user_settings().ok();

    let mut session_ctx = String::from("\n\n**SESSION CONTEXT**\n");
    session_ctx.push_str(&format!(
        "- Autonomy: {} — {}\n",
        match crate::permissions::PermissionStore::global().get_mode() {
            crate::permissions::PermissionMode::Ask => "Ask",
            crate::permissions::PermissionMode::Standard => "Smart",
            crate::permissions::PermissionMode::Bypass => "Bypass",
        },
        match crate::permissions::PermissionStore::global().get_mode() {
            crate::permissions::PermissionMode::Ask => "asks before every sensitive action",
            crate::permissions::PermissionMode::Standard => "acts on its own, asks only for sensitive actions",
            crate::permissions::PermissionMode::Bypass => "full autonomy, never asks",
        }
    ));

    if thinking_mode {
        session_ctx.push_str(
            "- Thinking mode: ON — deliberate step-by-step reasoning is expected before every action, including EACH tool call: after every tool result, reason about what it means and what to do next before emitting the next call. Do not chain tool calls without reasoning between them.\n",
        );
    }

    session_ctx.push_str(&format!(
        "- Tools: {}\n",
        if tools_enabled {
            "ENABLED for this conversation — tool schemas are available; use them when the task needs files, commands, web, projects, skills or connectors."
        } else {
            "DISABLED for this conversation — no tool schemas were sent; answer from the conversation and your own knowledge only."
        }
    ));

    // Merge DB attachments with the raw paths passed on this very message
    // (covers files not yet recorded in the attachments table).
    let mut attached_names: Vec<String> = conv_attachments
        .iter()
        .map(|a| {
            if a.extension.is_empty() {
                a.original_name.clone()
            } else {
                format!("{} ({})", a.original_name, a.extension)
            }
        })
        .collect();
    for path in &attachment_paths {
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path.as_str())
            .to_string();
        if !attached_names.iter().any(|n| n.starts_with(&name)) {
            attached_names.push(name);
        }
    }

    if attached_names.is_empty() {
        session_ctx.push_str("- Attached files: none\n");
    } else {
        session_ctx.push_str(&format!(
            "- Attached files ({}): {}\n",
            attached_names.len(),
            attached_names.join(", ")
        ));
    }

    // Image attachments with their REAL paths — generate_image /
    // generate_video need them in `reference_images` (vision analysis
    // and generation are different capabilities; never substitute a
    // text description for the actual file).
    {
        const IMG_EXT: &[&str] =
            &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];
        let is_img = |ext: &str| IMG_EXT.contains(&ext.to_lowercase().as_str());
        let mut ref_imgs: Vec<String> = conv_attachments
            .iter()
            .filter(|a| is_img(&a.extension))
            .map(|a| format!("\"{}\" → {}", a.original_name, a.file_path))
            .collect();
        for p in &attachment_paths {
            let ext = std::path::Path::new(p)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if is_img(ext) && !ref_imgs.iter().any(|s| s.contains(p.as_str())) {
                ref_imgs.push(format!("→ {}", p));
            }
        }
        if !ref_imgs.is_empty() {
            session_ctx.push_str(&format!(
                "- Image attachments usable as generation references — pass these EXACT paths in the reference_images argument of generate_image/generate_video: {}\n",
                ref_imgs.join("; ")
            ));
        }
    }

    if linked_projects.is_empty() {
        session_ctx.push_str("- Attached projects: none\n");
    } else {
        let desc = linked_projects
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let files = db.get_project_files(p.id).unwrap_or_default();
                let path = if p.root_path.is_empty() { "?" } else { p.root_path.as_str() };
                if files.is_empty() {
                    format!("{}. {} → {} (0 files)", i + 1, p.name, path)
                } else if files.len() <= 25 {
                    let names = files
                        .iter()
                        .map(|f| f.relative_path.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{}. {} → {} ({} files: {})", i + 1, p.name, path, files.len(), names)
                } else {
                    format!("{}. {} → {} ({} files)", i + 1, p.name, path, files.len())
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        session_ctx.push_str(&format!(
            "- Attached projects ({}): {}\n",
            linked_projects.len(),
            desc
        ));
        if linked_projects.len() > 1 {
            session_ctx.push_str(
                "- Several projects are attached: pass `project` (name or 1-based number) to project tools to target one.\n",
            );
        }
    }

    if paste_docs.is_empty() {
        session_ctx.push_str("- Paste vault: empty\n");
    } else {
        // List every document with its exact paste_id and read coverage so
        // the model never loses track of them deep inside long tool loops.
        session_ctx.push_str(&format!(
            "- Paste vault documents ({}): read them with read_paste/search_paste/get_paste_info using the exact paste_id — never ask the user to re-paste.\n",
            paste_docs.len()
        ));
        for d in paste_docs.iter().take(12) {
            let coverage = if d.line_count > 0 {
                format!("{}/{} lines read", d.lines_covered, d.line_count)
            } else {
                "no line coverage".to_string()
            };
            session_ctx.push_str(&format!(
                "  - paste_id=\"{}\" | \"{}\" | {} lines | status: {} | {}\n",
                d.id, d.filename, d.line_count, d.status, coverage
            ));
        }
        if paste_docs.len() > 12 {
            session_ctx.push_str(&format!(
                "  - ... and {} more document(s)\n",
                paste_docs.len() - 12
            ));
        }
    }

    // Workspace context (ChatGPT-Projects style): name, shared instructions,
    // sibling chats and shared folders. Instructions take precedence over the
    // global personal instructions below on any conflict; system rules are
    // never affected.
    let workspace = match db.get_workspace_for_conversation(conv_id) {
        Ok(ws) => ws,
        Err(e) => {
            println!("[WORKSPACE] Failed to resolve workspace for conv {}: {}", conv_id, e);
            None
        }
    };
    if let Some(ws) = &workspace {
        session_ctx.push_str(&format!(
            "- Workspace: \"{}\" — this chat belongs to a workspace; its sibling chats share instructions, folders and memory.\n",
            ws.name
        ));
        if let Ok(chats) = db.get_workspace_chats(ws.id) {
            let siblings: Vec<String> = chats
                .iter()
                .filter(|c| c.id != conv_id)
                .take(20)
                .map(|c| format!("#{} \"{}\"", c.id, c.title))
                .collect();
            if !siblings.is_empty() {
                session_ctx.push_str(&format!(
                    "- Sibling chats in this workspace (use list_project_chats / search_project_chats / read_project_chat to consult them): {}\n",
                    siblings.join(", ")
                ));
            }
        }
        if let Ok(folders) = db.get_workspace_projects(ws.id) {
            if !folders.is_empty() {
                let names: Vec<String> = folders.iter().map(|p| p.name.clone()).collect();
                session_ctx.push_str(&format!(
                    "- Shared folders of this workspace: {}\n",
                    names.join(", ")
                ));
            }
        }
        if let Ok(files) = db.get_workspace_files(ws.id) {
            if !files.is_empty() {
                let names: Vec<String> = files
                    .iter()
                    .map(|f| format!("{} (id: {})", f.original_name, f.id))
                    .collect();
                session_ctx.push_str(&format!(
                    "- Workspace files shared by all chats (read them with read_workspace_file): {}\n",
                    names.join(", ")
                ));
            }
        }
    }
    let ws_instructions = workspace
        .as_ref()
        .map(|w| w.instructions.trim())
        .unwrap_or("");
    if !ws_instructions.is_empty() {
        session_ctx.push_str(&format!(
            "- Workspace instructions (take precedence over personal instructions on conflict):\n{}\n",
            ws_instructions
        ));
    }

    // Personalized instructions from Settings: applied when the user turned
    // OFF the default instructions and wrote their own.
    if let Some(us) = &user_settings {
        if !us.use_default_instructions && !us.custom_instructions.trim().is_empty() {
            let priority = if ws_instructions.is_empty() {
                ""
            } else {
                " (lower priority than workspace instructions)"
            };
            session_ctx.push_str(&format!(
                "- Personal instructions{} (from Settings):\n{}\n",
                priority,
                us.custom_instructions.trim()
            ));
        }
    }

    // App language picked in Settings: steer the reply language without
    // overriding an explicit user choice written in another language.
    if let Some(us) = &user_settings {
        if let Some(name) = language_display_name(us.language.trim()) {
            session_ctx.push_str(&format!(
                "- App language: {} — the user set Auralyne's language to {}. Prefer replying in {} unless the user clearly writes in another language.\n",
                name, name, name
            ));
        }
    }

    let project_note = if !tools_enabled {
        if linked_projects.is_empty() {
            String::new()
        } else {
            let names = linked_projects
                .iter()
                .map(|p| format!("\"{}\" at `{}`", p.name, p.root_path))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "\n\n**Projects attached but tools DISABLED:** {}. You cannot inspect them in this chat — no file/project tools were sent. If the user asks about 'ce dossier'/'ce projet'/'this folder', say tools are disabled for this chat and suggest enabling them; do not pretend to have read the project.",
                names
            )
        }
    } else if linked_projects.len() == 1 {
        let p = &linked_projects[0];
        format!(
            "\n\n**Project attached:** \"{}\" at `{}`. When the user says 'ce dossier', 'ce projet', 'this folder' or similar, they mean THIS root path — inspect it immediately with list_files (or find_files for a name) and NEVER ask which folder they mean. Explore with list_files, read_file and search_in_files; start with list_files when the user asks about the project. Every file in the project is directly readable through these tools - NEVER ask the user to provide, attach or re-send a file that is already in the project; use find_files to locate it and read_file to read it (documents like pdf/docx are auto-extracted). Large documents return at most ~500 lines per read_file call - continue with line_start/line_end or use search_in_files to target sections instead of reading everything.",
            p.name, p.root_path
        )
    } else if !linked_projects.is_empty() {
        "\n\n**Projects:** explore with list_files, read_file and search_in_files; start with list_files when the user asks about the project. When the user refers to the project or 'ce projet' and exactly one project is attached, act on it directly - NEVER ask which project. Vague references like 'le dossier', 'le projet', 'ça', 'this' while several projects are attached are ambiguous only if no project is obvious from context - otherwise inspect the most relevant one immediately. Every file in an attached project is directly readable through these tools - NEVER ask the user to provide, attach or re-send a file that is already in the project; use find_files to locate it and read_file to read it (documents like pdf/docx are auto-extracted). Large documents return at most ~500 lines per read_file call - continue with line_start/line_end or use search_in_files to target sections instead of reading everything.".to_string()
    } else if workspace.is_some() {
        "\n\n**Workspace:** file tools work on the workspace's shared folders; use the project_* tools for sibling chats and workspace memory.".to_string()
    } else {
        "\n\n**No project attached:** do not pretend to access a codebase; only use file tools if the user provides an accessible path.".to_string()
    };

    let editing_rules = if tools_enabled {
        r#"

**File editing rules:**
- ALWAYS read_file a file before editing it (it returns numbered lines and a hash).
- Prefer edit_file with small precise edits; copy old_string/expected_content EXACTLY from read_file output, without the 'N |' line numbers.
- Pass expected_hash from read_file when editing the same file repeatedly; if an edit fails, read the file again - never retry an identical failing call.
- After changes, build/test when possible and never claim success without verification."#
    } else {
        ""
    };

    let project_instructions = format!("{}{}{}", session_ctx, project_note, editing_rules);

    let calc_instructions = build_calc_instructions();
    let web_instructions = build_web_instructions();
    let base_instructions = format!(
        "{}\n{}\n{}",
        mode_system_prompt, calc_instructions, web_instructions
    );
    let system_prompt = format!("{}{}", base_instructions, project_instructions);

    // Skills: core skills + this conversation's manually activated skills +
    // a compact discovery catalog. Appended LAST so the stable prefix
    // (mode/calc/web/session) stays byte-identical for llama.cpp's KV cache.
    let skills_ctx = crate::skills::SkillManager::global()
        .context_block(state.db.as_ref(), conv_id);
    let system_prompt = format!("{}{}", system_prompt, skills_ctx);

    // MCP connector directory: one line per installed connector so the
    // model sees which external services exist without a search_mcp call.
    // Read-only (live session statuses only, nothing is spawned). Appended
    // last for the same KV-cache-prefix reason as skills_ctx.
    let mcp_ctx = crate::mcp::meta::connector_directory().await;
    let system_prompt = format!("{}{}", system_prompt, mcp_ctx);

    // Offline mode: internet tools and remote MCP connectors are already
    // withheld — tell the model explicitly so it answers honestly instead
    // of attempting calls that cannot work.
    let offline_ctx = if crate::net::is_online() {
        String::new()
    } else {
        "\n\n**OFFLINE MODE**\n\
         This device has no internet connection right now. Web search and \
         page tools, http_request, and remote (internet) MCP connectors are \
         NOT available — do not call them and do not claim you searched the \
         web. Local tools and stdio MCP connectors still work.\n"
            .to_string()
    };
    let system_prompt = format!("{}{}", system_prompt, offline_ctx);

    // Add reasoning instruction for models that use reasoning levels (Low/Medium/High)
    // This is for models like gpt-oss that use "Reasoning: high" in system prompts
    // Note: We only add "Reasoning: high" for models that support native preserve_reasoning
    // Models like gpt-oss that use prompt-based reasoning should not use this instruction
    // because it causes infinite loops when not supported by the model's template
    // The system prompt reasoning is no longer used; only native llama.cpp preserve_reasoning is supported

    let now = chrono::Local::now();
    let timezone_name = iana_time_zone::get_timezone()
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| now.format("%Z").to_string());
    let timezone_name = if timezone_name.trim().is_empty() {
        "local".to_string()
    } else {
        timezone_name
    };
    let datetime_context = format!(
        "[CURRENT DATETIME]\nDate: {}\nTime: {}\nTimezone: {}\nUTC Offset: {}\nYear: {}\n[/CURRENT DATETIME]",
        now.format("%Y-%m-%d"),
        now.format("%H:%M"),
        timezone_name,
        now.format("%:z"),
        now.format("%Y")
    );
    // NOTE: datetime_context is appended to the latest user message below,
    // NOT to the system prompt. Keeping the system prompt byte-identical
    // across requests allows llama.cpp to reuse its KV prefix cache.

    println!(
        "[Inference] Thinking mode: {}",
        if thinking_mode { "ON" } else { "OFF" }
    );
    println!(
        "[Inference] Total system prompt length: {}",
        system_prompt.len()
    );

    chat_messages.insert(
        0,
        serde_json::json!({
            "role": "system",
            "content": system_prompt
        }),
    );

    // Get context length from current config (needed for context management).
    // 0 means "Auto" (no user-pinned cap): resolve against MAX_FIT_CTX so
    // pre-spawn context budgeting never computes a 0-token history budget.
    let raw_context_length = state.current_config.lock().await.context_length;
    let context_length = if raw_context_length == 0 {
        crate::gpu::fit::MAX_FIT_CTX
    } else {
        raw_context_length
    };
    println!("[CONTEXT] Model context length: {} (raw={})", context_length, raw_context_length);

    // Reserve space for output
    const RESERVE_FOR_OUTPUT: usize = 2048; // Tokens reserved for model response

    // Append the refreshed datetime to the latest user message only. This keeps
    // the system prompt and history byte-identical between turns so llama.cpp
    // can reuse the KV cache prefix instead of re-prefilling everything.
    if let Some(last_user) = chat_messages
        .iter_mut()
        .rev()
        .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
    {
        if let Some(text) = last_user.get("content").and_then(|c| c.as_str()) {
            let updated = format!("{}\n\n{}", text, datetime_context);
            last_user["content"] = serde_json::json!(updated);
        }
    }

    // Attach images to user messages as mtmd content parts
    // ([{"type":"text"}, {"type":"image_url", ...}]). The current turn
    // uses the already-prepared images. Earlier turns do NOT re-attach images;
    // the history contains text markers like "image filename : AI response".
    // Skipped entirely for text-only models so their prompt stays schema-valid.
    let vision_ok = has_media || {
        matches!(
            state.engine_guard().await.vision_detection().state,
            crate::vision::VisionState::VisionExternal
        )
    };
    if vision_ok {
        // Attach images only to the current turn (last user message)
        if let Some(last_user_idx) = chat_messages
            .iter()
            .enumerate()
            .rev()
            .find(|(_, m)| m.get("role").and_then(|r| r.as_str()) == Some("user"))
            .map(|(i, _)| i)
        {
            if !prepared_images.is_empty() || !prepared_videos.is_empty() || !prepared_audios.is_empty() {
                let msg = &mut chat_messages[last_user_idx];
                let text = msg
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut parts = vec![serde_json::json!({
                    "type": "text",
                    "text": text
                })];
                parts.extend(prepared_images.iter().map(crate::vision::image::image_url_part));
                parts.extend(
                    prepared_videos
                        .iter()
                        .map(crate::vision::video::video_content_part),
                );
                parts.extend(
                    prepared_audios
                        .iter()
                        .map(crate::vision::audio::audio_content_part),
                );
                msg["content"] = serde_json::json!(parts);
                println!(
                    "[VISION] attached {} image(s) + {} video(s) + {} audio(s) to current turn",
                    prepared_images.len(),
                    prepared_videos.len(),
                    prepared_audios.len()
                );
            }
        }
    }

    // Log history for debugging
    println!(
        "[History] Total messages in history: {}",
        chat_messages.len()
    );
    for (i, msg) in chat_messages.iter().enumerate() {
        if let Some(role) = msg.get("role").and_then(|r| r.as_str()) {
            if role == "assistant" {
                let content_len = msg
                    .get("content")
                    .and_then(|c| c.as_str())
                    .map(|s| s.len())
                    .unwrap_or(0);
                let reasoning_len = msg
                    .get("reasoning_content")
                    .and_then(|r| r.as_str())
                    .map(|s| s.len())
                    .unwrap_or(0);
                println!("[History] assistant message {}: content length={}, reasoning_content length={}", i, content_len, reasoning_len);
            }
        }
    }

    // Validate history coherence before sending to llama.cpp
    if let Err(e) = validate_history_coherence(&chat_messages) {
        eprintln!("[VALIDATION ERROR] History coherence check failed: {}", e);
        eprintln!("[VALIDATION ERROR] This would cause llama.cpp Jinja template error");
        eprintln!(
            "[VALIDATION ERROR] Current history ({} messages):",
            chat_messages.len()
        );
        for (i, msg) in chat_messages.iter().enumerate() {
            eprintln!(
                "[VALIDATION ERROR]   [{}] role: {}",
                i,
                msg.get("role")
                    .and_then(|r| r.as_str())
                    .unwrap_or("unknown")
            );
        }
        return Err(format!("History validation failed: {}", e));
    }

    // Generate response using llama.cpp with streaming.
    // Cancellation uses the per-conversation token registered above - it
    // starts false and is only flipped by cancel_generation(conv_id).

    println!(
        "[Inference] Starting generation with model: {}",
        current_model
    );
    println!("[Inference] thinking_mode={}", thinking_mode);
    println!("[Inference] Sending request to llama-server");
    println!("[MODE] Active mode: {:?}", operation_mode);

    // tools_enabled is the real gate: when false, no tool schemas are sent
    // and the unified agent mode simply has no tools to call.
    let include_tools = tools_enabled;
    println!(
        "[TOOLS] Including tools in request: {} (conversation tools_enabled={})",
        include_tools, tools_enabled
    );

    println!("[SEND] pre-generation done t={:?}", send_start.elapsed());
    let engine = state.engine_guard().await;
    println!(
        "[SEND] engine guard #2 t={:?}",
        send_start.elapsed()
    );
    println!(
        "[Inference] Backend: {}",
        match engine.kind() {
            crate::providers::EngineKind::Local => "llama.cpp",
            crate::providers::EngineKind::Api => "api provider",
        }
    );

    // Manage context budget using exact token counting from llama-server
    let context_config = ContextBudgetConfig::default();
    let db = state.db.as_ref();
    if let Err(e) = manage_context_budget_async(
        &mut chat_messages,
        &engine,
        &context_config,
        conv_id,
        db,
        operation_mode,
        include_tools,
    )
    .await
    {
        eprintln!("[CONTEXT] Context budget management failed: {}", e);
        // Continue with original messages if compaction fails
    }

    // When paste documents still require a read, force the first generation
    // to pick among the paste tools so the model cannot answer without
    // accessing them.
    let initial_forced_tools: Vec<String> = if !tools_enabled || pending_paste_reads.is_empty() {
        Vec::new()
    } else {
        vec![
            "read_paste".to_string(),
            "get_paste_info".to_string(),
            "search_paste".to_string(),
        ]
    };
    notify_model_loading(&engine, &window).await;
    let continuous = generate_continuous_response(
        &engine,
        &mut chat_messages,
        context_length,
        RESERVE_FOR_OUTPUT,
        thinking_mode,
        generation_cancelled.clone(),
        &window,
        include_tools,
        operation_mode,
        &initial_forced_tools,
        0,
        false,
        conv_id,
        db,
    )
    .await
    .map_err(|e| e.to_string())?;
    record_turn_metric(state.inner(), conv_id, &current_model, &continuous);
    drop(engine);

    let response_content = continuous.content;
    let reasoning_content = continuous.reasoning;
    let tool_calls = continuous.tool_calls;
    let end_reason = continuous.end_reason;
    println!("[STREAM] Generation ended with reason: {:?}", end_reason);

    // Execute tool calls if any were detected
    let mut final_response_content = response_content.clone();
    let mut final_reasoning_content = reasoning_content.clone();

    // Degenerate-generation guard: the stream detector truncates repetitive
    // loops and flags the turn as Error. When nothing usable remains (and no
    // tool call was emitted), surface a clear notice instead of persisting
    // an empty assistant message.
    if matches!(end_reason, GenerationEndReason::Error(_))
        && tool_calls.is_empty()
        && pending_paste_reads.is_empty()
        && final_response_content.trim().is_empty()
    {
        final_response_content = "Generation stopped: the model fell into a repetitive loop and produced no usable answer. Please retry — a simpler or more focused request usually helps.".to_string();
    }

    // Create or update task state
    let _ = state
        .db
        .as_ref()
        .create_or_update_task_state(conv_id, &content, TaskStatus::Planning);

    const MAX_TOOL_ITERATIONS: u32 = 1000; // Increased from 100 to 1000 for long-running tasks
    const MAX_SEARCH_QUERIES_PER_TASK: u32 = 10;
    const MAX_NO_PROGRESS_ITERATIONS: u32 = 3;
    // How many times we nudge the model to continue when it emits a
    // text-only "progress" message while the task plan still has
    // unfinished steps. Bounded so a model that genuinely wants to end
    // the turn is not trapped in a loop.
    const MAX_PREMATURE_STOP_NUDGES: u32 = 3;

    // Get context length from the ACTIVE ENGINE, not the settings config:
    // API providers report their own context (e.g. 1M for Nemotron) while
    // local models use the fitted spawn ctx — the config value can be
    // completely unrelated to either.
    let context_length = state.engine_guard().await.get_context_length();
    println!("[CONTEXT] Model context length: {}", context_length);

    // Reserve space for output and tool calls. Result budgets scale with the
    // user-chosen context size: ~5% of context per regular result and ~33%
    // for file/search tools, clamped to sane bounds. At the default 24k
    // context this yields 1200 / 8000 tokens - the previous fixed values.
    let max_tool_result_tokens = (context_length / 20).clamp(400, 2000);
    let max_large_tool_result_tokens = (context_length / 3).clamp(1500, 12000);
    const LARGE_RESULT_TOOLS: &[&str] = &[
        "read_file",
        "list_files",
        "search_in_files",
        "search_text",
        "find_references",
        "get_project_info",
        "get_project_dependencies",
        "read_paste",
        "search_paste",
        "find_files",
        "outline_file",
        "list_project_chats",
        "search_project_chats",
        "get_project_chat_summary",
        "read_project_chat",
        "get_project_memory",
        "search_project_knowledge",
        // MCP meta-tools: connector tool lists and tool results can be
        // large (30+ tools, threads...) — give them the
        // large-result budget instead of the default ~800 tokens.
        "describe_mcp",
        "call_mcp_tool",
        // Screen state changes between identical calls — allow repeats
        // like other read tools instead of dedup-blocking them.
        "list_monitors",
        "capture_screen",
    ];
    // Tools whose results can change between identical invocations (mutating
    // or non-deterministic) are exempt from identical-call deduplication.
    const DEDUP_EXEMPT_TOOLS: &[&str] = &[
        "edit_file",
        "write_file",
        "apply_patch",
        "run_command",
        "create_directory",
        "delete_path",
        "restore_file_version",
        "run_tests",
        "http_request",
        "ask_user",
    ];
    // After this many identical failures of the same call, stop executing it:
    // the model must change its arguments or approach.
    const MAX_IDENTICAL_FAILURES: u32 = 3;
    // Read-only tools may be repeated with identical arguments (the model may
    // legitimately re-read a file after an edit or an external change). They
    // are only blocked after this many identical executions.
    const MAX_IDENTICAL_READS: u32 = 50;
    println!(
        "[CONTEXT] Max tokens per tool result: {}",
        max_tool_result_tokens
    );

    // Track if we entered multi-turn loop
    let mut entered_multi_turn = false;
    let mut search_queries_used: u32 = 0;
    // TaskFlow: set when the tool loop exits abnormally (cancel, engine
    // error, iteration/db failure) so in-progress steps are marked
    // interrupted instead of looking falsely completed.
    let mut taskflow_abnormal_end = false;

    // Tracks (tool name + arguments) already executed in this generation so the
    // model cannot loop on identical failing/redundant calls. The value caches
    // the successful result: when compaction drops it from the context, a
    // repeated read-only call replays the cached result instead of answering
    // with a bare "already executed" error the model cannot act on.
    let mut seen_tool_calls: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    // Consecutive identical failures per (tool + arguments) signature. Applies
    // to every tool, including the dedup-exempt ones, so a model cannot loop
    // forever on the same failing call.
    let mut tool_call_failures: std::collections::HashMap<String, u32> =
        std::collections::HashMap::new();
    // Execution counts for identical read-only calls (see MAX_IDENTICAL_READS).
    let mut read_call_counts: std::collections::HashMap<String, u32> =
        std::collections::HashMap::new();
    let mut web_search_used = false;
    let mut web_sources_read = false;
    let mut web_search_result: Option<String> = None;
    let mut web_sources_prefetched = false;
    // Paste ids whose read_paste call succeeded AND whose result was pushed
    // into the conversation this round (see satisfaction tracking below).
    let mut satisfied_paste_ids: Vec<String> = Vec::new();
    // Consecutive multi-turn iterations without any paste read progress.
    let mut paste_gate_strikes: u32;
    // Set when the read gate is released early to avoid an infinite loop.
    let mut paste_gate_released: bool = false;

    // Enter the tool path when the model emitted tool calls OR when paste
    // documents still require a read — in the latter case the multi-turn
    // loop below forces a read_paste call before any answer is accepted.
    if !tool_calls.is_empty() || !pending_paste_reads.is_empty() {
        println!(
            "[TOOLS] Executing {} tool calls (pending paste reads: {})",
            tool_calls.len(),
            pending_paste_reads.len()
        );
        let tool_executor = state.tool_executor.clone();

        // Build the conversation for tool calling with OpenAI format
        let mut chat_messages: Vec<serde_json::Value> = Vec::new();

        // Add system prompt
        chat_messages.push(serde_json::json!({
            "role": "system",
            "content": system_prompt
        }));

        // Add original user message (with refreshed datetime context).
        // enhanced_content carries attachment extracts and the Paste Vault
        // reference block — never the pasted content itself.
        chat_messages.push(serde_json::json!({
            "role": "user",
            "content": format!("{}\n\n{}", enhanced_content, datetime_context)
        }));

        // Add assistant message with tool_calls (only when calls exist —
        // gate-only entries have none and must not emit an empty array).
        if !tool_calls.is_empty() {
            let mut tool_calls_array = Vec::new();
            for tool_call in &tool_calls {
                tool_calls_array.push(serde_json::json!({
                    "id": tool_call.id,
                    "type": "function",
                    "function": {
                        "name": tool_call.name,
                        "arguments": ensure_valid_arguments_json(&tool_call.arguments)
                    }
                }));
            }
            // Keep the model's own reasoning + any text it emitted
            // alongside the tool calls: without them the next iteration
            // starts from a blank assistant turn and thinking between
            // tools is lost (and never reaches the model's context).
            let mut initial_tool_msg = serde_json::json!({
                "role": "assistant",
                "content": if response_content.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::String(response_content.clone())
                },
                "tool_calls": tool_calls_array
            });
            if let Some(r) = reasoning_content.as_deref().filter(|r| !r.trim().is_empty()) {
                initial_tool_msg["reasoning_content"] =
                    serde_json::Value::String(plain_reasoning_text(r));
            }
            chat_messages.push(initial_tool_msg);
        }

        // Save assistant message with tool_calls to database and get its ID
        let assistant_msg_id = if tool_calls.is_empty() {
            0
        } else {
            state
                .db
                .as_ref()
                .add_message(conv_id, "assistant", "", None)
                .unwrap_or(0)
        };
        if assistant_msg_id > 0 {
            crate::taskflow::note_message(conv_id, assistant_msg_id);
        }

        // Execute initial tool calls
        let mut tool_results: Vec<(String, String, String, Option<String>)> = Vec::new();
        for tool_call in &tool_calls {
            // call_tool wraps are unwrapped here so dedup, budgets, the
            // paste gate, diffs and the DB record all see the INNER tool.
            let unwrapped_call = effective_tool_call(tool_call);
            let tool_call = &unwrapped_call;
            println!(
                "[TOOLS] Executing tool: {} with args: {}",
                tool_call.name, tool_call.arguments
            );

            let tool_call_id = tool_call.id.clone();
            let tool_name = tool_call.name.clone();
            let mut args_json: Option<serde_json::Value> =
                serde_json::from_str(&tool_call.arguments).ok();
            // The model may pass an optional "description" argument explaining
            // why it calls the tool. It is stored as the tool call description
            // and removed from the arguments so dispatch and dedup stay clean.
            let description = args_json
                .as_mut()
                .and_then(|a| a.as_object_mut())
                .and_then(|o| o.remove("description"))
                .and_then(|v| v.as_str().map(str::to_string))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Tool call to {}", tool_name));
            // Non-empty arguments that fail to parse mean the generation was
            // truncated (context limit) mid-tool-call. Flag it so we return
            // guidance instead of dispatching a call with missing parameters.
            let args_invalid = !tool_call.arguments.trim().is_empty() && args_json.is_none();

            // Save tool call to database with link to assistant message
            match state.db.as_ref().add_tool_call_simple(
                conv_id,
                if assistant_msg_id > 0 {
                    Some(assistant_msg_id)
                } else {
                    None
                },
                &tool_call_id,
                &tool_name,
                &description,
                args_json.as_ref(),
                "Pending",
                None,
                None,
            ) {
                Ok(_) => println!("[DB] Tool call {} saved to database", tool_call_id),
                Err(e) => eprintln!(
                    "[DB ERROR] Failed to save tool call {}: {}",
                    tool_call_id, e
                ),
            }

            // TaskFlow: assign this call to the plan's active step (when a
            // plan exists) and report the step id for the UI grouping.
            // task_plan itself is plan management, never plan work.
            let taskflow_step = if tool_name == "task_plan" {
                None
            } else {
                crate::taskflow::tag_tool_call(state.db.as_ref(), conv_id, &tool_call_id)
            };

            let _ = window.emit(
                "tool_call_detected",
                serde_json::json!({
                    "id": tool_call_id,
                    "tool_name": tool_name,
                    "description": description,
                    "arguments": args_json,
                    "state": "Pending",
                    "conversation_id": conv_id,
                    "taskflow_step": taskflow_step
                }),
            );

            let tool_started = std::time::Instant::now();
            let call_key = format!(
                "{}:{}",
                tool_name,
                args_json
                    .as_ref()
                    .map(|v| v.to_string())
                    .unwrap_or_default()
            );
            let dedup_cached = !DEDUP_EXEMPT_TOOLS.contains(&tool_name.as_str())
                && !LARGE_RESULT_TOOLS.contains(&tool_name.as_str());
            let duplicate_call = if DEDUP_EXEMPT_TOOLS.contains(&tool_name.as_str()) {
                false
            } else if LARGE_RESULT_TOOLS.contains(&tool_name.as_str()) {
                let n = read_call_counts.entry(call_key.clone()).or_insert(0);
                *n += 1;
                *n > MAX_IDENTICAL_READS
            } else if seen_tool_calls.contains_key(&call_key) {
                true
            } else {
                seen_tool_calls.insert(call_key.clone(), String::new());
                false
            };
            let prior_failures = *tool_call_failures.get(&call_key).unwrap_or(&0);
            let failure_stop = prior_failures >= MAX_IDENTICAL_FAILURES;
            let mut executed = false;
            let mut screen_image: Option<String> = None;
            let tool_result = if failure_stop {
                format!(
                    "Error: this exact '{}' call already failed {} times with identical arguments. STOP retrying it - change your arguments, use a different tool, or give your final answer explaining what is blocking you.",
                    tool_name, prior_failures
                )
            } else if duplicate_call {
                match seen_tool_calls.get(&call_key).map(|s| s.as_str()) {
                    Some(cached) if !cached.is_empty() => format!(
                        "[cached result] This exact '{}' call already ran successfully; its result is repeated below because the earlier copy was compacted out of the context. Use it and continue - do NOT call this tool again with the same arguments.\n\n{}",
                        tool_name, cached
                    ),
                    _ => format!(
                        "Error: identical '{}' call with the same arguments was already executed and returned a result. Do not repeat it - change your arguments or approach, or give your final answer.",
                        tool_name
                    ),
                }
            } else if args_invalid {
                executed = true;
                format!(
                    "Error: the '{}' call arguments were truncated or malformed - the context window was likely full when the response was generated. Do NOT retry the same call. Use a smaller operation instead: prefer edit_file with a small old_string/new_string over write_file for existing files, and read files in ranges with line_start/line_end.",
                    tool_name
                )
            } else if tool_name == "internet_search" {
                if search_queries_used >= MAX_SEARCH_QUERIES_PER_TASK {
                    "Error: maximum 10 DuckDuckGo searches per task reached".to_string()
                } else {
                    search_queries_used += 1;
                    executed = true;
                    dispatch_tool_call(&tool_name, args_json.as_ref(), state.clone(), conv_id, &window, &mut screen_image).await
                }
            } else {
                executed = true;
                dispatch_tool_call(&tool_name, args_json.as_ref(), state.clone(), conv_id, &window, &mut screen_image).await
            };
            let final_result = if tool_result.starts_with("Unknown tool") {
                match tool_executor
                    .execute_by_name(&tool_name, &tool_call.arguments, conv_id)
                    .await
                {
                    Ok(result) => result,
                    Err(e) => format!("Tool execution error: {}", e),
                }
            } else {
                tool_result
            };
            let tool_duration_ms = tool_started.elapsed().as_millis() as u64;
            let is_error = final_result.starts_with("Error")
                || final_result.starts_with("Tool execution error")
                || final_result.starts_with("Unknown tool");

            // Paste Vault: a successful read_paste marks its document as
            // satisfied — the gate is only lifted once the result has been
            // pushed into the conversation history below.
            if tool_name == "read_paste" && !is_error {
                if let Some(pid) = args_json
                    .as_ref()
                    .and_then(|a| a.get("paste_id"))
                    .and_then(|v| v.as_str())
                {
                    satisfied_paste_ids.push(pid.to_string());
                }
            }

            // Track consecutive identical failures and invalidate the dedup
            // cache when a mutating tool succeeds (it may change what
            // read-only tools would return).
            if executed {
                if is_error {
                    *tool_call_failures.entry(call_key.clone()).or_insert(0) += 1;
                } else {
                    tool_call_failures.remove(&call_key);
                    if dedup_cached {
                        seen_tool_calls.insert(call_key.clone(), final_result.clone());
                    }
                    if DEDUP_EXEMPT_TOOLS.contains(&tool_name.as_str()) {
                        seen_tool_calls.clear();
                        read_call_counts.clear();
                    }
                }
            }

            if tool_name == "internet_search"
                && !final_result.starts_with("Error")
                && final_result.contains("\"results\"")
            {
                web_search_used = true;
                web_search_result = Some(final_result.clone());
            }
            if matches!(tool_name.as_str(), "open_webpage")
                && web_tool_result_is_usable(tool_name.as_str(), &final_result)
            {
                web_sources_read = true;
            }

            println!(
                "[TOOLS] Tool execution result length: {} chars",
                final_result.len()
            );

            let error_preview: Option<String> = if is_error {
                Some(final_result.chars().take(500).collect())
            } else {
                None
            };
            // File-content tools: attach a compact line-diff (from the
            // file_operations before/after snapshots) for the UI badges.
            let diff_json = if executed && !is_error {
                tool_call_diff_json(conv_id, &tool_name, args_json.as_ref())
            } else {
                None
            };
            if let Some(d) = diff_json.as_deref() {
                let _ = state.db.as_ref().set_tool_call_diff(&tool_call_id, d);
            }
            match state.db.as_ref().update_tool_call_state(
                &tool_call_id,
                if is_error { "Failed" } else { "Completed" },
                Some(&final_result),
                error_preview.as_deref(),
            ) {
                Ok(_) => println!(
                    "[DB] Tool call {} updated to {}",
                    tool_call_id,
                    if is_error { "Failed" } else { "Completed" }
                ),
                Err(e) => eprintln!(
                    "[DB ERROR] Failed to update tool call {}: {}",
                    tool_call_id, e
                ),
            }

            let _ = window.emit(
                "tool_call_completed",
                serde_json::json!({
                    "id": tool_call_id,
                    "tool_name": tool_name,
                    "result": final_result,
                    "duration_ms": tool_duration_ms,
                    "is_error": is_error,
                    "diff": diff_json,
                    "conversation_id": conv_id
                }),
            );

            tool_results.push((
                tool_call_id.clone(),
                tool_name.clone(),
                final_result,
                if is_error { None } else { screen_image },
            ));
        }

        // Add tool result messages to conversation with truncation
        for (tool_call_id, tool_name, result, screen_image) in &tool_results {
            let result_budget = if LARGE_RESULT_TOOLS.contains(&tool_name.as_str()) {
                max_large_tool_result_tokens
            } else {
                max_tool_result_tokens
            };
            let truncated_result = truncate_tool_result(result, result_budget);
            let _ = state.db.as_ref().add_message_with_tool_call_id(
                conv_id,
                "tool",
                &truncated_result,
                None,
                Some(tool_call_id),
            );
            // A successful capture_screen attaches the screenshot as a real
            // multimodal image_url part on the tool message — the model
            // receives actual image input, not base64 text.
            let msg = if let Some(data_url) = screen_image {
                serde_json::json!({
                    "role": "tool",
                    "content": [
                        { "type": "text", "text": truncated_result },
                        { "type": "image_url", "image_url": { "url": data_url } }
                    ],
                    "tool_call_id": tool_call_id
                })
            } else {
                serde_json::json!({
                    "role": "tool",
                    "content": truncated_result,
                    "tool_call_id": tool_call_id
                })
            };
            chat_messages.push(msg);
        }

        // Paste Vault gate: results are now in the history — lift the read
        // requirement for every document that was successfully read.
        for pid in satisfied_paste_ids.drain(..) {
            if pending_paste_reads.remove(&pid) {
                println!("[PasteVault] Read gate satisfied for {}", pid);
            }
        }
        paste_gate_strikes = 0;

        if web_search_used && !web_sources_read && !web_sources_prefetched {
            web_sources_prefetched = true;
            if let Some(search_result) = web_search_result.as_deref() {
                if prefetch_web_sources_from_search(
                    search_result,
                    state.clone(),
                    conv_id,
                    if assistant_msg_id > 0 {
                        Some(assistant_msg_id)
                    } else {
                        None
                    },
                    &window,
                    &mut chat_messages,
                    max_tool_result_tokens,
                )
                .await
                {
                    web_sources_read = true;
                    println!("[TOOLS] Auto-opened usable web sources after DuckDuckGo search");
                } else {
                    println!("[TOOLS] No usable web sources extracted after DuckDuckGo search");
                }
            }
        }

        println!("[TOOLS] Starting multi-turn tool execution loop");
        entered_multi_turn = true;

        // Multi-turn loop for tool calling
        // Shared episode state across iterations
        let mut multi_turn_episode_id: u32 = 0;
        let mut multi_turn_last_was_reasoning: bool = false;
        let mut iteration = 0;
        let mut no_progress_iterations = 0u32;
        let mut premature_stop_nudges = 0u32;
        // Loop detection: signature (tool name + canonical arguments) of the
        // previous iteration's tool calls. An exact repeat means the model is
        // re-guessing instead of using the results it already received.
        let mut last_tool_signature: Option<String> = None;
        let mut identical_call_streak: u32 = 0;
        // Periodic tool-call cycles (A,B,A,B,...) evade the consecutive-
        // duplicate streak above; keep recent iteration signatures to
        // detect a repeating block and force a stop when it persists.
        let mut signature_history: std::collections::VecDeque<String> =
            std::collections::VecDeque::new();
        let mut cycle_streak: u32 = 0;
        // Reasoning retention mirrors the DB-side rule: only the NEWEST
        // assistant message keeps reasoning_content. Intermediate
        // tool-loop messages used to accumulate every iteration's full
        // reasoning — resent to the model on every subsequent call (the
        // largest token consumer in long agentic runs).
        let mut reasoning_msg_idx: Option<usize> = chat_messages
            .iter()
            .rposition(|m| {
                m.get("reasoning_content")
                    .and_then(|r| r.as_str())
                    .map(|s| !s.is_empty())
                    .unwrap_or(false)
            });

        loop {
            iteration += 1;
            println!("[TOOLS] Iteration {}", iteration);

            // Stop promptly if the user cancelled while tools were executing:
            // don't start another generation round.
            if *generation_cancelled.lock().await {
                println!("[CANCEL] Generation cancelled during tool execution, stopping loop");
                taskflow_abnormal_end = true;
                if response_content.trim().is_empty() {
                    final_response_content =
                        "Génération interrompue par l'utilisateur.".to_string();
                }
                let _ = state
                    .db
                    .as_ref()
                    .set_task_status(conv_id, TaskStatus::Failed);
                break;
            }

            let generation_cancelled = generation_cancelled.clone();
            let mut engine = state.engine_guard().await;
            let db = state.db.as_ref();

            // Agentic continuation turns are pure tool-driving: cap the
            // sampling temperature so weak models stop degenerating
            // (merged statements, truncated identifiers, invented ops)
            // while emitting tool-call arguments. Restored after the call.
            const TOOL_LOOP_MAX_TEMPERATURE: f32 = 0.3;
            let saved_temperature = engine.params().temperature;
            if saved_temperature > TOOL_LOOP_MAX_TEMPERATURE {
                engine.params_mut().temperature = TOOL_LOOP_MAX_TEMPERATURE;
            }

            // Manage context budget before generation. The cycle-based
            // compactor keeps the in-flight tool loop (current cycle is
            // mandatory) and only drops/summarizes older cycles - the old
            // turn-based trimmer treated the whole agentic exchange as a
            // single turn and wiped it down to the user message.
            if let Err(e) = manage_context_budget_async(
                &mut chat_messages,
                &engine,
                &context_config,
                conv_id,
                db,
                operation_mode,
                tools_enabled,
            )
            .await
            {
                eprintln!("[CONTEXT] Context budget management failed: {}", e);
            }

            // Validate history coherence before sending to llama.cpp
            if let Err(e) = validate_history_coherence(&chat_messages) {
                eprintln!("[VALIDATION ERROR] History coherence check failed: {}", e);
                eprintln!("[VALIDATION ERROR] This would cause llama.cpp Jinja template error");
                eprintln!(
                    "[VALIDATION ERROR] Current history ({} messages):",
                    chat_messages.len()
                );
                for (i, msg) in chat_messages.iter().enumerate() {
                    eprintln!(
                        "[VALIDATION ERROR]   [{}] role: {}",
                        i,
                        msg.get("role")
                            .and_then(|r| r.as_str())
                            .unwrap_or("unknown")
                    );
                }
                return Err(format!("History validation failed: {}", e));
            }

            // Keep the same tools gate for every iteration of this turn:
            // the conversation flag was resolved once before the first
            // generation and must not silently flip mid-agent-loop.
            let enable_tools = tools_enabled;
            println!(
                "[TOOLS] Multi-turn iteration {} - conversation tools enabled: {}",
                iteration, tools_enabled
            );
            println!(
                "[TOOLS] Multi-turn iteration {} - including tools: {} (mode {:?})",
                iteration, enable_tools, operation_mode
            );

            println!("[TOOLS] Generating with tools enabled: {}", enable_tools);

            // Pass episode state to generate_stream to continue numbering across iterations
            let starting_episode_id = multi_turn_episode_id;
            let starting_last_was_reasoning = multi_turn_last_was_reasoning;
            // Forced tool choice: web sources must be read after a search,
            // and Paste Vault documents must be read before the model may
            // answer about them. The tool list is restricted to the
            // corresponding tools so the model cannot stall on unrelated calls.
            let mut forced_tool_names: Vec<String> = Vec::new();
            if enable_tools && web_search_used && !web_sources_read {
                forced_tool_names.push("internet_search".to_string());
                forced_tool_names.push("open_webpage".to_string());
            }
            if enable_tools && !pending_paste_reads.is_empty() && !paste_gate_released {
                forced_tool_names.push("read_paste".to_string());
                forced_tool_names.push("get_paste_info".to_string());
                forced_tool_names.push("search_paste".to_string());
            }

            notify_model_loading(&engine, &window).await;
            let continuous = generate_continuous_response(
                &engine,
                &mut chat_messages,
                context_length,
                RESERVE_FOR_OUTPUT,
                thinking_mode,
                generation_cancelled.clone(),
                &window,
                enable_tools,
                operation_mode,
                &forced_tool_names,
                starting_episode_id,
                starting_last_was_reasoning,
                conv_id,
                db,
            )
            .await;
            // Restore BEFORE `?` so an error return cannot leave the
            // lowered temperature stuck in the shared client params.
            engine.params_mut().temperature = saved_temperature;
            let continuous = continuous.map_err(|e| e.to_string())?;

            record_turn_metric(state.inner(), conv_id, &current_model, &continuous);

            let response = continuous.content;
            let reasoning = continuous.reasoning;
            let new_tool_calls = continuous.tool_calls;
            let final_episode_id = continuous.episode_id;
            let final_last_was_reasoning = continuous.last_was_reasoning;
            let end_reason = continuous.end_reason;

            println!(
                "[STREAM] Multi-turn iteration {} ended with reason: {:?}",
                iteration, end_reason
            );

            drop(engine);

            println!("[TOOLS] Iteration {} - Tool calls: {}, Response length: {}, Reasoning length: {:?}",
                iteration + 1,
                new_tool_calls.len(),
                response.len(),
                reasoning.as_ref().map(|r| r.len())
            );

            // Update shared episode state for next iteration
            multi_turn_episode_id = final_episode_id;
            // If tool calls were made, reset last_was_reasoning to force new episode on next generation
            // This ensures each tool continuation gets its own thinking block
            if !new_tool_calls.is_empty() {
                multi_turn_last_was_reasoning = false;
                println!("[TOOLS] Tool calls detected, resetting last_was_reasoning to force new episode");

                // Update task state to indicate tool execution
                let _ = state
                    .db
                    .as_ref()
                    .set_task_status(conv_id, TaskStatus::ExecutingTools);
            } else {
                multi_turn_last_was_reasoning = final_last_was_reasoning;
            }

            let has_content = !response.trim().is_empty();
            let has_tool_calls = !new_tool_calls.is_empty();

            if has_tool_calls {
                no_progress_iterations = 0;
            } else {
                if matches!(
                    &end_reason,
                    GenerationEndReason::Error(_)
                        | GenerationEndReason::Cancelled
                        | GenerationEndReason::ContextExceeded
                ) {
                    println!("[TOOLS] Generation ended abnormally: {:?}", end_reason);
                    taskflow_abnormal_end = true;
                    final_response_content = if has_content {
                        response
                    } else {
                        format!(
                            "Generation ended before producing a usable response: {:?}",
                            end_reason
                        )
                    };
                    final_reasoning_content = reasoning;
                    let _ = state
                        .db
                        .as_ref()
                        .set_task_status(conv_id, TaskStatus::Failed);
                    break;
                }

                if !has_content {
                    no_progress_iterations += 1;
                    println!(
                        "[TOOLS] Iteration {} made no progress (content={}, tools={}, reasoning_len={})",
                        iteration,
                        has_content,
                        has_tool_calls,
                        reasoning.as_ref().map(|r| r.len()).unwrap_or(0)
                    );
                    if no_progress_iterations >= MAX_NO_PROGRESS_ITERATIONS {
                        println!(
                            "[TOOLS] Stopping after {} consecutive no-progress iterations",
                            no_progress_iterations
                        );
                        final_response_content = response;
                        final_reasoning_content = reasoning;
                        let _ = state
                            .db
                            .as_ref()
                            .set_task_status(conv_id, TaskStatus::Completed);
                        break;
                    }
                    // The model produced neither content nor a tool call — almost
                    // always a malformed channel/tool emission that llama.cpp
                    // could not parse. Re-sending the identical prompt makes it
                    // repeat the same failure, so inject a corrective nudge that
                    // changes the prompt and gives it a concrete way forward.
                    // Weak models stall here and start asking the user to
                    // re-confirm data already in the conversation: the nudge
                    // must name the expected call shape and forbid that.
                    let last_user_excerpt: String = chat_messages
                        .iter()
                        .rev()
                        .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(300)
                        .collect();
                    chat_messages.push(serde_json::json!({
                        "role": "user",
                        "content": format!(
                            "[system] Your previous response was empty or malformed and could not be parsed. Do NOT repeat it and do NOT ask the user to re-send information already present in the conversation. If the task requires a tool, emit ONE valid tool call now with arguments as a proper JSON object (for call_mcp_tool: connector, tool, and arguments matching the schema you just fetched). Otherwise give your final answer in plain text. The user's request was: \"{}\"",
                            last_user_excerpt
                        )
                    }));
                    let _ = state
                        .db
                        .as_ref()
                        .set_task_status(conv_id, TaskStatus::Generating);
                    continue;
                }

                // Premature stop: the model produced a text-only reply while
                // the task plan still has unfinished steps. Weak models do
                // this after tool failures - they narrate progress ("Je
                // continue...") instead of emitting the next tool call, and
                // the reply would otherwise end the whole agentic run. Nudge
                // it to continue; the nudge gives an explicit escape hatch
                // (update the plan, then answer) so a genuinely finished or
                // blocked task still terminates, bounded by
                // MAX_PREMATURE_STOP_NUDGES.
                if premature_stop_nudges < MAX_PREMATURE_STOP_NUDGES {
                    let unfinished: Vec<String> = crate::taskflow::plans_for_conversation(
                        state.db.as_ref(),
                        conv_id,
                    )
                    .last()
                    .and_then(|p| p.get("steps").and_then(|s| s.as_array()).cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter(|s| {
                        matches!(
                            s.get("status").and_then(|v| v.as_str()),
                            Some("pending") | Some("in_progress")
                        )
                    })
                    .filter_map(|s| {
                        s.get("title")
                            .and_then(|t| t.as_str())
                            .map(str::to_string)
                    })
                    .take(8)
                    .collect();
                    if !unfinished.is_empty() {
                        premature_stop_nudges += 1;
                        println!(
                            "[TOOLS] Iteration {}: text-only reply with {} unfinished plan step(s) - nudging to continue ({} / {})",
                            iteration,
                            unfinished.len(),
                            premature_stop_nudges,
                            MAX_PREMATURE_STOP_NUDGES
                        );
                        chat_messages.push(serde_json::json!({
                            "role": "user",
                            "content": format!(
                                "[system] Your reply contained no tool call, but the task plan still has unfinished steps: {}. If the task is NOT finished, continue working NOW: emit the next tool call(s) immediately instead of narrating progress. If the task IS finished or genuinely blocked, first update the plan with task_plan (mark remaining steps completed/skipped/failed with a summary), then give your final answer in plain text.",
                                unfinished.join(", ")
                            )
                        }));
                        let _ = state
                            .db
                            .as_ref()
                            .set_task_status(conv_id, TaskStatus::Generating);
                        continue;
                    }
                }

                if end_reason == GenerationEndReason::MaxTokens {
                    println!("[CONTINUATION] Response reached continuation/context limit with no tool calls; returning accumulated response");
                }
                println!("[TOOLS] No more tool calls and response is non-empty, this is final");
                final_response_content = response;
                final_reasoning_content = reasoning;
                let _ = state
                    .db
                    .as_ref()
                    .set_task_status(conv_id, TaskStatus::Completed);
                break;
            }

            // Safety limit to prevent infinite loops
            if iteration >= MAX_TOOL_ITERATIONS {
                println!(
                    "[TOOLS] Warning: Hit max iterations {}, forcing stop",
                    MAX_TOOL_ITERATIONS
                );
                taskflow_abnormal_end = true;
                final_response_content = response;
                final_reasoning_content = reasoning;
                break;
            }

            // Save assistant message with tool calls to DB. If the write
            // fails (typically the conversation was deleted mid-generation),
            // stop the tool loop instead of erroring out: every later write
            // would fail the same way and the already-streamed answer is
            // more useful than a "Message failed" popup.
            let assistant_message_id = match state
                .db
                .as_ref()
                .add_message(conv_id, "assistant", "", None)
            {
                Ok(id) => id,
                Err(e) => {
                    eprintln!(
                        "[DB ERROR] Failed to save assistant tool-call message (conv {}): {} - ending tool loop",
                        conv_id, e
                    );
                    taskflow_abnormal_end = true;
                    break;
                }
            };

            crate::taskflow::note_message(conv_id, assistant_message_id);

            // Save tool_calls to database and execute them
            let mut new_tool_results: Vec<(String, String, String, Option<String>)> = Vec::new();

            for tool_call in &new_tool_calls {
                // Same unwrapping as the initial batch above.
                let unwrapped_call = effective_tool_call(tool_call);
                let tool_call = &unwrapped_call;
                let mut args_json: Option<serde_json::Value> =
                    serde_json::from_str(&tool_call.arguments).ok();
                // Same as above: optional "description" argument becomes the
                // stored tool description and is stripped from the args.
                let description = args_json
                    .as_mut()
                    .and_then(|a| a.as_object_mut())
                    .and_then(|o| o.remove("description"))
                    .and_then(|v| v.as_str().map(str::to_string))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("Tool call to {}", tool_call.name));
                // See note above: truncated generations leave invalid JSON.
                let args_invalid = !tool_call.arguments.trim().is_empty() && args_json.is_none();

                // Save tool call to database with assistant message ID
                match state.db.as_ref().add_tool_call_simple(
                    conv_id,
                    Some(assistant_message_id),
                    &tool_call.id,
                    &tool_call.name,
                    &description,
                    args_json.as_ref(),
                    "Pending",
                    None,
                    None,
                ) {
                    Ok(_) => println!(
                        "[DB] Tool call {} saved to database (multi-turn)",
                        tool_call.id
                    ),
                    Err(e) => eprintln!(
                        "[DB ERROR] Failed to save tool call {}: {}",
                        tool_call.id, e
                    ),
                }

                // TaskFlow: assign this call to the plan's active step.
                let taskflow_step = if tool_call.name == "task_plan" {
                    None
                } else {
                    crate::taskflow::tag_tool_call(
                        state.db.as_ref(),
                        conv_id,
                        &tool_call.id,
                    )
                };

                // Emit tool_call_detected event for UI
                let _ = window.emit(
                    "tool_call_detected",
                    serde_json::json!({
                        "id": tool_call.id,
                        "tool_name": tool_call.name,
                        "description": description,
                        "arguments": args_json,
                        "state": "Pending",
                        "conversation_id": conv_id,
                        "taskflow_step": taskflow_step
                    }),
                );

                let tool_started = std::time::Instant::now();
                let call_key = format!(
                    "{}:{}",
                    tool_call.name,
                    args_json
                        .as_ref()
                        .map(|v| v.to_string())
                        .unwrap_or_default()
                );
                let dedup_cached = !DEDUP_EXEMPT_TOOLS.contains(&tool_call.name.as_str())
                    && !LARGE_RESULT_TOOLS.contains(&tool_call.name.as_str());
                let duplicate_call = if DEDUP_EXEMPT_TOOLS.contains(&tool_call.name.as_str()) {
                    false
                } else if LARGE_RESULT_TOOLS.contains(&tool_call.name.as_str()) {
                    let n = read_call_counts.entry(call_key.clone()).or_insert(0);
                    *n += 1;
                    *n > MAX_IDENTICAL_READS
                } else if seen_tool_calls.contains_key(&call_key) {
                    true
                } else {
                    seen_tool_calls.insert(call_key.clone(), String::new());
                    false
                };
                let prior_failures = *tool_call_failures.get(&call_key).unwrap_or(&0);
                let failure_stop = prior_failures >= MAX_IDENTICAL_FAILURES;
                let mut executed = false;
                let mut screen_image: Option<String> = None;
                let mut tool_result = if failure_stop {
                    format!(
                        "Error: this exact '{}' call already failed {} times with identical arguments. STOP retrying it - change your arguments, use a different tool, or give your final answer explaining what is blocking you.",
                        tool_call.name, prior_failures
                    )
                } else if duplicate_call {
                    match seen_tool_calls.get(&call_key).map(|s| s.as_str()) {
                        Some(cached) if !cached.is_empty() => format!(
                            "[cached result] This exact '{}' call already ran successfully; its result is repeated below because the earlier copy was compacted out of the context. Use it and continue - do NOT call this tool again with the same arguments.\n\n{}",
                            tool_call.name, cached
                        ),
                        _ => format!(
                            "Error: identical '{}' call with the same arguments was already executed and returned a result. Do not repeat it - change your arguments or approach, or give your final answer.",
                            tool_call.name
                        ),
                    }
                } else if args_invalid {
                    executed = true;
                    format!(
                        "Error: the '{}' call arguments were truncated or malformed - the context window was likely full when the response was generated. Do NOT retry the same call. Use a smaller operation instead: prefer edit_file with a small old_string/new_string over write_file for existing files, and read files in ranges with line_start/line_end.",
                        tool_call.name
                    )
                } else if tool_call.name == "internet_search" {
                    if search_queries_used >= MAX_SEARCH_QUERIES_PER_TASK {
                        "Error: maximum 10 DuckDuckGo searches per task reached".to_string()
                    } else {
                        search_queries_used += 1;
                        executed = true;
                        dispatch_tool_call(
                            &tool_call.name,
                            args_json.as_ref(),
                            state.clone(),
                            conv_id,
                            &window,
                            &mut screen_image,
                        )
                        .await
                    }
                } else {
                    executed = true;
                    dispatch_tool_call(&tool_call.name, args_json.as_ref(), state.clone(), conv_id, &window, &mut screen_image)
                        .await
                };
                let tool_duration_ms = tool_started.elapsed().as_millis() as u64;
                let is_error = tool_result.starts_with("Error")
                    || tool_result.starts_with("Tool execution error")
                    || tool_result.starts_with("Unknown tool");

                // Closest-match hint: when a file tool fails because the model
                // guessed a wrong path ("README.text" vs "README.txt"), append
                // the real project paths so the next call uses an exact name.
                if is_error && is_missing_path_error(&tool_result) {
                    if let Some(bad) = path_arg_from(args_json.as_ref()) {
                        let project_arg = args_json
                            .as_ref()
                            .and_then(|a| a.get("project"))
                            .and_then(|v| v.as_str());
                        let suggestions = closest_path_suggestions(
                            state.db.as_ref(),
                            conv_id,
                            &bad,
                            project_arg,
                        );
                        if !suggestions.is_empty() {
                            tool_result.push_str(&format!(
                                "\n\nClosest matches in the project: {}. Copy one of these paths exactly - do not guess variants.",
                                suggestions.join(", ")
                            ));
                        }
                    }
                }

                // Paste Vault: successful read_paste satisfies the read gate
                // once its result is pushed into the history below.
                if tool_call.name == "read_paste" && !is_error {
                    if let Some(pid) = args_json
                        .as_ref()
                        .and_then(|a| a.get("paste_id"))
                        .and_then(|v| v.as_str())
                    {
                        satisfied_paste_ids.push(pid.to_string());
                    }
                }

                // Track consecutive identical failures and invalidate the
                // dedup cache when a mutating tool succeeds.
                if executed {
                    if is_error {
                        *tool_call_failures.entry(call_key.clone()).or_insert(0) += 1;
                    } else {
                        tool_call_failures.remove(&call_key);
                        if dedup_cached {
                            seen_tool_calls.insert(call_key.clone(), tool_result.clone());
                        }
                        if DEDUP_EXEMPT_TOOLS.contains(&tool_call.name.as_str()) {
                            seen_tool_calls.clear();
                            read_call_counts.clear();
                        }
                    }
                }

                if tool_call.name == "internet_search"
                    && !tool_result.starts_with("Error")
                    && tool_result.contains("\"results\"")
                {
                    web_search_used = true;
                    web_search_result = Some(tool_result.clone());
                }
                if matches!(tool_call.name.as_str(), "open_webpage")
                    && web_tool_result_is_usable(tool_call.name.as_str(), &tool_result)
                {
                    web_sources_read = true;
                }

                // Track file modifications for apply_patch tool
                if tool_call.name == "apply_patch" {
                    if let Some(args) = args_json.as_ref() {
                        if let Some(file_path) = args.get("file_path").and_then(|p| p.as_str()) {
                            // Calculate a simple hash of the file content using std
                            use std::collections::hash_map::DefaultHasher;
                            use std::hash::{Hash, Hasher};
                            let mut hasher = DefaultHasher::new();
                            tool_result.hash(&mut hasher);
                            let hash = format!("{:x}", hasher.finish());
                            let _ = state
                                .db
                                .as_ref()
                                .add_file_modification(conv_id, file_path, &hash, "modified");
                            println!("[TASK] Tracked file modification: {}", file_path);
                        }
                    }
                }

                // Track errors in task state
                if tool_result.contains("error")
                    || tool_result.contains("Error")
                    || tool_result.contains("failed")
                {
                    let _ = state.db.as_ref().add_error(
                        conv_id,
                        &format!("Tool call {} failed: {}", tool_call.name, tool_result),
                    );
                }

                // Update tool call state
                let error_preview: Option<String> = if is_error {
                    Some(tool_result.chars().take(500).collect())
                } else {
                    None
                };
                // File-content tools: attach a compact line-diff (from the
                // file_operations before/after snapshots) for the UI badges.
                let diff_json = if executed && !is_error {
                    tool_call_diff_json(conv_id, &tool_call.name, args_json.as_ref())
                } else {
                    None
                };
                if let Some(d) = diff_json.as_deref() {
                    let _ = state.db.as_ref().set_tool_call_diff(&tool_call.id, d);
                }
                match state.db.as_ref().update_tool_call_state(
                    &tool_call.id,
                    if is_error { "Failed" } else { "Completed" },
                    Some(&tool_result),
                    error_preview.as_deref(),
                ) {
                    Ok(_) => println!(
                        "[DB] Tool call {} updated to {} (multi-turn)",
                        tool_call.id,
                        if is_error { "Failed" } else { "Completed" }
                    ),
                    Err(e) => eprintln!(
                        "[DB ERROR] Failed to update tool call {}: {}",
                        tool_call.id, e
                    ),
                }

                let _ = window.emit(
                    "tool_call_completed",
                    serde_json::json!({
                        "id": tool_call.id,
                        "tool_name": tool_call.name,
                        "result": tool_result,
                        "duration_ms": tool_duration_ms,
                        "is_error": is_error,
                        "diff": diff_json,
                        "conversation_id": conv_id
                    }),
                );

                new_tool_results.push((
                    tool_call.id.clone(),
                    tool_call.name.clone(),
                    tool_result,
                    if is_error { None } else { screen_image },
                ));
            }

            // Add assistant message with tool_calls to conversation
            let mut new_tool_calls_array = Vec::new();
            for tool_call in &new_tool_calls {
                new_tool_calls_array.push(serde_json::json!({
                    "id": tool_call.id,
                    "type": "function",
                    "function": {
                        "name": tool_call.name,
                        "arguments": ensure_valid_arguments_json(&tool_call.arguments)
                    }
                }));
            }
            // Same as above: keep the iteration's reasoning + text so the
            // model retains its train of thought across tool calls.
            let mut assistant_tool_msg = serde_json::json!({
                "role": "assistant",
                "content": if response.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::String(response.clone())
                },
                "tool_calls": new_tool_calls_array
            });
            if let Some(r) = reasoning.as_deref().filter(|r| !r.trim().is_empty()) {
                assistant_tool_msg["reasoning_content"] =
                    serde_json::Value::String(plain_reasoning_text(r));
            }
            // Strip reasoning from the previous newest assistant message —
            // only the latest one is kept (same policy as DB-loaded history).
            if let Some(idx) = reasoning_msg_idx.take() {
                if let Some(obj) = chat_messages.get_mut(idx).and_then(|m| m.as_object_mut()) {
                    obj.remove("reasoning_content");
                }
            }
            if assistant_tool_msg.get("reasoning_content").is_some() {
                reasoning_msg_idx = Some(chat_messages.len());
            }
            chat_messages.push(assistant_tool_msg);

            // Add tool result messages to conversation with truncation
            for (tool_call_id, tool_name, result, screen_image) in &new_tool_results {
                let result_budget = if LARGE_RESULT_TOOLS.contains(&tool_name.as_str()) {
                    max_large_tool_result_tokens
                } else {
                    max_tool_result_tokens
                };
                let truncated_result = truncate_tool_result(result, result_budget);
                let _ = state.db.as_ref().add_message_with_tool_call_id(
                    conv_id,
                    "tool",
                    &truncated_result,
                    None,
                    Some(tool_call_id),
                );
                // capture_screen success: attach the screenshot as a real
                // multimodal image_url part on the tool message.
                let msg = if let Some(data_url) = screen_image {
                    serde_json::json!({
                        "role": "tool",
                        "content": [
                            { "type": "text", "text": truncated_result },
                            { "type": "image_url", "image_url": { "url": data_url } }
                        ],
                        "tool_call_id": tool_call_id
                    })
                } else {
                    serde_json::json!({
                        "role": "tool",
                        "content": truncated_result,
                        "tool_call_id": tool_call_id
                    })
                };
                chat_messages.push(msg);
            }

            // Loop detection: identical tool calls (same name + same
            // arguments, ids excluded) two iterations in a row mean the model
            // is stuck re-emitting a call it already has the result for.
            // Inject an explicit nudge so the next prompt differs; the streak
            // resets as soon as the model tries anything else.
            {
                let mut sig_parts: Vec<String> = new_tool_calls
                    .iter()
                    .map(|tc| {
                        let args = serde_json::from_str::<serde_json::Value>(&tc.arguments)
                            .map(|v| v.to_string())
                            .unwrap_or_else(|_| tc.arguments.trim().to_string());
                        format!("{}{}", tc.name, args)
                    })
                    .collect();
                sig_parts.sort();
                let signature = sig_parts.join("|");
                signature_history.push_back(signature.clone());
                if signature_history.len() > 12 {
                    signature_history.pop_front();
                }
                if last_tool_signature.as_deref() == Some(signature.as_str()) {
                    identical_call_streak += 1;
                    chat_messages.push(serde_json::json!({
                        "role": "user",
                        "content": format!(
                            "[system] You emitted the exact same tool call(s) {} time(s) in a row with identical arguments and already have their results. Do NOT repeat them. Either change your arguments, use a different tool (list_files or search_in_files give exact names), or give your final answer explaining what is blocking you.",
                            identical_call_streak + 1
                        )
                    }));
                    println!(
                        "[TOOLS] Identical tool-call loop detected (streak {}), corrective nudge injected",
                        identical_call_streak + 1
                    );
                } else {
                    identical_call_streak = 0;
                }
                last_tool_signature = Some(signature);

                // Periodic-cycle detection: A,B,A,B,... never trips the
                // consecutive streak. Check whether the tail of the history
                // is the same 1-3 call block repeated, and escalate: nudge
                // first, force a stop when the cycle refuses to break.
                let hist_len = signature_history.len();
                let mut cycle_period = 0usize;
                for p in 1..=3usize {
                    if hist_len >= 2 * p {
                        let tail: Vec<&String> =
                            signature_history.iter().rev().take(p).collect();
                        let prev: Vec<&String> = signature_history
                            .iter()
                            .rev()
                            .skip(p)
                            .take(p)
                            .collect();
                        if tail == prev {
                            cycle_period = p;
                            break;
                        }
                    }
                }
                if cycle_period > 0 {
                    cycle_streak += 1;
                    if cycle_streak >= 4 {
                        println!(
                            "[TOOLS] Tool-call cycle (period {}) persisted {} times - forcing stop",
                            cycle_period, cycle_streak
                        );
                        taskflow_abnormal_end = true;
                        final_response_content = if response.trim().is_empty() {
                            "Stopped: the assistant kept repeating the same sequence of tool calls without making progress.".to_string()
                        } else {
                            response
                        };
                        final_reasoning_content = reasoning.clone();
                        break;
                    }
                    chat_messages.push(serde_json::json!({
                        "role": "user",
                        "content": format!(
                            "[system] Cycle detected: you have repeated the same sequence of {} tool call(s) {} time(s) in a row. Do NOT emit that sequence again - use the results already in this conversation, try a genuinely different approach, or give your final answer now.",
                            cycle_period, cycle_streak + 1
                        )
                    }));
                    println!(
                        "[TOOLS] Periodic tool-call cycle detected (period {}, streak {}), corrective nudge injected",
                        cycle_period, cycle_streak + 1
                    );
                } else {
                    cycle_streak = 0;
                }
            }

            // Paste Vault gate: results are transmitted — lift the read
            // requirement for documents that were successfully read.
            let mut made_paste_progress = false;
            for pid in satisfied_paste_ids.drain(..) {
                if pending_paste_reads.remove(&pid) {
                    made_paste_progress = true;
                    println!("[PasteVault] Read gate satisfied for {}", pid);
                }
            }

            // Anti-loop guard: if the model keeps refusing to read the
            // required documents, nudge it explicitly, then release the gate
            // so generation can always terminate with an answer.
            if !pending_paste_reads.is_empty() && !paste_gate_released {
                if made_paste_progress {
                    paste_gate_strikes = 0;
                } else {
                    paste_gate_strikes += 1;
                    if paste_gate_strikes == 3 {
                        let ids: Vec<&String> = pending_paste_reads.iter().collect();
                        chat_messages.push(serde_json::json!({
                            "role": "user",
                            "content": format!("[system] You have NOT yet read the required Paste Vault document(s): {}. You must call read_paste with each paste_id (use line_start/line_end for large documents) BEFORE giving your final answer.", ids.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))
                        }));
                        println!(
                            "[PasteVault] Read gate nudge injected ({} pending)",
                            pending_paste_reads.len()
                        );
                    } else if paste_gate_strikes >= 8 {
                        paste_gate_released = true;
                        println!(
                            "[PasteVault] Releasing read gate after {} strikes to avoid an infinite loop ({} documents unread)",
                            paste_gate_strikes,
                            pending_paste_reads.len()
                        );
                    }
                }
            }

            if web_search_used && !web_sources_read && !web_sources_prefetched {
                web_sources_prefetched = true;
                if let Some(search_result) = web_search_result.as_deref() {
                    if prefetch_web_sources_from_search(
                        search_result,
                        state.clone(),
                        conv_id,
                        Some(assistant_message_id),
                        &window,
                        &mut chat_messages,
                        max_tool_result_tokens,
                    )
                    .await
                    {
                        web_sources_read = true;
                        println!("[TOOLS] Auto-opened usable web sources after DuckDuckGo search");
                    } else {
                        println!("[TOOLS] No usable web sources extracted after DuckDuckGo search");
                    }
                }
            }

            println!(
                "[TOOLS] Added {} tool results, continuing loop",
                new_tool_results.len()
            );
        }
    }

    // If final response is empty but reasoning exists, use reasoning as content
    let mut final_response_content = final_response_content;
    if final_response_content.is_empty() && final_reasoning_content.is_some() {
        println!("[TOOLS] Final response empty, using reasoning as content");
        final_response_content =
            plain_reasoning_text(&final_reasoning_content.clone().unwrap_or_default());
    }

    // The read gate was released early: warn that pasted documents may not
    // have been fully consulted before the answer.
    if paste_gate_released && !pending_paste_reads.is_empty() {
        final_response_content.push_str(&format!(
            "\n\n> ⚠️ {} pasted document(s) could not be fully read within the tool-call budget — this answer may be incomplete.",
            pending_paste_reads.len()
        ));
    }

    // Clean up tool result artifacts from final response before saving
    // Models sometimes include tool results in their response, but we display them separately
    if !tool_calls.is_empty() {
        final_response_content = clean_tool_result_artifacts(&final_response_content);
    }

    // TaskFlow: close the generation's plan. Abnormal endings (cancel,
    // engine error, iteration/db failure) mark in-progress steps as
    // interrupted; normal endings leave model-declared statuses untouched.
    {
        let abnormal = taskflow_abnormal_end
            || *generation_cancelled.lock().await
            || matches!(
                end_reason,
                GenerationEndReason::Error(_)
                    | GenerationEndReason::Cancelled
                    | GenerationEndReason::ContextExceeded
            );
        crate::taskflow::end_generation(conv_id, abnormal, state.db.as_ref(), Some(&window));
    }

    // Transfer generation stats from the active engine to AppState and send to frontend
    let llama_stats = {
        let engine = state.engine_guard().await;
        let stats = engine.generation_stats().lock().await.clone();
        stats
    };

    if let Some(stats) = llama_stats {
        *state.generation_stats.lock().await = Some(stats.clone());
        let ctx_size = {
            let engine = state.engine_guard().await;
            engine.get_context_length()
        };
        let _ = window.emit(
            "generation_stats",
            serde_json::json!({
                "generated_tokens": stats.generated_tokens,
                "prompt_tokens": stats.prompt_tokens,
                "context_size": ctx_size,
                "tokens_per_second": stats.tokens_per_second,
                "prompt_eval_time_ms": stats.prompt_eval_time_ms,
                "eval_time_ms": stats.eval_time_ms,
                "total_time_ms": stats.total_time_ms,
                "conversation_id": conv_id,
            }),
        );
        println!(
            "[STATS] Emitted generation stats: {} tokens, {} tok/s",
            stats.generated_tokens, stats.tokens_per_second
        );
    } else {
        println!("[STATS] No generation stats available");
    }

    // Save assistant message. Reasoning ("thinking") content is intentionally
    // NOT persisted: it is never displayed and only adds DB clutter.
    // If images were attached, prepend image context to the response.
    let mut final_content_with_images = final_response_content.clone();
    if !prepared_images.is_empty() {
        let mut image_context = String::new();
        for img in &prepared_images {
            image_context.push_str(&format!("image {} : ", img.file_name));
        }
        final_content_with_images = format!("{}{}", image_context, final_response_content);
    }
    // Persistence failure here must not fail the send: the response was
    // already streamed to the UI, and the typical cause is the
    // conversation having been deleted mid-generation (its rows are gone
    // anyway). Log loudly and return the content so the user keeps the
    // answer instead of a "Message failed" popup.
    let assistant_message_id = match state
        .db
        .as_ref()
        .add_message(conv_id, "assistant", &final_content_with_images, None)
    {
        Ok(id) => id,
        Err(e) => {
            eprintln!(
                "[DB ERROR] Failed to save final assistant message (conv {}): {}",
                conv_id, e
            );
            0
        }
    };

    // Let the frontend stamp the live bubble with its DB id so message
    // actions (rating, etc.) can target it before the next reload.
    if assistant_message_id > 0 {
        let _ = window.emit(
            "assistant_message_saved",
            serde_json::json!({
                "conversation_id": conv_id,
                "message_id": assistant_message_id,
            }),
        );
    }

    // Update tool calls with the assistant message ID
    // ONLY for single-turn (when entered_multi_turn is false)
    // In multi-turn, tool_calls are already linked to intermediate assistant messages
    if assistant_message_id > 0 && !entered_multi_turn && !tool_calls.is_empty() {
        for tool_call in &tool_calls {
            match state
                .db
                .as_ref()
                .update_tool_call_message_id(&tool_call.id, assistant_message_id)
            {
                Ok(_) => println!(
                    "[DB] Tool call {} linked to message {}",
                    tool_call.id, assistant_message_id
                ),
                Err(e) => eprintln!(
                    "[DB ERROR] Failed to link tool call {} to message {}: {}",
                    tool_call.id, assistant_message_id, e
                ),
            }
        }
    }

    Ok(crate::core::LlamaResponse {
        content: final_response_content,
    })
}

/// Maps a UI language code ("en", "fr", ...) to its English display name
/// for the system prompt. Unknown/empty codes return None (auto mode).
fn language_display_name(code: &str) -> Option<&'static str> {
    match code {
        "en" => Some("English"),
        "fr" => Some("French"),
        "es" => Some("Spanish"),
        "de" => Some("German"),
        "hi" => Some("Hindi"),
        "zh" => Some("Chinese"),
        "ja" => Some("Japanese"),
        _ => None,
    }
}
