use super::*;

impl LlamaClient {
    pub async fn generate_stream(
        &self,
        messages: Vec<serde_json::Value>,
        enable_thinking: bool,
        generation_cancelled: Arc<TokioMutex<bool>>,
        callback: impl Fn(String, bool),
        include_tools: bool,
        operation_mode: OperationMode,
        forced_tool_names: &[String],
        continuation: bool,
        starting_episode_id: u32,
        starting_last_was_reasoning: bool,
        include_workspace_tools: bool,
        window: Option<&tauri::Window>,
    ) -> Result<(
        String,
        Option<String>,
        Vec<StreamingToolCall>,
        u32,
        bool,
        GenerationEndReason,
    )> {
        println!("[LLAMA] generate_stream enter (holding engine lock)");
        let _in_flight = self.begin_inference();
        // Ensure server is running before generating
        self.ensure_server_running().await?;

        // Server is up: prompt evaluation is inference, not loading. Tell the
        // UI so "Loading model" does not stay stuck during prefill.
        if let Some(w) = window {
            let _ = w.emit("model_ready", ());
        }

        // Check model capabilities and determine if thinking should be enabled
        // Only disable if template explicitly does NOT support enable_thinking
        let actual_enable_thinking = if enable_thinking {
            // Use server capabilities to check thinking support
            let thinking_capable = if let Ok(Some(caps)) = self.get_server_capabilities().await {
                // If template supports enable_thinking, allow it
                // Only disable if explicitly Unsupported and template does NOT have enable_thinking
                let is_unsupported = caps.thinking.status == CapabilityStatus::Unsupported;
                let template_reason = caps.thinking.reason.to_lowercase();
                let template_lacks_enable_thinking =
                    template_reason.contains("does not contain enable_thinking");

                if is_unsupported && template_lacks_enable_thinking {
                    println!(
                        "[Thinking] Template does not support enable_thinking, disabling thinking"
                    );
                    false
                } else {
                    println!("[Thinking] Template supports enable_thinking or status is {}, allowing thinking", 
                             if is_unsupported { "Unsupported but template might still work" } else { "Supported/Unknown" });
                    true
                }
            } else {
                // If we can't check capabilities, allow thinking (let llama.cpp handle it)
                println!("[Thinking] Unable to check capabilities, allowing thinking (let llama.cpp handle it)");
                true
            };

            thinking_capable
        } else {
            false
        };

        println!(
            "[Thinking] Requested mode: {}",
            if enable_thinking { "ON" } else { "OFF" }
        );
        println!(
            "[Thinking] Actual mode sent to llama.cpp: {}",
            if actual_enable_thinking { "ON" } else { "OFF" }
        );
        println!("[Thinking] Model: {}", self.model_path.display());
        println!(
            "[Thinking] Thinking parameter sent to llama.cpp: {}",
            actual_enable_thinking
        );
        println!("[Thinking] Chat template: default (llama.cpp auto-detect)");
        println!("[Thinking] Messages count: {}", messages.len());

        // Last user message text, used to rank tools by relevance below.
        // Computed before `messages` is moved into request_body.
        let last_user_text = messages
            .iter()
            .rev()
            .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
            .and_then(|m| m.get("content"))
            .map(|c| match c {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => String::new(),
            })
            .unwrap_or_default();

        // Build request
        println!("[REQUEST] Current params from self.params:");
        println!("[REQUEST]   temperature: {}", self.params.temperature);
        println!("[REQUEST]   top_p: {}", self.params.top_p);
        println!("[REQUEST]   top_k: {}", self.params.top_k);
        println!("[REQUEST]   min_p: {}", self.params.min_p);
        println!("[REQUEST]   repeat_penalty: {}", self.params.repeat_penalty);

        let mut request_body = serde_json::json!({
            "messages": messages,
            "stream": true,
            "temperature": self.params.temperature,
            "top_p": self.params.top_p,
            "top_k": self.params.top_k,
            "min_p": self.params.min_p,
            "presence_penalty": self.params.presence_penalty,
            "repeat_penalty": self.params.repeat_penalty,
            "repeat_last_n": self.params.repeat_last_n,
            "frequency_penalty": self.params.advanced.frequency_penalty,
            "seed": self.params.seed,
            "timings_per_token": true
        });

        // Advanced samplers (per-model settings, llama.cpp defaults when
        // untouched). DRY penalizes repeated n-grams — repeat_penalty stays
        // at user setting; DRY catches exact-repetition loops without
        // degrading normal output the way a global repeat_penalty would.
        let adv = &self.params.advanced;
        request_body["typical_p"] = serde_json::json!(adv.typical_p);
        request_body["top_n_sigma"] = serde_json::json!(adv.top_n_sigma);
        request_body["xtc_probability"] = serde_json::json!(adv.xtc_probability);
        request_body["xtc_threshold"] = serde_json::json!(adv.xtc_threshold);
        request_body["dynatemp_range"] = serde_json::json!(adv.dynatemp_range);
        request_body["dynatemp_exponent"] = serde_json::json!(adv.dynatemp_exponent);
        request_body["mirostat"] = serde_json::json!(adv.mirostat);
        request_body["mirostat_tau"] = serde_json::json!(adv.mirostat_tau);
        request_body["mirostat_eta"] = serde_json::json!(adv.mirostat_eta);
        request_body["dry_multiplier"] = serde_json::json!(adv.dry_multiplier);
        request_body["dry_base"] = serde_json::json!(adv.dry_base);
        request_body["dry_allowed_length"] = serde_json::json!(adv.dry_allowed_length);
        request_body["dry_penalty_last_n"] = serde_json::json!(adv.dry_penalty_last_n);
        if adv.ignore_eos {
            request_body["ignore_eos"] = serde_json::json!(true);
        }
        if let Some(ref breakers) = adv.dry_sequence_breakers {
            let list: Vec<String> = if breakers.trim_start().starts_with('[') {
                serde_json::from_str::<Vec<String>>(breakers)
                    .unwrap_or_else(|_| vec![breakers.clone()])
            } else {
                breakers
                    .split(|c| c == ',' || c == '\n')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            };
            if !list.is_empty() {
                request_body["dry_sequence_breakers"] = serde_json::json!(list);
            }
        }

        // max_tokens is set AFTER the context preflight below: it is capped
        // to the headroom actually left in n_ctx (and to the user's own
        // setting when one is configured), so a tool call can never be cut
        // mid-JSON by the context wall.

        // Add chat_template_kwargs for llama.cpp to control thinking mode
        // llama.cpp supports enable_thinking via chat_template_kwargs for Qwen3 and other reasoning models
        let mut template_kwargs = serde_json::json!({
            "enable_thinking": actual_enable_thinking
        });
        // gpt-oss harmony templates ignore enable_thinking and always emit an
        // analysis channel; reasoning_effort is their only knob. "low" keeps a
        // minimal reasoning pass instead of the default "medium". Other model
        // families must NOT receive it: e.g. the Qwen4 chat template raises a
        // Jinja exception on enable_thinking=false + reasoning_effort=low.
        // Reasoning effort is template-driven. Two families exist:
        //  - enable_thinking templates (Qwen4): reasoning_effort accepts
        //    xhigh/high/low/off and REJECTS any non-'off' value combined
        //    with enable_thinking=false. When thinking is off the kwarg
        //    must simply be omitted — the template resolves effort='off'.
        //  - free-form templates (gpt-oss harmony): reasoning_effort is a
        //    channel knob (low/medium/high) with no enable_thinking
        //    switch; thinking OFF keeps the channel minimal at "low".
        let tpl_thinking = self.chat_template_thinking();
        if tpl_thinking.mentions_reasoning_effort {
            if enable_thinking {
                let sel = self.params.reasoning_effort.as_str();
                // "" / "auto" = standard: omit the kwarg so the template
                // applies its own default effort.
                if !sel.is_empty() && sel != "auto" {
                    let effort = if tpl_thinking.effort_levels.iter().any(|l| l == sel) {
                        sel.to_string()
                    } else if tpl_thinking.has_enable_thinking {
                        "high".to_string() // Qwen4 template default
                    } else {
                        "low".to_string() // gpt-oss: preserve previous minimal default
                    };
                    template_kwargs["reasoning_effort"] = serde_json::json!(effort);
                }
            } else if !tpl_thinking.has_enable_thinking {
                // Effort-only template (gpt-oss harmony): the effort picker
                // is the user's only knob — honor an explicit selection
                // instead of forcing "low". "auto"/unset keeps the minimal
                // default.
                let sel = self.params.reasoning_effort.as_str();
                if !sel.is_empty() && sel != "auto" {
                    let effort = if tpl_thinking.effort_levels.iter().any(|l| l == sel) {
                        sel.to_string()
                    } else {
                        "low".to_string()
                    };
                    template_kwargs["reasoning_effort"] = serde_json::json!(effort);
                } else {
                    template_kwargs["reasoning_effort"] = serde_json::json!("low");
                }
            }
        }
        request_body["chat_template_kwargs"] = template_kwargs;
        println!(
            "[REQUEST] chat_template_kwargs = {}",
            serde_json::to_string(&request_body["chat_template_kwargs"]).unwrap_or_default()
        );

        // "auto" lets llama.cpp extract reasoning into reasoning_content.
        // Without it the server default is "none" and gpt-oss harmony analysis
        // channel text leaks into content.
        request_body["reasoning_format"] = serde_json::json!("auto");

        // One tool call per generation: llama.cpp already defaults
        // parallel_tool_calls to false, but make it explicit so a server or
        // template default can never batch several calls into one turn —
        // each call then gets its own reasoning pass before execution.
        request_body["parallel_tool_calls"] = serde_json::json!(false);

        if let Some(ref stop_sequences) = self.params.stop_sequences {
            let stops: Vec<String> = if stop_sequences.trim_start().starts_with('[') {
                serde_json::from_str::<Vec<String>>(stop_sequences)
                    .unwrap_or_else(|_| vec![stop_sequences.clone()])
            } else {
                stop_sequences
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            };
            if !stops.is_empty() {
                request_body["stop"] = serde_json::json!(stops);
            }
        }

        // Add tool definitions only when the conversation gate allows them.
        // With tools disabled we skip filtering entirely: no schemas are
        // sent and no tool-filter logs/estimates pollute the request path.
        let tools = if include_tools {
            self.get_filtered_tools(&operation_mode)
        } else {
            Vec::new()
        };
        let tools: Vec<ToolDefinition> = if include_workspace_tools {
            tools
        } else {
            tools
                .into_iter()
                .filter(|t| !WORKSPACE_TOOL_NAMES.contains(&t.name.as_str()))
                .collect()
        };
        let tools = if !forced_tool_names.is_empty() {
            tools
                .into_iter()
                .filter(|tool| forced_tool_names.contains(&tool.name))
                .collect()
        } else {
            tools
        };
        // With dozens of MCP connectors the full tool list can exceed what
        // the schema budget can represent: every tool would be compacted to
        // a bare {"type":"object"} and the model could not pass arguments.
        // Rank tools by relevance to the last user message and keep the
        // best-scoring ones; builtin tools are always kept. Shared with the
        // API engine via core::tool_filter.
        let tools = crate::core::tool_filter::cap_by_relevance(tools, &last_user_text);
        let tools_attached = include_tools && !tools.is_empty();

        // Agentic tool loops need deterministic sampling: malformed tool
        // calls and re-guessed paths are measurably more common at high
        // temperature. Cap only when tools are actually attached so plain
        // chat keeps the user's setting.
        const AGENT_MAX_TEMPERATURE: f32 = 0.3;
        if tools_attached && self.params.temperature > AGENT_MAX_TEMPERATURE {
            println!(
                "[REQUEST] Agent tools attached: temperature capped {:.2} -> {:.2}",
                self.params.temperature, AGENT_MAX_TEMPERATURE
            );
            request_body["temperature"] = serde_json::json!(AGENT_MAX_TEMPERATURE);
        }

        if tools_attached {
            let (tools_json, _) = serialize_tool_definitions(
                &tools,
                crate::core::tool_schema_budget_for_ctx(self.effective_ctx()),
            );
            request_body["tools"] = serde_json::Value::Array(tools_json.into_iter().collect());
            println!(
                "[TOOLS] Added {} tool definitions to request (mode: {:?})",
                tools.len(),
                operation_mode
            );
        }

        if include_tools && !tools.is_empty() && !forced_tool_names.is_empty() {
            request_body["tool_choice"] = serde_json::json!("required");
            println!(
                "[TOOLS] Forcing tool_choice=required among: {:?}",
                forced_tool_names
            );
            // With tool_choice=required the grammar lets the model emit
            // arbitrary text before the tool call. Raise repeat_penalty so a
            // degenerate repetition loop cannot stall generation forever.
            let rp = request_body["repeat_penalty"].as_f64().unwrap_or(1.0);
            if rp < 1.15 {
                request_body["repeat_penalty"] = serde_json::json!(1.15);
                println!("[TOOLS] Raised repeat_penalty to 1.15 for forced tool call");
            }
        }

        if continuation {
            request_body["continue_final_message"] = serde_json::json!(true);
            request_body["add_generation_prompt"] = serde_json::json!(false);
            println!("[CONTINUATION] Requesting llama.cpp continue_final_message=auto");
        }

        // Tool-enabled requests need real room to EMIT a tool call: a
        // write_file payload can be thousands of tokens, and a call cut
        // mid-JSON by the n_ctx wall is unparseable. Require a larger
        // headroom when tools are attached.
        let min_headroom = if tools_attached { 2048 } else { 512 };
        let mut known_prompt_tokens: Option<usize> = None;
        match self.count_chat_input_tokens(&request_body).await {
            Ok(prompt_tokens) => {
                known_prompt_tokens = Some(prompt_tokens);
                if prompt_tokens.saturating_add(min_headroom) > self.effective_ctx() {
                    println!(
                        "[CONTEXT] Prompt uses {} tokens; n_ctx {} leaves less than {} tokens. Trying to compact tool results first.",
                        prompt_tokens, self.effective_ctx(), min_headroom
                    );
                    // Tool definitions are NEVER removed: dropping them made
                    // models emit raw DSL text instead of real tool calls.
                    // Space is reclaimed by compacting tool results first,
                    // then the largest message bodies (system prompt and
                    // tool schemas are untouched).
                    let mut fits = false;
                    for max_keep in [800usize, 300, 120] {
                        if !Self::compact_tool_messages(&mut request_body, max_keep) {
                            break;
                        }
                        match self.count_chat_input_tokens(&request_body).await {
                            Ok(t) => {
                                known_prompt_tokens = Some(t);
                                println!(
                                    "[CONTEXT] After compacting tool results to {} chars: {} tokens",
                                    max_keep, t
                                );
                                if t.saturating_add(min_headroom)
                                    <= self.effective_ctx()
                                {
                                    fits = true;
                                    break;
                                }
                            }
                            Err(e) => {
                                println!("[CONTEXT] Token recount failed during compaction: {}", e);
                                break;
                            }
                        }
                    }
                    if !fits {
                        // The overflow may come from huge user/assistant contents
                        // (e.g. a pasted log) rather than tool results: shrink the
                        // largest message bodies progressively.
                        for max_chars in [12000usize, 6000, 3000, 1500] {
                            if !Self::compact_message_contents(&mut request_body, max_chars) {
                                break;
                            }
                            match self.count_chat_input_tokens(&request_body).await {
                                Ok(t) => {
                                    known_prompt_tokens = Some(t);
                                    println!(
                                        "[CONTEXT] After truncating message contents to {} chars: {} tokens",
                                        max_chars, t
                                    );
                                    if t.saturating_add(min_headroom)
                                        <= self.effective_ctx()
                                    {
                                        break;
                                    }
                                }
                                Err(e) => {
                                    println!(
                                        "[CONTEXT] Token recount failed during content truncation: {}",
                                        e
                                    );
                                    break;
                                }
                            }
                        }
                    }
                    match self.count_chat_input_tokens(&request_body).await {
                        Ok(mut reduced_tokens) => {
                            known_prompt_tokens = Some(reduced_tokens);
                            // Last resort before failing: drop the oldest
                            // complete history groups from THIS request only
                            // (the stored conversation is untouched) until it
                            // fits the user-chosen n_ctx. Generation must
                            // never be cut by context pressure.
                            //
                            // Each exact recount is an HTTP round-trip that
                            // re-tokenizes the whole prompt; dropping one
                            // group per recount meant up to 60 sequential
                            // calls. Use the local char-based estimate to
                            // skip recounts and only hit the server when the
                            // calibrated estimate predicts a fit (or every
                            // 8th drop as a sanity check).
                            let est_messages = |body: &serde_json::Value| -> usize {
                                body.get("messages")
                                    .and_then(|m| m.as_array())
                                    .map(|a| {
                                        crate::commands::message::estimate_message_tokens(a)
                                    })
                                    .unwrap_or(0)
                            };
                            let est_start = est_messages(&request_body).max(1) as f64;
                            let calib = reduced_tokens as f64 / est_start;
                            let mut drops = 0u32;
                            while reduced_tokens.saturating_add(min_headroom)
                                > self.effective_ctx()
                                && drops < 60
                                && Self::drop_oldest_message_group(&mut request_body)
                            {
                                drops += 1;
                                let est_now = est_messages(&request_body);
                                let predicted = (est_now as f64 * calib) as usize;
                                if predicted.saturating_add(min_headroom)
                                    <= self.effective_ctx()
                                    || drops % 8 == 0
                                {
                                    match self.count_chat_input_tokens(&request_body).await {
                                        Ok(t) => {
                                            reduced_tokens = t;
                                            known_prompt_tokens = Some(t);
                                        }
                                        Err(_) => break,
                                    }
                                }
                            }
                            // The last drops may have skipped their recount —
                            // refresh the exact count once so the checks
                            // below never run on a stale value.
                            if drops > 0 {
                                if let Ok(t) = self.count_chat_input_tokens(&request_body).await {
                                    reduced_tokens = t;
                                    known_prompt_tokens = Some(t);
                                }
                            }
                            if drops > 0 {
                                println!(
                                    "[CONTEXT] Dropped {} oldest history groups to fit prompt ({} tokens)",
                                    drops, reduced_tokens
                                );
                            }
                            // Mid-cycle the group dropper above is a no-op
                            // (the newest user message anchors the limit), so
                            // a runaway tool loop can still overflow n_ctx.
                            // Remove the oldest closed tool exchanges instead,
                            // keeping the most recent ones for coherence.
                            // Same estimate-guided recount as above: up to
                            // 200 sequential tokenizations used to stall the
                            // preflight for tens of seconds.
                            let mut exchange_drops = 0u32;
                            while reduced_tokens.saturating_add(min_headroom)
                                > self.effective_ctx()
                                && exchange_drops < 200
                            {
                                if !Self::drop_oldest_tool_exchanges(&mut request_body, 6) {
                                    break;
                                }
                                exchange_drops += 1;
                                let est_now = est_messages(&request_body);
                                let predicted = (est_now as f64 * calib) as usize;
                                if predicted.saturating_add(min_headroom)
                                    <= self.effective_ctx()
                                    || exchange_drops % 8 == 0
                                {
                                    match self.count_chat_input_tokens(&request_body).await {
                                        Ok(t) => {
                                            reduced_tokens = t;
                                            known_prompt_tokens = Some(t);
                                        }
                                        Err(_) => break,
                                    }
                                }
                            }
                            if exchange_drops > 0 {
                                if let Ok(t) =
                                    self.count_chat_input_tokens(&request_body).await
                                {
                                    reduced_tokens = t;
                                    known_prompt_tokens = Some(t);
                                }
                                println!(
                                    "[CONTEXT] Dropped {} oldest tool exchanges to fit prompt ({} tokens)",
                                    exchange_drops, reduced_tokens
                                );
                            }
                            if reduced_tokens.saturating_add(min_headroom)
                                > self.effective_ctx()
                            {
                                return Err(anyhow::anyhow!(
                                    "Prompt exceeds available context ({} tokens, n_ctx {}) even after compaction",
                                    reduced_tokens,
                                    self.effective_ctx()
                                ));
                            }
                            println!(
                                "[CONTEXT] Prompt fits after context reduction: {} tokens",
                                reduced_tokens
                            );
                        }
                        Err(count_error) => {
                            println!(
                                "[CONTEXT] Token recount failed after compaction: {}",
                                count_error
                            );
                        }
                    }
                } else {
                    println!(
                        "[CONTEXT] Prompt token count: {} / {} (required headroom {})",
                        prompt_tokens, self.effective_ctx(), min_headroom
                    );
                }
            }
            Err(count_error) => {
                println!("[CONTEXT] Token preflight unavailable: {}", count_error);
            }
        }

        // Bound generation to the context space actually left. With
        // n_predict=-1 the model generates until the n_ctx wall; a large tool
        // call (write_file payload) is then cut mid-JSON and fails to parse.
        // Cap max_tokens to the real headroom (minus a margin) so generation
        // stops cleanly, and never exceed the user's own configured cap.
        // params.max_tokens = -1 means "no explicit cap" -> the headroom is
        // the only limit (long thinking chains are NOT cut at an arbitrary
        // 8192 anymore; that hard ceiling used to kill deep-reasoning runs).
        if let Some(prompt_tokens) = known_prompt_tokens {
            let ctx = self.effective_ctx();
            if prompt_tokens < ctx {
                let headroom = ctx - prompt_tokens;
                let mut gen_budget = headroom.saturating_sub(64);
                if self.params.max_tokens > 0 {
                    gen_budget = gen_budget.min(self.params.max_tokens as usize);
                }
                if gen_budget > 0 {
                    request_body["max_tokens"] = serde_json::json!(gen_budget);
                    println!(
                        "[CONTEXT] max_tokens capped to {} (prompt {} / n_ctx {}, headroom {})",
                        gen_budget, prompt_tokens, ctx, headroom
                    );
                }
            }
        } else {
            println!("[CONTEXT] Token preflight unavailable; no max_tokens cap applied");
        }

        // Final inference parameter audit: values are read back from request_body
        // so every mutation above (forced repeat_penalty, tool removal, stop
        // parsing, continuation flags) is reflected exactly as sent on the wire.
        let fmt_num = |v: Option<&serde_json::Value>| -> String {
            match v.and_then(|x| x.as_f64()) {
                Some(f) => {
                    let r = (f * 10000.0).round() / 10000.0;
                    if (r - r.trunc()).abs() < 1e-9 {
                        format!("{}", r as i64)
                    } else {
                        format!("{}", r)
                    }
                }
                None => "(not sent)".to_string(),
            }
        };
        println!("[INFERENCE] === Params SENT to llama.cpp (final request_body) ===");
        for key in [
            "temperature",
            "top_p",
            "top_k",
            "min_p",
            "presence_penalty",
            "repeat_penalty",
            "repeat_last_n",
            "seed",
            "max_tokens",
            "n_predict",
        ] {
            println!("[INFERENCE]   {} = {}", key, fmt_num(request_body.get(key)));
        }
        println!("[INFERENCE]   seed note: -1 means llama.cpp picks a random seed per request");
        println!(
            "[INFERENCE]   stop = {}",
            request_body
                .get("stop")
                .map(|s| s.to_string())
                .unwrap_or_else(|| "(none)".to_string())
        );
        println!("[INFERENCE]   stream = true, timings_per_token = true");
        println!(
            "[INFERENCE]   reasoning_format = {}",
            request_body
                .get("reasoning_format")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(not sent)".to_string())
        );
        println!(
            "[INFERENCE]   chat_template_kwargs = {}",
            request_body
                .get("chat_template_kwargs")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(none)".to_string())
        );
        println!(
            "[INFERENCE]   tools sent = {}, tool_choice = {}",
            request_body
                .get("tools")
                .and_then(|t| t.as_array())
                .map(|a| a.len())
                .unwrap_or(0),
            request_body
                .get("tool_choice")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(auto)".to_string())
        );
        println!(
            "[INFERENCE]   continue_final_message = {}, add_generation_prompt = {}",
            request_body
                .get("continue_final_message")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(default)".to_string()),
            request_body
                .get("add_generation_prompt")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "(default)".to_string())
        );
        println!(
            "[INFERENCE]   messages = {}, requested n_ctx = {}, operation_mode = {:?}, forced_tool_names = {:?}",
            messages.len(),
            self.config.context_length,
            operation_mode,
            forced_tool_names
        );
        println!("[INFERENCE] === Server-level params (fixed at llama-server launch, NOT per-request) ===");
        println!(
            "[INFERENCE]   ctx_size={} gpu_layers={} batch_size={} ubatch_size={} threads={} threads_batch={} flash_attn={} cache_k={} cache_v={} slots={}",
            self.perf_config.ctx_size,
            self.gpu_layers,
            self.perf_config.batch_size,
            self.perf_config.ubatch_size,
            self.perf_config.threads,
            self.perf_config.threads_batch,
            self.perf_config.flash_attn,
            self.perf_config.cache_type_k,
            self.perf_config.cache_type_v,
            self.perf_config.n_slots
        );
        println!("[INFERENCE] ================================================");

        // NOTE: this used to pretty-print the ENTIRE request body (full
        // history + tool schemas, often hundreds of KB) on every request —
        // pure debug noise that cost real CPU per generation.
        if std::env::var("AURALYNE_DEBUG_REQUEST").is_ok() {
            println!(
                "[Thinking] Full request body: {}",
                serde_json::to_string_pretty(&request_body).unwrap_or_default()
            );
        }

        // Reset stats so a failed/empty stream cannot replay the previous call's metrics
        *self.generation_stats.lock().await = None;

        let response = self
            .client
            .post(&format!("{}/v1/chat/completions", self.base_url))
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .json(&request_body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to send request: {}", e))?;

        let response_status = response.status();
        println!("Response status: {}", response_status);
        if !response_status.is_success() {
            let error_text = response
                .text()
                .await
                .unwrap_or_else(|_| "unknown error".to_string());
            println!(
                "[STREAM] HTTP {} error body: {}",
                response_status, error_text
            );
            let lower = error_text.to_lowercase();
            if response_status.as_u16() == 400
                && (lower.contains("context")
                    || lower.contains("token")
                    || lower.contains("exceeds"))
            {
                return Err(anyhow::anyhow!(
                    "Prompt exceeds available context: {}",
                    error_text
                ));
            }
            return Err(anyhow::anyhow!(
                "llama.cpp request failed ({}): {}",
                response_status,
                error_text
            ));
        }

        let mut full_content = String::new();
        let mut full_reasoning = String::new();
        let mut reader = response.bytes_stream();
        let mut reasoning_chunks = 0;
        let mut content_chunks = 0;

        use futures_util::StreamExt;
        let mut chunk_count = 0;

        // Track generation end reason
        let mut end_reason = GenerationEndReason::Normal;

        // Episode tracking for multiple thinking blocks
        // Continue from the provided starting state (for multi-turn continuity)
        let mut current_episode_id: u32 = starting_episode_id;
        let mut last_was_reasoning = starting_last_was_reasoning;
        let mut reasoning_episodes: std::collections::HashMap<u32, String> =
            std::collections::HashMap::new();
        let mut has_content_since_last_reasoning = false; // Track if we've seen real content since last reasoning

        // Accumulate tool calls during streaming
        let mut tool_calls: std::collections::HashMap<i32, StreamingToolCall> =
            std::collections::HashMap::new();
        // tool_calls deltas produce no content/reasoning events, so the UI
        // gets one explicit signal when argument streaming begins.
        let mut tool_call_stream_announced = false;

        // SSE `data:` lines can span arbitrary TCP chunk boundaries. Buffer
        // raw bytes and only process complete '\n'-terminated lines: parsing
        // per-chunk dropped both halves of a split event (truncated JSON
        // fails to parse, the continuation doesn't start with "data: "),
        // silently losing argument deltas mid-tool-call.
        let mut sse_buf: Vec<u8> = Vec::new();

        // Repetition-loop guard: small models can degenerate into emitting
        // the same sentence forever (observed: thousands of tokens of
        // "Wait, I'll do: ..."). Detect the cycle, truncate at its start and
        // abort the stream instead of burning the whole context on garbage.
        let mut abort_stream = false;
        let mut last_loop_check = 0usize;

        while let Some(chunk_result) = reader.next().await {
            // Check if generation was cancelled
            if *generation_cancelled.lock().await {
                println!("[CANCEL] Generation cancelled by user, aborting HTTP connection");
                end_reason = GenerationEndReason::Cancelled;
                // Drop the reader to close the HTTP connection
                break;
            }

            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    // A mid-stream read failure is almost always the server
                    // going away (process crash, runtime swap, kill). Probe
                    // /health once so the user sees the real cause instead of
                    // a bare "os error 10054".
                    let server_alive = tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        self.health_check(),
                    )
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .unwrap_or(false);
                    if server_alive {
                        return Err(anyhow::anyhow!(
                            "Connection to llama-server lost mid-generation: {}",
                            e
                        ));
                    }
                    println!("[STREAM] llama-server unreachable after stream error: {}", e);
                    return Err(anyhow::anyhow!(
                        "llama-server stopped during generation — the model server crashed or was restarted. Send the message again to reload it. ({})",
                        e
                    ));
                }
            };

            chunk_count += 1;

            sse_buf.extend_from_slice(&chunk);
            // A single SSE line should never approach this size — llama.cpp
            // events are small JSON objects. Guards against an unterminated
            // line growing the buffer without bound.
            if sse_buf.len() > 8 * 1024 * 1024 {
                return Err(anyhow::anyhow!(
                    "llama-server sent an oversized SSE event (>8 MiB without newline)"
                ));
            }
            let mut lines_batch: Vec<String> = Vec::new();
            // Offset scan + single drain: draining per line memmoved the
            // whole remaining buffer for every SSE line.
            let mut start = 0usize;
            while let Some(rel) = sse_buf[start..].iter().position(|&b| b == b'\n') {
                let nl = start + rel;
                let line = String::from_utf8_lossy(&sse_buf[start..=nl]);
                lines_batch.push(line.trim_end().to_string());
                start = nl + 1;
            }
            sse_buf.drain(..start);

            // Parse SSE format (data: {...})
            for line in &lines_batch {
                let line = line.as_str();
                if line.starts_with("data: ") {
                    let json_str = line.trim_start_matches("data: ");
                    if json_str == "[DONE]" {
                        println!("Stream ended with [DONE]");
                        break;
                    }

                    // Parse once: finish_reason/timings and the delta live in
                    // the same event — parsing twice doubled the per-token
                    // JSON cost on long generations.
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(json_str) {
                        if let Some(finish_reason) = json["choices"]
                            .get(0)
                            .and_then(|c| c.get("finish_reason"))
                            .and_then(|f| f.as_str())
                        {
                            println!("[STREAM] Finish reason: {}", finish_reason);
                            match finish_reason {
                                "length" => end_reason = GenerationEndReason::MaxTokens,
                                "stop" => end_reason = GenerationEndReason::StopSequence,
                                "tool_calls" => end_reason = GenerationEndReason::ToolCall,
                                "error" => {
                                    if let Some(error_msg) =
                                        json.get("error").and_then(|e| e.as_str())
                                    {
                                        end_reason =
                                            GenerationEndReason::Error(error_msg.to_string());
                                    } else {
                                        end_reason =
                                            GenerationEndReason::Error("Unknown error".to_string());
                                    }
                                }
                                _ => end_reason = GenerationEndReason::Normal,
                            }
                        }

                        // Extract generation stats from timings field
                        if let Some(timings) = json.get("timings") {
                            if let Some(predicted_n) =
                                timings.get("predicted_n").and_then(|v| v.as_i64())
                            {
                                if let Some(predicted_ms) =
                                    timings.get("predicted_ms").and_then(|v| v.as_f64())
                                {
                                    let tokens_per_second = if predicted_ms > 0.0 {
                                        (predicted_n as f64) / (predicted_ms / 1000.0)
                                    } else {
                                        0.0
                                    };

                                    let prompt_tokens = timings
                                        .get("prompt_n")
                                        .and_then(|v| v.as_i64())
                                        .unwrap_or(0)
                                        as i32;
                                    let prompt_eval_ms = timings
                                        .get("prompt_ms")
                                        .and_then(|v| v.as_f64())
                                        .unwrap_or(0.0);
                                    let prefill_tokens_per_second = timings
                                        .get("prompt_per_second")
                                        .and_then(|v| v.as_f64())
                                        .or_else(|| {
                                            if prompt_eval_ms > 0.0 {
                                                Some(
                                                    (prompt_tokens as f64)
                                                        / (prompt_eval_ms / 1000.0),
                                                )
                                            } else {
                                                None
                                            }
                                        })
                                        .unwrap_or(0.0);

                                    let stats = GenerationStats {
                                        generated_tokens: predicted_n as i32,
                                        prompt_tokens,
                                        tokens_per_second,
                                        prefill_tokens_per_second,
                                        prompt_eval_time_ms: prompt_eval_ms,
                                        eval_time_ms: predicted_ms,
                                        total_time_ms: timings
                                            .get("total_ms")
                                            .and_then(|v| v.as_f64())
                                            .unwrap_or(0.0),
                                        draft_n: timings
                                            .get("draft_n")
                                            .and_then(|v| v.as_i64())
                                            .unwrap_or(0)
                                            as i32,
                                        draft_n_accepted: timings
                                            .get("draft_n_accepted")
                                            .and_then(|v| v.as_i64())
                                            .unwrap_or(0)
                                            as i32,
                                    };
                                    *self.generation_stats.lock().await = Some(stats);
                                    // println!("[STATS] Captured from API: {} tokens, {} tok/s", predicted_n, tokens_per_second);
                                }
                            }
                        }

                        // Delta extraction reuses the same parsed event —
                        // parsing twice doubled the per-token JSON cost.
                        if let Some(delta) = json["choices"].get(0).and_then(|c| c.get("delta")) {
                            // Handle tool calls (OpenAI-compatible format)
                            if let Some(tool_calls_delta) =
                                delta.get("tool_calls").and_then(|tc| tc.as_array())
                            {
                                if !tool_calls_delta.is_empty() && !tool_call_stream_announced {
                                    tool_call_stream_announced = true;
                                    if let Some(w) = window {
                                        let _ = w.emit("tool_call_streaming", ());
                                    }
                                }
                                // println!("[TOOLS] Tool calls detected in delta: {}", tool_calls_delta.len());
                                for tool_call in tool_calls_delta {
                                    if let Some(call_obj) = tool_call.as_object() {
                                        let index = call_obj
                                            .get("index")
                                            .and_then(|i| i.as_i64())
                                            .unwrap_or(0)
                                            as i32;

                                        // Get or create tool call entry
                                        let entry = tool_calls.entry(index).or_insert_with(|| {
                                            let id = call_obj
                                                .get("id")
                                                .and_then(|i| i.as_str())
                                                .unwrap_or(&format!(
                                                    "call_{}",
                                                    uuid::Uuid::new_v4()
                                                ))
                                                .to_string();
                                            println!("[TOOLS] New tool call #{}: {}", index, id);
                                            StreamingToolCall::new(id, index, String::new())
                                        });

                                        // Update tool call fields
                                        if let Some(id) =
                                            call_obj.get("id").and_then(|i| i.as_str())
                                        {
                                            entry.id = id.to_string();
                                        }

                                        if let Some(function) = call_obj.get("function") {
                                            if let Some(name) =
                                                function.get("name").and_then(|n| n.as_str())
                                            {
                                                entry.name = name.to_string();
                                                // println!("[TOOLS] Tool call #{}: {}", index, name);
                                            }
                                            if let Some(args) =
                                                function.get("arguments").and_then(|a| a.as_str())
                                            {
                                                entry.arguments.push_str(args);
                                            }
                                        }
                                    }
                                }
                            }
                            // Handle reasoning content (thinking) - use llama.cpp native reasoning
                            if let Some(reasoning) = delta["reasoning_content"].as_str() {
                                if !reasoning.is_empty() {
                                    // Detect new reasoning episode
                                    // Force new episode if last_was_reasoning is false (tool call boundary)
                                    // Otherwise, only create new episode if there was real content since last reasoning
                                    if !last_was_reasoning {
                                        // Force new episode (tool call boundary or explicit reset)
                                        current_episode_id += 1;
                                        reasoning_episodes
                                            .insert(current_episode_id, String::new());
                                        // println!("[THINKING EPISODE] Starting new episode {} (forced by last_was_reasoning=false)", current_episode_id);
                                        has_content_since_last_reasoning = false;
                                    } else if has_content_since_last_reasoning {
                                        // New episode after visible content
                                        current_episode_id += 1;
                                        reasoning_episodes
                                            .insert(current_episode_id, String::new());
                                        // println!("[THINKING EPISODE] Starting new episode {} (after content)", current_episode_id);
                                        has_content_since_last_reasoning = false;
                                    } else {
                                        // Same reasoning block continuation
                                        // println!("[THINKING EPISODE] Continuing existing episode {} (no content between)", current_episode_id);
                                    }

                                    // Ensure current episode exists in HashMap (for multi-turn continuity)
                                    if !reasoning_episodes.contains_key(&current_episode_id) {
                                        reasoning_episodes
                                            .insert(current_episode_id, String::new());
                                        // println!("[THINKING EPISODE] Re-initializing episode {} (multi-turn)", current_episode_id);
                                    }

                                    reasoning_chunks += 1;
                                    // println!("[REASONING] CHUNK (episode {}): '{}'", current_episode_id, reasoning);

                                    // Include episode_id in callback by encoding it
                                    // Format: "EPISODE_ID:content" - the frontend will parse this
                                    let episode_marker =
                                        format!("EPISODE_{}:{}", current_episode_id, reasoning);
                                    callback(episode_marker, true); // true = thinking

                                    // Accumulate per episode
                                    if let Some(episode_content) =
                                        reasoning_episodes.get_mut(&current_episode_id)
                                    {
                                        episode_content.push_str(reasoning);
                                    }

                                    // Also accumulate in full_reasoning for compatibility
                                    full_reasoning.push_str(reasoning);
                                    last_was_reasoning = true;
                                }
                            }
                            // Handle regular content
                            if let Some(content) = delta["content"].as_str() {
                                if !content.is_empty() {
                                    content_chunks += 1;
                                    // No per-token println: it formatted a
                                    // string for every generated token.
                                    callback(content.to_string(), false); // false = regular content
                                    full_content.push_str(content);
                                    last_was_reasoning = false;
                                    has_content_since_last_reasoning = true;
                                    if full_content.len() >= last_loop_check + 300 {
                                        last_loop_check = full_content.len();
                                        if let Some(cut) = repetition_loop_cut(&full_content) {
                                            println!(
                                                "[STREAM] Repetition loop detected; truncating content at byte {}",
                                                cut
                                            );
                                            full_content.truncate(cut);
                                            end_reason = GenerationEndReason::Error(
                                                "repetitive loop detected - generation stopped"
                                                    .to_string(),
                                            );
                                            abort_stream = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if abort_stream {
                    break;
                }
            }
            // The per-line break above only exits the `for`; without this
            // check the while loop keeps consuming SSE chunks and the
            // server keeps generating the repetitive garbage we tried to
            // abort. Dropping `reader` here closes the HTTP connection and
            // cancels the server-side slot.
            if abort_stream {
                break;
            }
        }

        println!("[Thinking] reasoning chunks received: {}", reasoning_chunks);
        println!("[Thinking] content chunks received: {}", content_chunks);
        println!("[Thinking] Total chunks received: {}", chunk_count);
        println!("[Thinking] reasoning length: {}", full_reasoning.len());
        println!("[Thinking] content length: {}", full_content.len());
        println!(
            "[Thinking] Total reasoning episodes: {}",
            reasoning_episodes.len()
        );
        for (episode_id, content) in &reasoning_episodes {
            println!(
                "[Thinking] Episode {} length: {}",
                episode_id,
                content.len()
            );
        }
        println!(
            "[Thinking] Returning content (first 200 chars): '{}'",
            &full_content.chars().take(200).collect::<String>()
        );

        // Some models (e.g. gpt-oss harmony) always emit an analysis channel
        // even when thinking is off; reasoning_effort=low minimizes it.
        if !enable_thinking && reasoning_chunks > 0 {
            println!(
                "[Thinking] thinking_mode=false but model emitted {} reasoning chunks (expected for always-on reasoning models)",
                reasoning_chunks
            );
        }

        // Return reasoning as a structured format with episodes
        // Format: "EPISODE_1:content1|||EPISODE_2:content2|||..."
        let reasoning_result = if reasoning_episodes.is_empty() {
            None
        } else {
            let mut episodes_str = String::new();
            for (episode_id, content) in &reasoning_episodes {
                if !episodes_str.is_empty() {
                    episodes_str.push_str("|||");
                }
                episodes_str.push_str(&format!("EPISODE_{}:{}", episode_id, content));
            }
            Some(episodes_str)
        };

        // Collect tool calls for return. HashMap iteration order is random —
        // sort by the model's `index` so execution order and the persisted
        // tool_calls array match emission order (deterministic, and correct
        // when a server emits several calls despite parallel_tool_calls=false).
        let mut collected_tool_calls: Vec<StreamingToolCall> =
            tool_calls.into_values().collect();
        collected_tool_calls.sort_by_key(|c| c.index);

        // If we have tool calls, set end reason to ToolCall
        if !collected_tool_calls.is_empty() {
            end_reason = GenerationEndReason::ToolCall;
        }

        // Log the end reason
        println!("[STREAM] Generation ended with reason: {:?}", end_reason);

        // Return final episode state for multi-turn continuity
        Ok((
            full_content,
            reasoning_result,
            collected_tool_calls,
            current_episode_id,
            last_was_reasoning,
            end_reason,
        ))
    }



    /// Thinking controls declared by this model's GGUF chat template,
    /// parsed once per client. Drives the reasoning_effort kwarg logic in
    /// generate_stream and generate_chat_response.
    fn chat_template_thinking(&self) -> crate::core::TemplateThinkingInfo {
        let template = self
            .chat_template
            .get_or_init(|| crate::models::gguf_meta::read_chat_template(&self.model_path))
            .clone();
        match template {
            Some(t) => crate::core::parse_chat_template_thinking(&t),
            None => crate::core::TemplateThinkingInfo::default(),
        }
    }

    /// Whether this model's chat template understands `reasoning_effort`.
    /// Only gpt-oss (harmony) needs it: it ignores `enable_thinking` and
    /// always emits an analysis channel. Other templates either ignore the
    /// kwarg or, like Qwen4's, raise a Jinja exception when it is combined
    /// with enable_thinking=false.
    pub(crate) fn sends_reasoning_effort(&self) -> bool {
        let file_name = self
            .model_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if file_name.contains("gpt-oss") || file_name.contains("gpt_oss") {
            return true;
        }
        crate::models::gguf_meta::read_architecture(&self.model_path)
            .map(|a| {
                let a = a.to_lowercase();
                a.contains("gptoss") || a.contains("gpt-oss") || a.contains("gpt_oss")
            })
            .unwrap_or(false)
    }

    /// Short single-turn generation through the OpenAI-compatible chat
    /// endpoint, so the model's chat template and instruction following
    /// apply (unlike /completion which is raw text continuation).
    /// Used for auxiliary tasks like conversation title generation.
    pub async fn generate_chat_response(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
    ) -> Result<String> {
        println!("[LLAMA] generate_chat_response enter (holding engine lock)");
        let _in_flight = self.begin_inference();
        self.ensure_server_running().await?;

        let response = self
            .client
            .post(&format!("{}/v1/chat/completions", self.base_url))
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .json(&{
                let mut kwargs = serde_json::json!({ "enable_thinking": false });
                if self.sends_reasoning_effort() {
                    kwargs["reasoning_effort"] = serde_json::json!("low");
                }
                serde_json::json!({
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user},
                ],
                "max_tokens": max_tokens,
                "temperature": 0.3,
                "top_p": 0.9,
                "stream": false,
                "chat_template_kwargs": kwargs,
                })
            })
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to send chat request: {}", e))?;

        let status = response.status();
        let response_text = response
            .text()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to read chat response: {}", e))?;
        if !status.is_success() {
            return Err(anyhow::anyhow!(
                "Chat completion failed ({}): {}",
                status,
                &response_text[..response_text.len().min(300)]
            ));
        }

        let json: serde_json::Value = serde_json::from_str(&response_text)
            .map_err(|e| anyhow::anyhow!("Failed to parse chat JSON: {}", e))?;

        let content = json["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("No content in chat response: {}", json))?;

        Ok(content.to_string())
    }

    pub async fn health_check(&self) -> Result<bool> {
        // Bounded wait: localhost refuses or responds within milliseconds;
        // a 5s wait here serialized behind `state.llama.lock()` caused
        // 8-16s stalls before spawning llama-server on first message.
        let response = tokio::time::timeout(
            std::time::Duration::from_millis(800),
            self.client
                .get(&format!("{}/health", self.base_url))
                .header("Authorization", &format!("Bearer {}", self.api_key))
                .send(),
        )
        .await;

        match response {
            Ok(Ok(resp)) => Ok(resp.status().is_success()),
            _ => Ok(false),
        }
    }
}

/// Detect a degenerate repetition loop at the tail of streamed content.
///
/// Returns the BYTE index where the trailing run of repeated blocks starts,
/// so the caller can truncate the garbage while keeping whatever legitimate
/// text was generated before the loop began. Returns None when the tail is
/// not a tight repetition cycle.
///
/// A "cycle" is a block of `period` chars repeated at least 5 times
/// consecutively at the very end of the inspected window. The block must be
/// at least 20 chars and contain at least 10 alphanumeric chars, which rules
/// out legitimate short repeats (separators, `}\n` lines, lists).
pub(crate) fn repetition_loop_cut(text: &str) -> Option<usize> {
    const MIN_PERIOD: usize = 20;
    const MIN_REPEATS: usize = 5;
    const MIN_UNIT_ALNUM: usize = 10;
    // Only the tail can hold a *trailing* repetition cycle. Slicing a byte
    // suffix keeps each check O(window) instead of O(full output) — the
    // caller runs this every ~300 bytes of stream, so scanning the whole
    // accumulated string made long generations quadratic.
    const WINDOW_BYTES: usize = 16 * 1024; // ≥ 2400 chars even at 4 B/char

    // Byte offset of the window start, adjusted to a char boundary.
    let mut suffix_start = text.len().saturating_sub(WINDOW_BYTES);
    while suffix_start > 0 && !text.is_char_boundary(suffix_start) {
        suffix_start += 1;
    }
    let suffix = &text[suffix_start..];

    let chars: Vec<char> = suffix.chars().collect();
    let m = chars.len();
    if m < MIN_PERIOD * MIN_REPEATS + 100 {
        return None;
    }

    let max_period = (m / MIN_REPEATS).min(800);
    for period in MIN_PERIOD..=max_period {
        // Count how many consecutive `period`-sized blocks ending at `m`
        // are identical to the last one.
        let mut reps = 1usize;
        while reps < 64 && (reps + 1) * period <= m {
            let prev = &chars[m - (reps + 1) * period..m - reps * period];
            let curr = &chars[m - reps * period..m - (reps - 1) * period];
            if prev != curr {
                break;
            }
            reps += 1;
        }
        if reps < MIN_REPEATS {
            continue;
        }
        let unit: String = chars[m - period..m].iter().collect();
        if unit.chars().filter(|c| c.is_alphanumeric()).count() < MIN_UNIT_ALNUM {
            continue;
        }
        // Extend the run backwards: the cycle may have started well before
        // the last `reps` blocks we counted (the window only holds the
        // tail, but the loop can be much longer).
        let mut covered = reps * period;
        while covered + period <= m && chars[m - covered - period..m - covered] == chars[m - period..m]
        {
            covered += period;
        }
        // `m - covered` is a char index inside `suffix`; map it back to a
        // byte offset in the original text.
        let local_byte = suffix
            .char_indices()
            .nth(m - covered)
            .map(|(b, _)| b)
            .unwrap_or(suffix.len());
        return Some(suffix_start + local_byte);
    }
    None
}

#[cfg(test)]
mod repetition_tests {
    use super::repetition_loop_cut;

    #[test]
    fn detects_wait_i_ll_loop() {
        // Pattern observed in production logs: the model repeats
        // "Wait, I'll do: `src/components/Hero`" forever.
        let unit = "Wait, I'll do:\n`src/components/Hero`\n\n";
        let prefix = "I'll start by creating the components.\n\n";
        let mut text = String::from(prefix);
        for _ in 0..30 {
            text.push_str(unit);
        }
        let cut = repetition_loop_cut(&text).expect("loop should be detected");
        assert_eq!(&text[..cut], prefix);
    }

    #[test]
    fn ignores_normal_text() {
        let text = "Here is the answer.\n\n- item one\n- item two\n- item three\n\nDone.";
        assert_eq!(repetition_loop_cut(text), None);
    }

    #[test]
    fn ignores_short_repeats() {
        // "}\n" repeated is legitimate code formatting, not a loop.
        let mut text = String::new();
        for _ in 0..200 {
            text.push_str("    }\n");
        }
        assert_eq!(repetition_loop_cut(&text), None);
    }

    #[test]
    fn detects_loop_without_prefix() {
        let unit = "Actually, I'll just proceed with the tool call now.\n\n";
        let mut text = String::new();
        for _ in 0..30 {
            text.push_str(unit);
        }
        let cut = repetition_loop_cut(&text).expect("loop should be detected");
        assert_eq!(cut, 0);
    }
}
