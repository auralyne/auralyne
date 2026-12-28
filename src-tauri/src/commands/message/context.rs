use super::*;

/// Asynchronously manage context budget using exact token counting from llama-server
/// This replaces the old manage_context_budget function with dynamic budget calculation
/// Phase 2: Uses summary generation for intelligent compaction
pub(crate) async fn manage_context_budget_async(
    messages: &mut Vec<serde_json::Value>,
    engine: &crate::core::EngineGuard<'_>,
    config: &ContextBudgetConfig,
    conversation_id: i64,
    db: &crate::core::Database,
    operation_mode: OperationMode,
    include_tools: bool,
) -> Result<(), String> {
    // Extract system prompt if present
    let system_msg = messages
        .first()
        .and_then(|m| m.get("role").and_then(|r| r.as_str()))
        .filter(|r| *r == "system")
        .map(|_| messages[0].clone());

    // Identify conversational messages (after system). The slice is only
    // cloned if compaction actually runs — cloning the whole history on
    // every send (and every tool-loop iteration) was pure waste when the
    // prompt fits the budget.
    let conversational_start = if system_msg.is_some() { 1 } else { 0 };

    // Probe the server ONCE before any token counting: llama-server
    // lazy-starts inside generate_stream, so at this point it is usually
    // still stopped. Without this gate every count_tokens_exact /
    // count_chat_input_tokens call below would fire a dead HTTP request -
    // dozens of them per compaction - and each can stall for seconds when
    // a system proxy intercepts localhost, delaying the model load.
    let server_online = engine.health_check().await.unwrap_or(false);
    if !server_online {
        println!("[CONTEXT] llama-server not running - using token estimates for context budget");
    }

    // Calculate budget
    let context_length = engine.get_context_length();
    let budget = ContextBudget::calculate(
        context_length,
        0, // system tokens already included in total
        0, // tools tokens already included in total
        0, // template tokens (approximate)
        config.clone(),
    );

    // Adaptive rule: whatever context size the user picked, the prompt sent
    // to the model must stay within 2/3 of it - the last third is reserved
    // as headroom for template overhead and generation. E.g. 12k context
    // compacts once the prompt exceeds ~8k, 24k once it exceeds ~16k.
    // The token count covers messages only, so tool definitions are added
    // here to compare against the real prompt size.
    let include_workspace_tools = db
        .get_conversation(conversation_id)
        .ok()
        .flatten()
        .map(|c| c.workspace_id.is_some())
        .unwrap_or(false);

    let adaptive_cap = context_length.saturating_mul(2) / 3;
    let tools_tokens_estimate = if include_tools {
        estimate_tools_tokens(engine, &operation_mode, include_workspace_tools)
    } else {
        0
    };

    // Fast path: this runs on EVERY agentic tool-loop iteration, and the
    // exact count tokenizes the whole history server-side. When even a
    // pessimistic estimate (3x — covers residual tokenizer variance on
    // emoji/dense scripts on top of the non-ASCII-aware estimate) fits
    // under the cap, the exact round-trip cannot change the outcome:
    // skip it entirely.
    let est_total = estimate_message_tokens(messages);
    let est_prompt = est_total + tools_tokens_estimate + 64;
    if est_total.saturating_mul(3) + tools_tokens_estimate + 64 <= adaptive_cap {
        budget.log_budget(est_total);
        println!(
            "[CONTEXT] Within adaptive budget (estimate {} <= {}), skipping exact token count",
            est_prompt, adaptive_cap
        );
        return Ok(());
    }

    // Get exact token count from llama-server. The request body is only
    // built here: json!() deep-clones the whole history, which the fast
    // path above exists precisely to avoid on most iterations.
    let total_tokens = if server_online {
        let request_body = build_token_count_request_body(messages);
        match engine.count_chat_input_tokens(&request_body).await {
            Ok(tokens) => tokens,
            Err(e) => {
                println!(
                    "[CONTEXT] WARNING: Failed to count tokens via llama-server: {}, using estimate",
                    e
                );
                // Fallback to estimate
                estimate_message_tokens(messages)
            }
        }
    } else {
        estimate_message_tokens(messages)
    };

    budget.log_budget(total_tokens);

    let counted_prompt_tokens = total_tokens + tools_tokens_estimate + 64;
    println!(
        "[CONTEXT] Adaptive cap (2/3 of {}): {} tokens (messages {}, tools+template {})",
        context_length, adaptive_cap, total_tokens, tools_tokens_estimate + 64
    );

    // Check if compaction is needed
    if counted_prompt_tokens <= adaptive_cap {
        println!("[CONTEXT] Within adaptive budget, no compaction needed");
        return Ok(());
    }

    println!(
        "[CONTEXT] Compaction needed: {} > {}",
        counted_prompt_tokens, adaptive_cap
    );

    // === Adaptive cycle-based compaction ===
    // Group the conversation into cycles (user message -> tool calls/results
    // -> final answer) and keep as many whole cycles as the real token budget
    // allows, newest first. The database always keeps the full history; only
    // the active context sent to llama-server is reduced here.
    // Clone the conversational tail only now that compaction is certain.
    let conversational: Vec<serde_json::Value> = if conversational_start < messages.len() {
        messages[conversational_start..].to_vec()
    } else {
        vec![]
    };
    let cycles = conversation_cycles::group_cycles(&conversational);
    if cycles.is_empty() {
        println!("[CONTEXT] No cycles to compact");
        return Ok(());
    }
    let cycle_count = cycles.len();

    // History budget = model context - system prompt - tool definitions
    // - output reserve - safety margin (ContextBudgetConfig).
    let context_length = engine.get_context_length();
    let system_tokens = match system_msg.as_ref() {
        Some(sys) => count_tokens_exact(engine, std::slice::from_ref(sys), server_online).await,
        None => 0,
    };
    // Same estimate as above — serializing every tool schema twice per
    // call was wasted work (this runs on every tool-loop iteration).
    let tools_tokens = tools_tokens_estimate;
    let mut history_budget = ContextBudget::calculate(
        context_length,
        system_tokens,
        tools_tokens,
        64, // chat template overhead estimate
        config.clone(),
    )
    .available_for_history;

    // Cap the kept history so that system + tools + template + history stays
    // within the adaptive 2/3 cap whenever the overhead allows it.
    let adaptive_history_cap = adaptive_cap
        .saturating_sub(system_tokens + tools_tokens + 64);
    if adaptive_history_cap < history_budget {
        println!(
            "[CONTEXT] History budget capped by adaptive rule: {} -> {}",
            history_budget, adaptive_history_cap
        );
        history_budget = adaptive_history_cap;
    }

    println!(
        "[CONTEXT] Cycle compaction: {} cycles, history budget {} tokens (system {}, tools {})",
        cycle_count, history_budget, system_tokens, tools_tokens
    );

    // Baseline representation per cycle: reasoning_content is stripped from
    // every cycle except the newest one (it is technical model output, not
    // conversation content, and is the largest token consumer in tool-heavy
    // chats). The newest cycle keeps everything for maximum fidelity.
    let mut baseline: Vec<Vec<serde_json::Value>> = Vec::with_capacity(cycle_count);
    for (i, cycle) in cycles.iter().enumerate() {
        baseline.push(if i + 1 == cycle_count {
            cycle.messages.clone()
        } else {
            conversation_cycles::reduce_cycle(&cycle.messages, 1)
        });
    }

    // Exact token cost of each cycle via the llama-server tokenizer.
    // Counted concurrently: each call is an independent HTTP round-trip
    // and a long conversation can have dozens of cycles — sequential
    // awaits added seconds of pure latency to every compaction.
    let costs = if server_online {
        futures_util::future::join_all(
            baseline
                .iter()
                .map(|msgs| count_tokens_exact(engine, msgs, true)),
        )
        .await
    } else {
        // Offline: pure CPU estimates, no point spawning tasks.
        let mut costs = Vec::with_capacity(cycle_count);
        for msgs in &baseline {
            costs.push(estimate_message_tokens(msgs));
        }
        costs
    };

    // The cycle holding the FIRST user message carries the actual request.
    // It must be mandatory like the newest cycle: on small contexts the
    // tool-schema + system-prompt overhead can drive history_budget to 0,
    // and without this every non-mandatory cycle is dropped - the model
    // then loses the task mid-agent-loop and repeats exploration it
    // already performed. Synthetic "[Context note]"/"[system]" user
    // messages injected by compaction itself do not count as the request.
    let first_user_pos = conversational.iter().position(|m| {
        if m.get("role").and_then(|r| r.as_str()) != Some("user") {
            return false;
        }
        let content = m.get("content").and_then(|c| c.as_str()).unwrap_or("");
        !(content.starts_with("[Context note") || content.starts_with("[system]"))
    });
    let first_user_cycle = first_user_pos.and_then(|pos| {
        let mut acc = 0usize;
        cycles.iter().position(|c| {
            let in_cycle = pos >= acc && pos < acc + c.messages.len();
            acc += c.messages.len();
            in_cycle
        })
    });

    // Greedy newest->oldest selection with lazy reductions for cycles that do
    // not fit whole. Mandatory cycles (the newest one, the one holding the
    // original request, and any incomplete cycle with pending tool calls)
    // are always kept, in their most reduced form if necessary.
    const MAX_REDUCTION_ATTEMPTS: usize = 40;
    let mut kept: Vec<(usize, Vec<serde_json::Value>, usize)> = Vec::new();
    let mut dropped_messages: Vec<serde_json::Value> = Vec::new();
    let mut used_tokens = 0usize;
    let mut reduction_attempts = 0usize;

    for i in (0..cycle_count).rev() {
        let mandatory =
            i + 1 == cycle_count || !cycles[i].complete || Some(i) == first_user_cycle;
        let mut chosen: Option<(Vec<serde_json::Value>, usize)> = None;

        if used_tokens.saturating_add(costs[i]) <= history_budget {
            chosen = Some((baseline[i].clone(), costs[i]));
        } else if !mandatory && used_tokens >= history_budget {
            // Budget exhausted: no reduced variant can fit either.
        } else {
            // Try progressively stronger reductions with exact recounts.
            // Old cycles already had reasoning stripped (level 1), so they
            // start at level 2; the newest cycle starts at level 1.
            let start_level = if i + 1 == cycle_count { 1 } else { 2 };
            let mut last_candidate: Option<(Vec<serde_json::Value>, usize)> = None;
            for level in start_level..=10u8 {
                if reduction_attempts >= MAX_REDUCTION_ATTEMPTS {
                    break;
                }
                reduction_attempts += 1;
                let candidate = conversation_cycles::reduce_cycle(&cycles[i].messages, level);
                let candidate_tokens =
                    count_tokens_exact(engine, &candidate, server_online).await;
                if used_tokens.saturating_add(candidate_tokens) <= history_budget {
                    chosen = Some((candidate, candidate_tokens));
                    break;
                }
                last_candidate = Some((candidate, candidate_tokens));
            }
            if chosen.is_none() && mandatory {
                if let Some((candidate, candidate_tokens)) = last_candidate {
                    println!(
                        "[CONTEXT] Mandatory cycle {} kept in reduced form beyond budget: {} tokens",
                        i, candidate_tokens
                    );
                    chosen = Some((candidate, candidate_tokens));
                }
            }
        }

        match chosen {
            Some((msgs, tokens)) => {
                used_tokens += tokens;
                kept.push((i, msgs, tokens));
            }
            None => {
                dropped_messages.extend(cycles[i].messages.iter().cloned());
                println!(
                    "[CONTEXT] Cycle {} dropped from active context ({} tokens)",
                    i, costs[i]
                );
            }
        }
    }

    // Restore chronological order (cycles were visited newest first).
    dropped_messages.reverse();
    kept.sort_by_key(|(i, _, _)| *i);
    let mut kept_messages: Vec<serde_json::Value> = Vec::new();
    for (_, msgs, _) in &kept {
        kept_messages.extend(msgs.iter().cloned());
    }

    // Build the new message list: system + optional summary of the dropped
    // cycles + kept cycles in chronological order.
    let mut new_messages = Vec::new();
    if let Some(ref sys) = system_msg {
        new_messages.push(sys.clone());
    }

    if !dropped_messages.is_empty() {
        let existing_summary = match db.get_latest_summary(conversation_id) {
            Ok(summary) => summary,
            Err(e) => {
                println!("[CONTEXT] WARNING: Failed to get existing summary: {}", e);
                None
            }
        };
        let message_range = extract_message_range(&dropped_messages).unwrap_or_else(|_| {
            conversation_summary::MessageRange {
                start_id: 0,
                end_id: dropped_messages.len() as i64 - 1,
                message_count: dropped_messages.len(),
            }
        });
        let summary = conversation_summary::generate_summary_automatically(
            &dropped_messages,
            existing_summary.as_ref(),
            message_range.clone(),
        );
        if conversation_summary::validate_summary(&summary).is_ok() {
            match db.save_summary(
                conversation_id,
                &summary,
                &message_range,
                estimate_message_tokens(&dropped_messages),
            ) {
                Ok(summary_id) => {
                    println!(
                        "[CONTEXT] Summary of {} dropped messages saved (ID {})",
                        dropped_messages.len(),
                        summary_id
                    );
                    new_messages.push(serde_json::json!({
                        "role": "system",
                        "content": format!(
                            "CONVERSATION SUMMARY (earlier context, compacted):\n{}\n\nIMPORTANT: The messages below are the most recent exchanges. Older history was compacted into this summary and remains available in the conversation record.",
                            summary.format_for_prompt()
                        )
                    }));
                }
                Err(e) => {
                    println!("[CONTEXT] WARNING: Failed to save summary: {}", e);
                }
            }
        } else {
            println!("[CONTEXT] Summary of dropped cycles was empty; continuing without it");
        }
    }

    new_messages.extend(kept_messages);

    // Validate tool coherence of the final selection.
    if let Err(e) = message_grouping::validate_tool_coherence(&new_messages) {
        println!(
            "[CONTEXT] WARNING: Cycle compaction produced invalid history ({}), using legacy fallback",
            e
        );
        return fallback_compaction(messages, &conversational, system_msg);
    }

    println!(
        "[CONTEXT] Cycle compaction: kept {}/{} cycles, {} messages (estimated {} tokens)",
        kept.len(),
        cycle_count,
        new_messages.len(),
        estimate_message_tokens(&new_messages)
    );

    *messages = new_messages;

    Ok(())
}

/// Fallback compaction when summary generation fails
/// Uses simple turn-based compaction without summary
pub(crate) fn fallback_compaction(
    messages: &mut Vec<serde_json::Value>,
    conversational: &[serde_json::Value],
    system_msg: Option<serde_json::Value>,
) -> Result<(), String> {
    println!("[CONTEXT] Using fallback compaction (no summary)");

    // Try progressively smaller recent windows. A broken tail (e.g. an
    // unanswered tool call) must never force us to resend the entire
    // over-budget history.
    for keep_turns in [3usize, 2, 1] {
        let split_result =
            message_grouping::split_recent_old_turns(conversational, keep_turns);
        if split_result.recent_messages.is_empty() {
            continue;
        }

        let mut new_messages = Vec::new();
        if let Some(sys) = &system_msg {
            new_messages.push(sys.clone());
        }
        new_messages.extend(split_result.recent_messages.iter().cloned());

        if let Err(e) = message_grouping::validate_tool_coherence(&new_messages) {
            println!(
                "[CONTEXT] WARNING: Tool coherence validation failed in fallback (keep {} turns): {}",
                keep_turns, e
            );
            continue;
        }

        println!(
            "[CONTEXT] After fallback compaction: {} messages (estimated {} tokens)",
            new_messages.len(),
            estimate_message_tokens(&new_messages)
        );
        *messages = new_messages;
        return Ok(());
    }

    // Last resort: keep only the system prompt and the final user message.
    // Always tool-coherent and bounded, so the request can never exceed the
    // context budget because of an invalid history tail.
    println!("[CONTEXT] CRITICAL: Fallback reduced history to last user message");
    let mut new_messages = Vec::new();
    if let Some(sys) = system_msg {
        new_messages.push(sys);
    }
    // Prefer the last REAL user message: during an agentic tool loop the
    // tail user messages are synthetic "[system]"/"[Context note]"
    // injections, and keeping one of those would erase the actual request.
    let is_synthetic_user = |m: &serde_json::Value| {
        m.get("role").and_then(|r| r.as_str()) == Some("user")
            && m.get("content")
                .and_then(|c| c.as_str())
                .map(|s| s.starts_with("[Context note") || s.starts_with("[system]"))
                .unwrap_or(false)
    };
    let last_user = conversational
        .iter()
        .rev()
        .find(|m| {
            m.get("role").and_then(|r| r.as_str()) == Some("user") && !is_synthetic_user(m)
        })
        .or_else(|| {
            conversational
                .iter()
                .rev()
                .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
        });
    if let Some(last_user) = last_user {
        new_messages.push(last_user.clone());
    }
    *messages = new_messages;

    Ok(())
}

/// Extract message range from messages (using index as proxy for ID)
pub(crate) fn extract_message_range(
    messages: &[serde_json::Value],
) -> Result<conversation_summary::MessageRange, String> {
    if messages.is_empty() {
        return Err("Cannot extract range from empty messages".to_string());
    }

    // Use message index as proxy for ID (we don't have direct access to DB IDs here)
    // In a real implementation, we'd pass the actual message IDs
    let start_id = 0;
    let end_id = messages.len() as i64 - 1;
    let message_count = messages.len();

    Ok(conversation_summary::MessageRange {
        start_id,
        end_id,
        message_count,
    })
}

/// Truncate large tool results to stay within context budget
pub(crate) fn truncate_tool_result(result: &str, max_tokens: usize) -> String {
    let estimated_tokens = estimate_tokens(result);
    if estimated_tokens <= max_tokens {
        return result.to_string();
    }

    // Calculate approximate character limit
    let max_chars = max_tokens * 4;
    let truncated = &result[..result
        .char_indices()
        .take(max_chars.saturating_sub(200))
        .last()
        .map(|(i, _)| i)
        .unwrap_or(0)];

    format!(
        "{}\n\n[TRUNCATED - Original result was {} tokens, showing first {} tokens]",
        truncated,
        estimated_tokens,
        estimate_tokens(truncated)
    )
}

/// Reasoning is streamed internally as "EPISODE_<n>:<text>|||EPISODE_<m>:…"
/// for the live thinking preview. That framing is a UI detail and must
/// never reach the model: injected into `reasoning_content` it teaches
/// reasoning models to keep emitting literal "EPISODE_N:" markers inside
/// their own thinking (observed as EPISODE_7:EPISODE_8:… spam).
/// Strip the framing and return the plain reasoning text.
pub(crate) fn plain_reasoning_text(reasoning: &str) -> String {
    if !reasoning.contains("EPISODE_") {
        return reasoning.to_string();
    }
    let mut out = String::with_capacity(reasoning.len());
    for (i, segment) in reasoning.split("|||").enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let segment = segment.trim_start();
        let stripped = segment
            .strip_prefix("EPISODE_")
            .and_then(|rest| rest.split_once(':'))
            .map(|(_, content)| content);
        out.push_str(stripped.unwrap_or(segment));
    }
    out
}

pub(crate) fn web_tool_result_is_usable(tool_name: &str, result: &str) -> bool {
    if result.starts_with("Error") {
        return false;
    }
    let parsed = match serde_json::from_str::<serde_json::Value>(result) {
        Ok(value) => value,
        Err(_) => return false,
    };
    match tool_name {
        "open_webpage" => parsed
            .as_array()
            .map(|pages| {
                pages.iter().any(|page| {
                    page.get("usable_chars")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0)
                        >= AUTO_OPEN_MIN_USABLE_CHARS as u64
                        && page
                            .get("extraction_status")
                            .and_then(|value| value.as_str())
                            != Some("empty")
                })
            })
            .unwrap_or(false),
        _ => false,
    }
}

/// Compact a turn by truncating oversized tool results, keeping the head and
/// the tail of each result (edit confirmations and backup notices live at the
/// end). Used as a fallback when a whole turn does not fit the context budget,
/// so the model keeps memory of what was done instead of losing the turn.
#[allow(dead_code)]
pub(crate) fn compact_turn_tool_results(
    turn: &[serde_json::Value],
    max_chars: usize,
) -> Vec<serde_json::Value> {
    const MARKER: &str = "\n[... tool result truncated to fit context ...]\n";
    turn.iter()
        .map(|msg| {
            let mut m = msg.clone();
            if m.get("role").and_then(|r| r.as_str()) != Some("tool") {
                return m;
            }
            let content = match m.get("content").and_then(|c| c.as_str()) {
                Some(c) => c.to_string(),
                None => return m,
            };
            if content.len() <= max_chars {
                return m;
            }
            let budget = max_chars.saturating_sub(MARKER.len()).max(64);
            let head = budget * 3 / 5;
            let tail = budget - head;
            let head_end = content
                .char_indices()
                .take(head)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            let tail_start = content
                .char_indices()
                .rev()
                .take(tail)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(content.len());
            if tail_start <= head_end {
                return m;
            }
            m["content"] = serde_json::Value::String(format!(
                "{}{}{}",
                &content[..head_end],
                MARKER,
                &content[tail_start..]
            ));
            m
        })
        .collect()
}

/// Manage context budget by keeping coherent message groups
/// Uses a simple turn-based approach: [user, assistant, tool*, user, assistant, tool*, ...]
/// Never splits assistant from its tool results
#[allow(dead_code)]
pub(crate) fn manage_context_budget(
    messages: &mut Vec<serde_json::Value>,
    max_context: usize,
    reserve_for_output: usize,
) {
    let available = max_context.saturating_sub(reserve_for_output);
    let current_tokens = estimate_message_tokens(messages);

    if current_tokens <= available {
        return; // Within budget
    }

    println!(
        "[CONTEXT] Budget exceeded: {} > {}, trimming by turns",
        current_tokens, available
    );

    // Extract system prompt if present
    let system_msg = messages
        .first()
        .and_then(|m| m.get("role").and_then(|r| r.as_str()))
        .filter(|r| *r == "system")
        .map(|_| messages[0].clone());

    // Identify conversational messages (after system)
    let conversational_start = if system_msg.is_some() { 1 } else { 0 };
    let conversational: Vec<serde_json::Value> = if conversational_start < messages.len() {
        messages[conversational_start..].to_vec()
    } else {
        vec![]
    };

    // Group into turns: each turn starts with user, includes assistant + tools until next user
    let mut turns: Vec<Vec<serde_json::Value>> = Vec::new();
    let mut current_turn: Vec<serde_json::Value> = Vec::new();

    for msg in conversational {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");

        if role == "user" {
            if !current_turn.is_empty() {
                turns.push(current_turn);
            }
            current_turn = vec![msg];
        } else {
            current_turn.push(msg);
        }
    }

    // Add the last (possibly incomplete) turn
    if !current_turn.is_empty() {
        turns.push(current_turn);
    }

    // Always keep the last turn (current user message + response)
    if turns.is_empty() {
        return;
    }

    let last_turn = turns.pop().unwrap();
    let last_turn_tokens = estimate_message_tokens(&last_turn);

    // Build result starting with system prompt
    let mut result: Vec<serde_json::Value> = Vec::new();
    let mut kept_tokens = 0;

    if let Some(sys) = system_msg {
        let sys_tokens = estimate_message_tokens(&[sys.clone()]);
        if kept_tokens + sys_tokens <= available {
            result.push(sys);
            kept_tokens += sys_tokens;
        } else {
            println!("[CONTEXT] WARNING: System prompt alone exceeds budget");
        }
    }

    // Keep recent turns (up to last 9) from newest to oldest
    let max_turns = 9;
    let kept_turns: Vec<Vec<serde_json::Value>> = turns.into_iter().rev().take(max_turns).collect();

    for turn in kept_turns.into_iter().rev() {
        let turn_tokens = estimate_message_tokens(&turn);
        if kept_tokens + turn_tokens + last_turn_tokens <= available {
            result.extend(turn);
            kept_tokens += turn_tokens;
        } else {
            // The turn does not fit whole. Instead of dropping it (which makes
            // the model forget everything that was done in it - file edits,
            // tool results, etc.), keep a compacted version where large tool
            // results are truncated head+tail. The turn structure and the
            // tool call pairing stay intact.
            // Try two compaction levels: moderate then aggressive.
            let mut kept_compacted = false;
            for max_chars in [1500usize, 500usize] {
                let compacted = compact_turn_tool_results(&turn, max_chars);
                let compacted_tokens = estimate_message_tokens(&compacted);
                if compacted_tokens < turn_tokens
                    && kept_tokens + compacted_tokens + last_turn_tokens <= available
                {
                    println!(
                        "[CONTEXT] Keeping compacted turn ({} -> {} tokens, tool results <= {} chars)",
                        turn_tokens, compacted_tokens, max_chars
                    );
                    result.extend(compacted);
                    kept_tokens += compacted_tokens;
                    kept_compacted = true;
                    break;
                }
            }
            if !kept_compacted {
                println!(
                    "[CONTEXT] Skipping turn to stay within budget ({} tokens)",
                    turn_tokens
                );
            }
        }
    }

    // Add last turn (current) - ALWAYS keep the user message even if we need to trim
    // If the turn doesn't fit, try to keep just the user message
    if kept_tokens + last_turn_tokens <= available {
        result.extend(last_turn);
    } else {
        println!("[CONTEXT] WARNING: Current turn exceeds budget ({} tokens), attempting to keep user message only", last_turn_tokens);

        // Try to keep just the user message from the last turn
        if let Some(user_msg) = last_turn.first() {
            let user_role = user_msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
            if user_role == "user" {
                let user_tokens = estimate_message_tokens(&[user_msg.clone()]);
                if kept_tokens + user_tokens <= available {
                    result.push(user_msg.clone());
                    println!("[CONTEXT] Kept user message only ({} tokens)", user_tokens);
                } else {
                    println!(
                        "[CONTEXT] CRITICAL: Even user message alone exceeds budget ({} tokens)",
                        user_tokens
                    );
                    // Keep it anyway - better to exceed budget than have no user message
                    result.push(user_msg.clone());
                }
            }
        }
    }

    *messages = result;
    println!(
        "[CONTEXT] Trimmed to {} messages, {} tokens",
        messages.len(),
        estimate_message_tokens(messages)
    );
}

/// Validate conversation history for tool call coherence
/// Returns an error if the history violates llama.cpp Jinja template requirements
pub(crate) fn validate_history_coherence(messages: &[serde_json::Value]) -> Result<(), String> {
    let mut last_assistant_tool_calls: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    for (i, msg) in messages.iter().enumerate() {
        let role = msg
            .get("role")
            .and_then(|r| r.as_str())
            .ok_or_else(|| format!("Message {} missing role", i))?;

        match role {
            "assistant" => {
                // Collect tool call IDs from this assistant message
                if let Some(tool_calls) = msg.get("tool_calls").and_then(|tc| tc.as_array()) {
                    last_assistant_tool_calls.clear();
                    for tc in tool_calls {
                        if let Some(id) = tc.get("id").and_then(|id| id.as_str()) {
                            last_assistant_tool_calls.insert(id.to_string());
                        }
                    }
                } else {
                    // Assistant without tool calls - clear pending IDs
                    last_assistant_tool_calls.clear();
                }
            }
            "tool" => {
                // Tool message must have a tool_call_id that matches the last assistant
                let tool_call_id = msg
                    .get("tool_call_id")
                    .and_then(|id| id.as_str())
                    .ok_or_else(|| format!("Tool message {} missing tool_call_id", i))?;

                if !last_assistant_tool_calls.contains(tool_call_id) {
                    return Err(format!(
                        "Tool message {} has tool_call_id '{}' but no matching assistant tool_call (pending: {:?})",
                        i, tool_call_id, last_assistant_tool_calls
                    ));
                }

                // Remove the ID as it's been matched
                last_assistant_tool_calls.remove(tool_call_id);
            }
            _ => {
                // User or system messages - clear pending tool call IDs
                last_assistant_tool_calls.clear();
            }
        }
    }

    // Check for unmatched tool calls (assistant announced tool but no tool result)
    if !last_assistant_tool_calls.is_empty() {
        println!(
            "[VALIDATION] Warning: Unmatched tool_call IDs at end of history: {:?}",
            last_assistant_tool_calls
        );
    }

    Ok(())
}

/// Calculation disclaimer - ALWAYS included in the system prompt (both modes,
/// with or without project). You perform calculations yourself, so the model
/// must warn the user that results can be wrong.
pub(crate) fn build_calc_instructions() -> &'static str {
    r#"

**Calculations:**
- You perform calculations yourself - there is no calculator tool.
- Whenever you present a calculation or a numeric result, remind the user that you can make mistakes and that it is better to verify important calculations (for example on the internet or with a calculator).
- Write mathematical formulas in LaTeX: inline $...$ and display \[...\]. They are rendered by the interface."#
}

/// Web citation rules - ALWAYS included in the system prompt (both modes,
/// with or without project). When the assistant uses internet_search or
/// open_webpage, it must cite the pages it actually read with descriptive
/// markdown links so the user can verify them in their browser.
pub(crate) fn build_web_instructions() -> &'static str {
    r#"

**WEB RESEARCH & SOURCES:**
- When you use internet_search or open_webpage, cite the sources you actually read in your final answer.
- Every claim based on web content must be backed by a markdown link to its source: [Descriptive source name](https://example.com/page). The link text must identify the source (site name, article title or domain) - NEVER use bare words like "link", "source" or "here".
- Only cite pages you actually opened and read (listed in the tool results). NEVER invent or guess URLs.
- Prefer citing inline, right after the claim it supports. You may also end your answer with a short "Sources:" list using the same descriptive links.
- If a page could not be read (extraction failed or empty), say so instead of citing it."#
}

/// When llama-server is stopped, the first generation cold-starts the model
/// (can take tens of seconds). Emit an event so the frontend can show a
/// "loading model" status inside the chat instead of a silent wait.
pub(crate) async fn notify_model_loading(
    engine: &crate::core::EngineGuard<'_>,
    window: &tauri::Window,
) {
    // Must use the authenticated probe, not health_check(): a stale
    // llama-server from a previous run answers /health without auth, but
    // ensure_server_running() will still kill and respawn it. In API mode
    // a configured provider counts as "running" — no loading state.
    if engine.compatible_server_running().await {
        return;
    }
    let _ = window.emit("model_loading", ());
}

/// File-content tools leave before/after snapshots in `file_operations`.
/// Fetch the newest completed op for this file+conversation and turn the
/// snapshots into a compact line-diff JSON for the UI badges/detail view.
/// Returns None for non-file tools, missing args, or when no snapshot exists.
pub(crate) fn tool_call_diff_json(
    conv_id: i64,
    tool_name: &str,
    args: Option<&serde_json::Value>,
) -> Option<String> {
    const DIFF_TOOLS: &[&str] = &[
        "write_file",
        "edit_file",
        "apply_patch",
        "restore_file_version",
    ];
    if !DIFF_TOOLS.contains(&tool_name) {
        return None;
    }
    let args = args?;
    let rel = args
        .get("relative_path")
        .or_else(|| args.get("file_path"))
        .and_then(|v| v.as_str())?;
    let rel_norm = rel.replace('\\', "/");

    let safety = crate::file_safety::FileSafety::global();
    let guard = safety.lock().unwrap_or_else(|e| e.into_inner());
    // Newest first: the first match is the operation that just ran.
    let ops = guard.list_operations(None, Some(conv_id), 200).ok()?;
    let op = ops.into_iter().find(|o| {
        o.status == "completed"
            && o.tool_name == tool_name
            && o.rel_path.replace('\\', "/") == rel_norm
    })?;

    // Snapshots are full file copies — reading them unbounded meant a
    // write_file on a huge file pulled ~2x its size into memory just to
    // build a UI diff badge. Past the cap we skip the badge entirely:
    // diffing against an absent side would render a misleading
    // "everything added/removed" preview.
    const SNAPSHOT_CAP: u64 = 4 * 1024 * 1024;
    let snap_too_big = |p: &Option<String>| -> bool {
        p.as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|m| m.len() > SNAPSHOT_CAP)
            .unwrap_or(false)
    };
    if snap_too_big(&op.before_path) || snap_too_big(&op.after_path) {
        return None;
    }
    let read_snap = |p: &Option<String>| -> Option<String> {
        let path = p.as_ref()?;
        let bytes = std::fs::read(path).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let before = read_snap(&op.before_path);
    // The live-file fallback only feeds the "after" side; skip it when
    // the file is huge rather than pulling it into memory (a brand-new
    // file still gets its all-added diff when it fits the cap).
    let after = read_snap(&op.after_path).or_else(|| {
        std::fs::metadata(&op.abs_path)
            .ok()
            .filter(|m| m.len() <= SNAPSHOT_CAP)
            .and_then(|_| std::fs::read(&op.abs_path).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    });

    crate::file_safety::diff_lines_json(before.as_deref(), after.as_deref())
}

/// Argument keys that carry a project-relative file path the model may have
/// guessed wrong (read_file, edit_file, write_file, apply_patch, ...).
const PATH_ARG_KEYS: &[&str] = &["relative_path", "path", "file_path", "filename"];

/// Extract the first path-like argument from a tool call, if any.
pub(crate) fn path_arg_from(args: Option<&serde_json::Value>) -> Option<String> {
    let args = args?;
    PATH_ARG_KEYS
        .iter()
        .find_map(|k| args.get(*k).and_then(|v| v.as_str()))
        .map(|s| s.to_string())
}

/// True when a tool error looks like a wrong/guessed path rather than a
/// permission or IO failure — the case where "did you mean" helps.
pub(crate) fn is_missing_path_error(result: &str) -> bool {
    let r = result.to_lowercase();
    r.contains("not found")
        || r.contains("does not exist")
        || r.contains("no such file")
        || r.contains("escapes project root")
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Suggest up to 3 project files closest to a path the model got wrong
/// (e.g. "README.text" -> "README.txt"). Scored on the file name first —
/// case-insensitive equality and small edit distance — which is where
/// hallucinated extensions/case actually differ. Empty when the project or
/// its index cannot be resolved.
pub(crate) fn closest_path_suggestions(
    db: &crate::core::Database,
    conv_id: i64,
    bad_path: &str,
    project_arg: Option<&str>,
) -> Vec<String> {
    let project = match crate::edit_engine::resolve_project(db, conv_id, project_arg) {
        Ok(p) => p,
        Err(_) => return Vec::new(),
    };
    let files = match db.get_project_files(project.id) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    if files.is_empty() {
        return Vec::new();
    }

    let bad_norm = bad_path.replace('\\', "/");
    let bad_base = bad_norm
        .rsplit('/')
        .next()
        .unwrap_or(bad_norm.as_str())
        .to_lowercase();
    if bad_base.is_empty() {
        return Vec::new();
    }
    // Generous threshold: typos are usually 1-3 chars off; beyond that the
    // suggestion is noise rather than help.
    let max_dist = (bad_base.len() / 3).max(2);

    let mut scored: Vec<(usize, String)> = files
        .iter()
        .filter_map(|f| {
            let p = f.relative_path.replace('\\', "/");
            let base = p.rsplit('/').next().unwrap_or(p.as_str()).to_lowercase();
            if base.is_empty() {
                return None;
            }
            let d = levenshtein(&bad_base, &base);
            if d <= max_dist {
                Some((d, p))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored.dedup_by(|a, b| a.1 == b.1);
    scored.truncate(3);
    scored.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::plain_reasoning_text;

    #[test]
    fn plain_reasoning_strips_episode_framing() {
        assert_eq!(
            plain_reasoning_text("EPISODE_1:first thoughts|||EPISODE_2:second thoughts"),
            "first thoughts\nsecond thoughts"
        );
    }

    #[test]
    fn plain_reasoning_passes_plain_text_through() {
        assert_eq!(plain_reasoning_text("just thinking"), "just thinking");
        assert_eq!(plain_reasoning_text("a ||| b"), "a ||| b");
    }

    #[test]
    fn plain_reasoning_handles_colons_in_content() {
        assert_eq!(
            plain_reasoning_text("EPISODE_12:note: ratio 3:2 here"),
            "note: ratio 3:2 here"
        );
    }
}
