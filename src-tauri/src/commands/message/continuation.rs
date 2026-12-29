use super::*;

pub(crate) const MAX_GENERATION_CONTINUATIONS: u32 = 128;
/// Consecutive MaxTokens continuations allowed while the model has only
/// produced reasoning and zero visible content. Without this cap a
/// thinking model can re-reason forever: each resume re-injects the
/// reasoning tail and the model thinks again until the 128-continuation
/// limit — hours of GPU time for an empty answer.
const MAX_EMPTY_CONTENT_CONTINUATIONS: u32 = 3;

/// Accumulated inference metrics across all generate_stream calls of a turn.
/// Speeds are pooled (sum tokens / sum time), never averages of averages.
#[derive(Default)]
pub(crate) struct TurnMetrics {
    pub prompt_tokens: i64,
    pub generated_tokens: i64,
    pub prompt_eval_ms: f64,
    pub eval_ms: f64,
    pub total_time_ms: f64,
    pub draft_n: i64,
    pub draft_n_accepted: i64,
    pub calls: u32,
}

pub(crate) struct ContinuousGeneration {
    pub content: String,
    pub reasoning: Option<String>,
    pub tool_calls: Vec<crate::core::StreamingToolCall>,
    pub end_reason: GenerationEndReason,
    pub episode_id: u32,
    pub last_was_reasoning: bool,
    pub metrics: TurnMetrics,
}

pub(crate) fn merge_reasoning_results(existing: Option<&str>, new: Option<&str>) -> Option<String> {
    match (existing, new) {
        (None, None) => None,
        (Some(existing), None) => Some(existing.to_string()),
        (None, Some(new)) => Some(new.to_string()),
        (Some(existing), Some(new)) => {
            let mut episodes: Vec<(String, String)> = Vec::new();
            for segment in existing.split("|||").chain(new.split("|||")) {
                if let Some((episode_id, episode_content)) = segment.split_once(':') {
                    if let Some(entry) = episodes.iter_mut().find(|(id, _)| id == episode_id) {
                        entry.1.push_str(episode_content);
                    } else {
                        episodes.push((episode_id.to_string(), episode_content.to_string()));
                    }
                }
            }
            if episodes.is_empty() {
                None
            } else {
                Some(
                    episodes
                        .into_iter()
                        .map(|(episode_id, episode_content)| {
                            format!("{}:{}", episode_id, episode_content)
                        })
                        .collect::<Vec<_>>()
                        .join("|||"),
                )
            }
        }
    }
}

pub(crate) async fn generate_continuous_response(
    engine: &crate::core::EngineGuard<'_>,
    history_messages: &mut Vec<serde_json::Value>,
    _context_length: usize,
    _reserve_for_output: usize,
    thinking_mode: bool,
    generation_cancelled: std::sync::Arc<tokio::sync::Mutex<bool>>,
    window: &tauri::Window,
    include_tools: bool,
    operation_mode: OperationMode,
    forced_tool_names: &[String],
    starting_episode_id: u32,
    starting_last_was_reasoning: bool,
    conversation_id: i64,
    db: &crate::core::Database,
) -> Result<ContinuousGeneration, String> {
    let mut content = String::new();
    let mut reasoning: Option<String> = None;
    let mut tool_calls: Vec<crate::core::StreamingToolCall> = Vec::new();
    let mut end_reason: GenerationEndReason;
    let mut episode_id = starting_episode_id;
    let mut last_was_reasoning = starting_last_was_reasoning;
    let mut continuation = false;
    let mut continuations = 0u32;
    let mut empty_content_continuations = 0u32;
    let mut context_retries = 0u32;
    let raw_reasoning = std::sync::Mutex::new(String::new());
    let mut metrics = TurnMetrics::default();

    // Workspace tools (sibling chats, shared files, workspace memory) are only
    // exposed when this conversation actually belongs to a workspace.
    let include_workspace_tools = db
        .get_conversation(conversation_id)
        .ok()
        .flatten()
        .map(|c| c.workspace_id.is_some())
        .unwrap_or(false);

    loop {
        let mut request_messages = history_messages.clone();
        if continuation {
            let mut assistant_message = serde_json::json!({ "role": "assistant" });
            let raw_reasoning_text = raw_reasoning
                .lock()
                .map(|guard| guard.clone())
                .unwrap_or_default();
            if content.is_empty() {
                assistant_message["content"] = serde_json::json!("");
                if !raw_reasoning_text.is_empty() {
                    assistant_message["reasoning_content"] = serde_json::json!(raw_reasoning_text);
                }
            } else {
                assistant_message["content"] = serde_json::json!(content);
                if !raw_reasoning_text.is_empty() {
                    assistant_message["reasoning_content"] = serde_json::json!(raw_reasoning_text);
                }
            }
            request_messages.push(assistant_message);
        }

        let result = engine
            .generate_stream(
                request_messages,
                thinking_mode,
                generation_cancelled.clone(),
                |chunk, is_thinking| {
                    if is_thinking {
                        if let Some((_, reasoning_part)) = chunk.split_once(':') {
                            if let Ok(mut guard) = raw_reasoning.lock() {
                                guard.push_str(reasoning_part);
                                // Cap the scratchpad re-injected on
                                // continuations: unbounded reasoning (seen
                                // >14k chars) wastes thousands of prompt
                                // tokens every resume. Keep the most recent
                                // tail — earlier reasoning is stale anyway.
                                const MAX_RAW_REASONING_CHARS: usize = 8_000;
                                if guard.len() > MAX_RAW_REASONING_CHARS * 4 {
                                    let count = guard.chars().count();
                                    if count > MAX_RAW_REASONING_CHARS {
                                        let skip = count - MAX_RAW_REASONING_CHARS;
                                        *guard = guard.chars().skip(skip).collect();
                                    }
                                }
                            }
                        }
                    }
                    let event_name = if is_thinking {
                        "thinking_chunk"
                    } else {
                        "message_chunk"
                    };
                    // Tag every chunk with its conversation: a zombie
                    // generation (stopped chat whose backend task is still
                    // unwinding) must never stream into another chat's UI.
                    let _ = window.emit(
                        event_name,
                        serde_json::json!({
                            "conversation_id": conversation_id,
                            "text": chunk,
                        }),
                    );
                },
                include_tools,
                operation_mode,
                forced_tool_names,
                continuation,
                episode_id,
                last_was_reasoning,
                include_workspace_tools,
                Some(window),
            )
            .await;

        match result {
            Ok((
                segment_content,
                segment_reasoning,
                segment_tool_calls,
                next_episode_id,
                next_last_was_reasoning,
                reason,
            )) => {
                context_retries = 0;
                // Snapshot per-call stats before the next iteration overwrites them
                if let Some(s) = engine.generation_stats().lock().await.clone() {
                    metrics.prompt_tokens += s.prompt_tokens as i64;
                    metrics.generated_tokens += s.generated_tokens as i64;
                    metrics.prompt_eval_ms += s.prompt_eval_time_ms;
                    metrics.eval_ms += s.eval_time_ms;
                    metrics.total_time_ms += s.total_time_ms;
                    metrics.draft_n += s.draft_n as i64;
                    metrics.draft_n_accepted += s.draft_n_accepted as i64;
                    metrics.calls += 1;
                }
                content.push_str(&segment_content);
                reasoning =
                    merge_reasoning_results(reasoning.as_deref(), segment_reasoning.as_deref());
                tool_calls.extend(segment_tool_calls);
                episode_id = next_episode_id;
                last_was_reasoning = next_last_was_reasoning;
                end_reason = reason;

                let has_reasoning = raw_reasoning
                    .lock()
                    .map(|guard| !guard.is_empty())
                    .unwrap_or(false);
                if end_reason == GenerationEndReason::MaxTokens
                    && tool_calls.is_empty()
                    && (!content.is_empty() || has_reasoning)
                    && continuations < MAX_GENERATION_CONTINUATIONS
                {
                    if content.is_empty() {
                        empty_content_continuations += 1;
                        if empty_content_continuations > MAX_EMPTY_CONTENT_CONTINUATIONS {
                            println!(
                                "[CONTINUATION] {} continuations produced reasoning but no content; stopping the spiral",
                                empty_content_continuations
                            );
                            break;
                        }
                    } else {
                        empty_content_continuations = 0;
                    }
                    continuations += 1;
                    continuation = true;
                    println!(
                        "[CONTINUATION] Resuming generation after request token limit (continuation {}, content {} chars)",
                        continuations,
                        content.len()
                    );
                    continue;
                }
                if end_reason == GenerationEndReason::MaxTokens
                    && continuations >= MAX_GENERATION_CONTINUATIONS
                {
                    println!("[CONTINUATION] Stopped after {} continuations; returning accumulated response", continuations);
                }
                break;
            }
            Err(error) => {
                let error_string = error.to_string();
                // Match context-exhaustion phrases specifically: a bare
                // "token" substring also fires on auth failures ("invalid
                // API token", "token expired") and used to trigger 8
                // pointless compaction retries before surfacing the error.
                let lower = error_string.to_lowercase();
                let context_error = lower.contains("context")
                    || lower.contains("n_ctx")
                    || lower.contains("too many tokens")
                    || lower.contains("token limit")
                    || lower.contains("exceeds")
                    || lower.contains("prompt is too long")
                    || lower.contains("maximum context");
                if context_error && context_retries < 8 {
                    context_retries += 1;
                    println!(
                        "[CONTINUATION] Compacting context and retrying generation (attempt {})",
                        context_retries
                    );
                    let context_config = ContextBudgetConfig::default();
                    if let Err(e) = manage_context_budget_async(
                        history_messages,
                        engine,
                        &context_config,
                        conversation_id,
                        db,
                        operation_mode,
                        include_tools,
                    )
                    .await
                    {
                        eprintln!(
                            "[CONTEXT] Context budget management failed during continuation: {}",
                            e
                        );
                    }
                    continue;
                }
                let has_partial = !content.is_empty()
                    || raw_reasoning
                        .lock()
                        .map(|guard| !guard.is_empty())
                        .unwrap_or(false);
                if context_error && has_partial {
                    println!("[CONTINUATION] Context exhausted after partial generation; returning accumulated response");
                    end_reason = GenerationEndReason::MaxTokens;
                    break;
                }
                return Err(error_string);
            }
        }
    }

    Ok(ContinuousGeneration {
        content,
        reasoning,
        tool_calls,
        end_reason,
        episode_id,
        last_was_reasoning,
        metrics,
    })
}

/// Persist one inference_metrics row for a completed generation turn.
/// Never fails the message flow: metric errors are logged only.
pub(crate) fn record_turn_metric(
    state: &AppState,
    conv_id: i64,
    model_name: &str,
    continuous: &ContinuousGeneration,
) {
    let m = &continuous.metrics;
    if m.calls == 0 {
        return;
    }
    let status = match continuous.end_reason {
        GenerationEndReason::Cancelled => "cancelled",
        GenerationEndReason::MaxTokens => "truncated",
        GenerationEndReason::Error(_) => "error",
        _ => "completed",
    };
    let metric = crate::core::InferenceMetric {
        model_name: model_name.to_string(),
        conversation_id: Some(conv_id),
        prompt_tokens: m.prompt_tokens as i32,
        generated_tokens: m.generated_tokens as i32,
        prompt_eval_ms: m.prompt_eval_ms,
        eval_ms: m.eval_ms,
        total_time_ms: m.total_time_ms,
        // llama-server reports no reasoning-token split: estimate from the
        // captured thinking text (~4 chars/token) so marketplace stats can
        // show an average thinking length per generation.
        reasoning_tokens: continuous
            .reasoning
            .as_ref()
            .map(|r| (r.chars().count() / 4) as i32)
            .unwrap_or(0),
        draft_n: m.draft_n as i32,
        draft_n_accepted: m.draft_n_accepted as i32,
        status: status.to_string(),
    };
    if let Err(e) = state.db.as_ref().record_inference_metric(&metric) {
        eprintln!("[METRICS] Failed to record inference metric: {}", e);
    }
}
