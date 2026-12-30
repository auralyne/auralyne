use super::*;

impl LlamaClient {
    /// Vision compatibility of the currently loaded model, computed from
    /// GGUF metadata + mmproj candidates. Used to gate image attachments.
    /// Cached per client: detection reads GGUF headers and scans the
    /// models directory, and this runs on every tool-filter pass.
    pub fn vision_detection(&self) -> crate::vision::VisionDetection {
        let mut cache = self.vision_cache.lock().unwrap();
        if let Some(det) = cache.as_ref() {
            return det.clone();
        }
        let det = crate::vision::detect_vision(&self.model_path);
        *cache = Some(det.clone());
        det
    }

    /// Image/video/audio capability of the loaded model (mmproj encoder
    /// keys). Cached per client — see vision_cache.
    pub fn media_capabilities(&self) -> crate::vision::MediaCapabilities {
        let mut cache = self.media_cache.lock().unwrap();
        if let Some(caps) = cache.as_ref() {
            return caps.clone();
        }
        let caps = crate::vision::detect_media_capabilities(&self.model_path);
        *cache = Some(caps.clone());
        caps
    }

    /// Path of the model currently loaded in the backend.
    pub fn current_model_path(&self) -> &PathBuf {
        &self.model_path
    }


    /// Authenticated probe used by UI notifications: true only when a
    /// llama-server we can authenticate is already serving the configured
    /// model and context. Unlike health_check(), this rejects foreign
    /// llama-server processes squatting on the port — /health answers without
    /// auth, so a stale server from a previous run (different API key) would
    /// fool a plain health check while every real request gets a 401.
    pub async fn compatible_server_running(&self) -> bool {
        if !self.health_check().await.unwrap_or(false) {
            return false;
        }
        let info = match self.get_model_info().await {
            Ok(i) => i,
            Err(_) => return false,
        };
        let json = match serde_json::from_str::<serde_json::Value>(&info) {
            Ok(j) => j,
            Err(_) => return false,
        };
        let loaded = json["model_path"]
            .as_str()
            .unwrap_or("")
            .to_lowercase();
        let target = self.model_path.display().to_string().to_lowercase();
        let n_ctx = json["default_generation_settings"]["n_ctx"]
            .as_u64()
            .unwrap_or(0) as usize;
        let context_match = n_ctx == 0 || n_ctx >= self.effective_ctx();
        model_paths_match(&loaded, &target) && context_match
    }

    pub async fn ensure_server_running(&self) -> Result<()> {
        println!("[LLAMA] ensure_server_running enter");
        // Hold the start lock for the whole health-check → spawn sequence:
        // while llama-server is still loading, /health fails and a second
        // caller would otherwise stop_server() the in-flight startup.
        let _start_guard = self.server_start_lock.lock().await;
        println!("[LLAMA] server_start_lock acquired");
        self.touch_activity();
        let current_model_name = self
            .model_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        if self.health_check().await.unwrap_or(false) {
            println!("[LLAMA] Server already running - checking compatibility via API...");
            if let Ok(info_str) = self.get_model_info().await {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&info_str) {
                    let loaded_model = json["model_path"].as_str().unwrap_or("").to_lowercase();
                    let target_model = self.model_path.display().to_string().to_lowercase();

                    let n_ctx = json["default_generation_settings"]["n_ctx"]
                        .as_u64()
                        .unwrap_or(0) as usize;
                    // llama.cpp rounds the context up (e.g. 8912 -> 8960), so the
                    // server is compatible as long as it provides at least the
                    // requested context length.
                    let context_match = n_ctx == 0 || n_ctx >= self.effective_ctx();
                    let model_match = model_paths_match(&loaded_model, &target_model);

                    if model_match && context_match {
                        println!("[LLAMA] Existing server compatible - reusing it!");
                        // Report what llama.cpp actually runs: requested vs effective context,
                        // plus the sampler defaults it advertises via /props (per-request
                        // params in the chat body override these for each call).
                        println!(
                            "[LLAMA] Context: requested n_ctx={} -> server effective n_ctx={}",
                            self.effective_ctx(), n_ctx
                        );
                        if let Some(params) = json
                            .pointer("/default_generation_settings/params")
                            .and_then(|p| p.as_object())
                        {
                            let keys = [
                                "temperature",
                                "top_p",
                                "top_k",
                                "min_p",
                                "repeat_penalty",
                                "repeat_last_n",
                                "presence_penalty",
                                "seed",
                                "n_predict",
                            ];
                            let mut parts = Vec::new();
                            for k in keys {
                                if let Some(v) = params.get(k) {
                                    parts.push(format!("{}={}", k, v));
                                }
                            }
                            if !parts.is_empty() {
                                println!(
                                    "[LLAMA] Server default sampling params (overridden per-request by chat body): {}",
                                    parts.join(", ")
                                );
                            }
                        }
                        if let Some(slots) = json.get("total_slots").and_then(|s| s.as_u64()) {
                            println!("[LLAMA] Server total_slots={}", slots);
                        }
                        return Ok(());
                    }
                    println!("[LLAMA] Incompatible model/context loaded on server (loaded: {}, target: {})", loaded_model, target_model);
                }
            }

            println!("[LLAMA] Stopping incompatible server instantly...");
            self.stop_server().await?;
        }

        println!(
            "[LLAMA] Starting llama-server for model: {}",
            current_model_name
        );
        self.fit_budget_milli
            .store(1000, std::sync::atomic::Ordering::Relaxed);
        self.start_server_monitored_inner(&current_model_name, 0, None)
            .await
    }

    /// Register a tool definition
    pub fn register_tool(&self, tool: ToolDefinition) {
        // Publish the shared registry once so the search_tools executor
        // (which has no LlamaClient reference) can enumerate real tools.
        crate::core::tool_filter::set_registry_source(self.tool_registry.clone());
        let mut registry = self.tool_registry.lock().unwrap();
        registry.register(tool);
        // No per-tool log: MCP syncs can register hundreds of tools and
        // the callers already log a summary line.
    }

    /// Remove a tool definition by name (used when plugin tools are
    /// disabled, deleted or replaced).
    pub fn remove_tool(&self, name: &str) {
        let mut registry = self.tool_registry.lock().unwrap();
        registry.remove(name);
    }

    /// Get all registered tool definitions
    pub fn get_tools(&self) -> Vec<ToolDefinition> {
        let registry = self.tool_registry.lock().unwrap();
        let tools = registry.all().to_vec();
        println!("[TOOLS] Getting {} registered tools", tools.len());
        tools
    }

    /// Get tools filtered by operation mode
    pub fn get_filtered_tools(&self, operation_mode: &OperationMode) -> Vec<ToolDefinition> {
        // Borrow the registry slice directly: filtered_tools clones only
        // the tools that survive, instead of deep-copying every schema
        // (hundreds of mcp__* definitions) up front.
        let registry = self.tool_registry.lock().unwrap();
        let total = registry.all().len();
        println!("[TOOLS] === Tool Filtering ===");
        println!("[TOOLS] Total registered tools: {}", total);
        println!("[TOOLS] Operation mode: {:?}", operation_mode);
        let result = crate::core::tool_filter::filtered_tools(
            registry.all(),
            operation_mode,
            self.screen_tools_enabled(),
        );
        println!("[TOOLS] === End Tool Filtering ===");
        result
    }

    /// Whether screen-capture tools may be exposed/executed right now:
    /// the loaded model must verifiably accept image input
    /// (VisionState::VisionExternal) AND the user's Vision setting must be
    /// on. Re-evaluated on every call so model switches and setting
    /// changes take effect on the next inference request — and stale tool
    /// calls are rejected at execution time.
    pub(crate) fn screen_tools_enabled(&self) -> bool {
        crate::vision::screen::screen_tools_allowed(
            self.vision_enabled,
            self.vision_detection().state,
        )
    }

    /// Classify a tool by its category
    pub(crate) fn classify_tool(&self, tool_name: &str) -> ToolCategory {
        crate::core::tool_filter::classify_tool(tool_name)
    }

    /// Check if a tool is allowed based on mode
    pub(crate) fn is_tool_allowed(&self, category: &ToolCategory, mode: &OperationMode) -> bool {
        crate::core::tool_filter::is_tool_allowed(category, mode)
    }

    pub async fn count_chat_input_tokens(&self, request_body: &serde_json::Value) -> Result<usize> {
        // Bounded: tokenizing a huge prompt is fast, but a wedged server
        // must not stall the whole generation path. Failure is non-fatal —
        // callers treat Err as "preflight unavailable" and proceed.
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            self.client
                .post(&format!(
                    "{}/v1/chat/completions/input_tokens",
                    self.base_url
                ))
                .header("Authorization", &format!("Bearer {}", self.api_key))
                .json(request_body)
                .send(),
        )
        .await
        .map_err(|_| anyhow::anyhow!("Token count request timed out"))?
        .map_err(|e| anyhow::anyhow!("Failed to count input tokens: {}", e))?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "Token count request failed: {}",
                response.status()
            ));
        }
        let json: serde_json::Value = response
            .json()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to parse token count response: {}", e))?;
        Ok(json
            .get("input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize)
    }

    /// Truncate oversized tool message contents in the request body so the
    /// prompt fits while KEEPING tool definitions. Returns true if anything
    /// was shortened. Older/larger results are cut first is not needed - all
    /// tool contents above `max_keep` chars are reduced uniformly; repeated
    /// calls with smaller `max_keep` shrink them further.
    pub(crate) fn compact_tool_messages(request_body: &mut serde_json::Value, max_keep: usize) -> bool {
        const MARKER: &str = "\n[... truncated: context limit ...]";
        let mut changed = false;
        if let Some(msgs) = request_body
            .get_mut("messages")
            .and_then(|m| m.as_array_mut())
        {
            for msg in msgs.iter_mut() {
                let is_tool = msg
                    .get("role")
                    .and_then(|r| r.as_str())
                    .map(|r| r == "tool")
                    .unwrap_or(false);
                if !is_tool {
                    continue;
                }
                let content = match msg.get("content").and_then(|c| c.as_str()) {
                    Some(c) => c.to_string(),
                    None => continue,
                };
                if content.len() <= max_keep || content.contains(MARKER.trim()) {
                    continue;
                }
                let mut end = max_keep.min(content.len());
                while end > 0 && !content.is_char_boundary(end) {
                    end -= 1;
                }
                let truncated = format!("{}{}", &content[..end], MARKER);
                msg["content"] = serde_json::Value::String(truncated);
                changed = true;
            }
        }
        // Tool call ARGUMENTS are the other giant payload: write_file and
        // edit_file embed whole file contents. Shrink oversized string values
        // inside arguments with the same progressive caps. Ids, names and
        // JSON structure are preserved, so tool coherence is unaffected.
        if let Some(msgs) = request_body
            .get_mut("messages")
            .and_then(|m| m.as_array_mut())
        {
            if crate::conversation_cycles::truncate_tool_call_arguments_in_place(msgs, max_keep) {
                changed = true;
            }
        }
        changed
    }

    /// Truncate oversized user/assistant message contents, keeping the head
    /// and the tail (large pasted logs usually carry the relevant error at
    /// the end). Applied only when tool compaction and tool removal are not
    /// enough - the DB keeps the full content, only the request is shrunk.
    /// Returns true if anything was shortened.
    pub(crate) fn compact_message_contents(request_body: &mut serde_json::Value, max_chars: usize) -> bool {
        const MARKER: &str = "\n[... truncated: message too large for context ...]\n";
        fn shrink(text: &str, max_chars: usize) -> Option<String> {
            if text.len() <= max_chars {
                return None;
            }
            let marker_len = MARKER.len();
            let budget = max_chars.saturating_sub(marker_len).max(64);
            let head = budget * 3 / 5;
            let tail = budget - head;
            let head_end = text
                .char_indices()
                .take(head)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            let tail_start = text
                .char_indices()
                .rev()
                .take(tail)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(text.len());
            if tail_start <= head_end {
                return None;
            }
            Some(format!(
                "{}{}{}",
                &text[..head_end],
                MARKER,
                &text[tail_start..]
            ))
        }
        let mut changed = false;
        if let Some(msgs) = request_body
            .get_mut("messages")
            .and_then(|m| m.as_array_mut())
        {
            for msg in msgs.iter_mut() {
                let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
                if role != "user" && role != "assistant" {
                    continue;
                }
                if let Some(content) = msg.get("content").and_then(|c| c.as_str()) {
                    if let Some(shrunk) = shrink(content, max_chars) {
                        msg["content"] = serde_json::Value::String(shrunk);
                        changed = true;
                    }
                    continue;
                }
                if let Some(parts) = msg.get_mut("content").and_then(|c| c.as_array_mut()) {
                    for part in parts.iter_mut() {
                        if part.get("type").and_then(|t| t.as_str()) != Some("text") {
                            continue;
                        }
                        let text = match part.get("text").and_then(|t| t.as_str()) {
                            Some(t) => t.to_string(),
                            None => continue,
                        };
                        if let Some(shrunk) = shrink(&text, max_chars) {
                            part["text"] = serde_json::Value::String(shrunk);
                            changed = true;
                        }
                    }
                }
            }
        }
        changed
    }

    /// Last-resort context rescue: remove the OLDEST complete message group
    /// from the request body so generation can always proceed within the
    /// user-chosen n_ctx. An assistant message carrying tool_calls is
    /// removed together with its consecutive tool replies so tool
    /// call/result pairing is never split; lone user/assistant messages
    /// are removed individually. The system message (index 0) and the
    /// newest user message are never touched, and the stored history in
    /// the DB is unaffected — only THIS request is shrunk.
    /// Returns true when a group was removed.
    pub(crate) fn drop_oldest_message_group(request_body: &mut serde_json::Value) -> bool {
        let msgs = match request_body
            .get_mut("messages")
            .and_then(|m| m.as_array_mut())
        {
            Some(m) => m,
            None => return false,
        };
        if msgs.len() <= 2 {
            return false;
        }
        let last_user = msgs
            .iter()
            .rposition(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
            .unwrap_or(0);
        let limit = last_user.max(1).min(msgs.len());
        let i = 1; // keep index 0 (system)
        if i < limit {
            let role = msgs[i].get("role").and_then(|r| r.as_str()).unwrap_or("");
            let has_tool_calls = msgs[i]
                .get("tool_calls")
                .and_then(|t| t.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if role == "assistant" && has_tool_calls {
                let mut j = i + 1;
                while j < msgs.len()
                    && msgs[j].get("role").and_then(|r| r.as_str()) == Some("tool")
                {
                    j += 1;
                }
                msgs.drain(i..j);
            } else {
                // user / assistant sans tool_calls, ou tool orphelin :
                // suppression unitaire sans casser l'appariement.
                msgs.remove(i);
            }
            return true;
        }
        false
    }

    /// Last-resort context rescue for in-flight tool loops: remove the
    /// OLDEST closed exchange group (an assistant message carrying
    /// tool_calls plus its consecutive tool replies) from the request body.
    /// `drop_oldest_message_group` cannot help mid-cycle — the last user
    /// message sits at the start of the current cycle, so its limit stops
    /// it from touching anything — while a runaway tool loop accumulates
    /// one exchange per iteration until the prompt no longer fits n_ctx.
    ///
    /// Only the `min_remaining` most recent closed groups are protected;
    /// user/assistant/system messages are never touched, so cycle structure
    /// and tool pairing stay coherent. The stored history is unaffected —
    /// only THIS request is shrunk. Returns true when a group was removed.
    pub(crate) fn drop_oldest_tool_exchanges(
        request_body: &mut serde_json::Value,
        min_remaining: usize,
    ) -> bool {
        let msgs = match request_body
            .get_mut("messages")
            .and_then(|m| m.as_array_mut())
        {
            Some(m) => m,
            None => return false,
        };

        // Locate closed exchange groups: assistant with tool_calls followed
        // by at least one consecutive tool reply. A pending call (results
        // not yet appended) is never removed.
        let mut groups: Vec<(usize, usize)> = Vec::new(); // [start, end)
        let mut i = 0;
        while i < msgs.len() {
            let is_call = msgs[i].get("role").and_then(|r| r.as_str()) == Some("assistant")
                && msgs[i]
                    .get("tool_calls")
                    .and_then(|t| t.as_array())
                    .map(|a| !a.is_empty())
                    .unwrap_or(false);
            if !is_call {
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            let mut replies = 0;
            while i < msgs.len()
                && msgs[i].get("role").and_then(|r| r.as_str()) == Some("tool")
            {
                replies += 1;
                i += 1;
            }
            if replies > 0 {
                groups.push((start, i));
            }
        }

        if groups.len() <= min_remaining {
            return false;
        }
        // The oldest group is removable as long as enough closed groups
        // remain to satisfy min_remaining.
        let (start, end) = groups[0];
        msgs.drain(start..end);
        true
    }
}

/// True when the server-reported model path and our spawn target refer to
/// the same model. Plain suffix matching breaks when the same model is
/// reachable through different roots — e.g. an installed app's
/// %LOCALAPPDATA%\...\models dir vs the dev repo's models dir — which used
/// to kill and reload a perfectly good llama-server (~45s of VRAM churn).
/// Compare the normalized path, path suffixes, then the last two
/// components (model folder + file name), which is root-independent.
fn model_paths_match(loaded: &str, target: &str) -> bool {
    let norm = |p: &str| p.replace("\\?\\", "").replace('"', "");
    let loaded_norm = norm(loaded);
    let target_norm = norm(target);
    if loaded_norm.is_empty() || target_norm.is_empty() {
        return false;
    }
    if loaded_norm == target_norm
        || loaded_norm.ends_with(&target_norm)
        || target_norm.ends_with(&loaded_norm)
    {
        return true;
    }
    // Root-independent tail: "<model-dir>\<file>.gguf" on both sides.
    let tail2 = |p: &str| -> String {
        let parts: Vec<&str> = p
            .split(|c| c == '\\' || c == '/')
            .filter(|s| !s.is_empty())
            .collect();
        parts[parts.len().saturating_sub(2)..].join("\\").to_lowercase()
    };
    let (lt, tt) = (tail2(&loaded_norm), tail2(&target_norm));
    !lt.is_empty() && lt == tt
}
