use super::*;

impl LlamaClient {
    pub async fn stop_server(&self) -> Result<()> {
        let mut process = self.server_process.lock().await;
        if let Some(mut child) = process.take() {
            *self.loading_target.lock().await = None;
            // Tell the frontend BEFORE the port dies: every stop_server
            // call is intentional (idle watchdog, model switch, vision /
            // placement / context reloads), so the health check must not
            // raise "llama.cpp unreachable" for the coming gap. Emitting
            // here — not after the kill — closes the race where a 2s
            // health poll observes the dead port before the event lands.
            crate::permissions::emit_main_event("llama_server_stopped", "stop");
            let pid = child.id().unwrap_or(0);
            println!("[LLAMA] Instantly killing PID: {}", pid);
            let _ = child.kill().await;
        }
        // Sweep orphaned servers squatting on our port — but ONLY ones
        // whose executable lives under our runtime tree. The old
        // `taskkill /IM llama-server.exe` / `pkill -x` killed EVERY
        // llama-server on the system, including foreign instances (LM
        // Studio, a manual llama.cpp, another profile's runtime).
        Self::kill_orphaned_llama_servers(&self.llama_path);
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
        Ok(())
    }

    /// Kill llama-server processes whose exe path is inside `runtime_root`
    /// (or its parent, to cover sibling runtime dirs like backup/versions).
    /// Processes from other installs are left alone.
    fn kill_orphaned_llama_servers(runtime_root: &std::path::Path) {
        let canon = |p: &std::path::Path| {
            std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
        };
        let root = canon(runtime_root);
        let mut scope: Vec<std::path::PathBuf> = vec![root.clone()];
        if let Some(parent) = root.parent() {
            scope.push(parent.to_path_buf());
        }
        if scope.is_empty() {
            return;
        }
        let mut sys = sysinfo::System::new();
        sys.refresh_processes();
        let wanted = llama_server_binary_name().to_lowercase();
        for proc in sys.processes().values() {
            if proc.name().to_lowercase() != wanted {
                continue;
            }
            let exe = match proc.exe() {
                Some(e) => canon(e),
                None => continue,
            };
            if scope.iter().any(|s| exe.starts_with(s)) {
                println!(
                    "[LLAMA] Killing orphaned server PID {} ({})",
                    proc.pid(),
                    exe.display()
                );
                let _ = proc.kill();
            }
        }
    }


    pub async fn get_model_info(&self) -> Result<String> {
        // Bounded: an unresponsive /props must not stall the per-message
        // ensure_server_running path indefinitely.
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            self.client
                .get(&format!("{}/props", self.base_url))
                .header("Authorization", &format!("Bearer {}", self.api_key))
                .send(),
        )
        .await
        .map_err(|_| anyhow::anyhow!("GET /props timed out"))?
        .map_err(|e| anyhow::anyhow!("Failed to get model info: {}", e))?;

        // A 401 here means a foreign llama-server is squatting on the port
        // (e.g. left over from a previous run with a different API key) —
        // surface it as an error so ensure_server_running replaces it
        // instead of reusing an incompatible server.
        let status = response.status();
        let response_text = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            response.text(),
        )
        .await
        .map_err(|_| anyhow::anyhow!("GET /props body read timed out"))?
        .map_err(|e| anyhow::anyhow!("Failed to read response: {}", e))?;
        if !status.is_success() {
            return Err(anyhow::anyhow!("GET /props failed: {}", status));
        }

        // Parse JSON to check reasoning_format and GPU layers
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&response_text) {
            if let Some(reasoning_format) = json["reasoning_format"].as_str() {
                println!(
                    "[Thinking] llama.cpp reasoning format: {}",
                    reasoning_format
                );
                if reasoning_format != "deepseek" {
                    println!(
                        "[Thinking WARNING] reasoning_format is '{}' but expected 'deepseek'",
                        reasoning_format
                    );
                }
            }

            // Extract comprehensive GPU and memory information
            let gpu_layers_requested = self.gpu_layers;
            let gpu_layers_offloaded = json["n_gpu_layers"].as_u64();
            let gpu_backend = json["backend"].as_str();
            let total_layers = json["n_layer"].as_u64();
            let n_slots = json["n_slots"].as_u64();
            let n_ctx_slot = json["n_ctx_slot"].as_u64();

            let requested_str = if gpu_layers_requested == -1 {
                "all (auto)".to_string()
            } else {
                gpu_layers_requested.to_string()
            };
            println!("[GPU API DIAGNOSTICS]");
            println!("  === GPU OFFLOAD ===");
            println!("  Requested GPU layers: {}", requested_str);

            if let Some(offloaded) = gpu_layers_offloaded {
                println!("  Actually offloaded to GPU: {} layers", offloaded);
                if let Some(total) = total_layers {
                    println!("  Total model layers: {}", total);
                    let offload_pct = (offloaded as f64 / total as f64) * 100.0;
                    println!("  Offload percentage: {:.1}%", offload_pct);
                    let cpu_layers = total - offloaded;
                    println!("  Layers on CPU: {}", cpu_layers);
                }
                if offloaded > 0 {
                    println!("  Offload status: Confirmed (GPU active)");
                } else {
                    println!("  Offload status: Running on CPU only");
                }
            } else {
                println!("  Offload status: Unknown (n_gpu_layers not available in /props)");
            }

            if let Some(backend) = gpu_backend {
                println!("  GPU backend: {}", backend);
            } else {
                println!("  GPU backend: Unknown");
            }

            println!("  === MEMORY & SLOTS ===");
            if let Some(slots) = n_slots {
                println!("  Number of slots: {}", slots);
            }
            if let Some(ctx_slot) = n_ctx_slot {
                println!("  Context per slot: {} tokens", ctx_slot);
                if let Some(slots) = n_slots {
                    let total_ctx = ctx_slot * slots;
                    println!(
                        "  Total context capacity: {} tokens ({} slots × {} tokens/slot)",
                        total_ctx, slots, ctx_slot
                    );
                }
            }

            // Extract VRAM/GRAM information if available
            if let Some(vram) = json["vram_total"].as_u64() {
                println!("  Total VRAM: {} MB", vram);
            }
            if let Some(vram_used) = json["vram_used_buffer"].as_u64() {
                println!("  VRAM used (buffer): {} MB", vram_used);
            }
            if let Some(gram) = json["gram_total"].as_u64() {
                println!("  Total RAM (GRAM): {} MB", gram);
            }
            if let Some(gram_used) = json["gram_used_buffer"].as_u64() {
                println!("  RAM used (GRAM): {} MB", gram_used);
            }

            println!("  === CACHE CONFIGURATION ===");
            // Extract cache information
            if let Some(cache_k) = json["cache_type_k"].as_str() {
                println!("  Cache type K: {}", cache_k);
            }
            if let Some(cache_v) = json["cache_type_v"].as_str() {
                println!("  Cache type V: {}", cache_v);
            }

            // Check Flash Attention status
            if let Some(flash_attn) = json["flash_attn"].as_bool() {
                println!(
                    "  Flash Attention: {}",
                    if flash_attn { "enabled" } else { "disabled" }
                );
            }

            println!("======================");
        }

        Ok(response_text)
    }

    /// Get model capabilities from llama.cpp /props endpoint
    /// This provides authoritative capability data from the actually-loaded model
    pub async fn get_server_capabilities(&self) -> Result<Option<ModelCapabilitiesDetailed>> {
        // Props are stable for a given server+model: cache the parsed
        // result so tool-loop iterations don't refetch /props (which
        // embeds the full chat template) on every generation.
        if let Some(cached) = self.capabilities_cache.lock().await.clone() {
            return Ok(Some(cached));
        }
        // Bounded wait: while llama-server is still loading a large model
        // /props can stall for minutes — the file-based fallback in
        // get_model_capabilities answers instantly, so don't block on it.
        let response = self
            .client
            .get(&format!("{}/props", self.base_url))
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .timeout(std::time::Duration::from_secs(4))
            .send()
            .await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                let response_text = resp
                    .text()
                    .await
                    .map_err(|e| anyhow::anyhow!("Failed to read response: {}", e))?;

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&response_text) {
                    println!("[CAPABILITY] Parsing capabilities from /props");
                    if std::env::var("AURALYNE_DEBUG_REQUEST").is_ok() {
                        println!(
                            "[CAPABILITY] Full /props response: {}",
                            serde_json::to_string_pretty(&json).unwrap_or_default()
                        );
                    }

                    // Extract the chat template to check for enable_thinking support
                    let chat_template = json
                        .get("chat_template")
                        .and_then(|t| t.as_str())
                        .unwrap_or("");

                    let template_has_enable_thinking = chat_template.contains("enable_thinking");
                    let template_has_think_token = chat_template.contains("<|think|>")
                        || chat_template.contains("<thought>")
                        || chat_template.contains("thought");
                    let template_has_thought_channel =
                        chat_template.contains("thought") || chat_template.contains("channel");

                    println!(
                        "[CAPABILITY] Chat template length: {} chars",
                        chat_template.len()
                    );
                    println!(
                        "[CAPABILITY] Template has enable_thinking: {}",
                        template_has_enable_thinking
                    );
                    println!(
                        "[CAPABILITY] Template has <think|> token: {}",
                        template_has_think_token
                    );
                    println!(
                        "[CAPABILITY] Template has thought channel: {}",
                        template_has_thought_channel
                    );

                    // Detect thinking capability from reasoning_format
                    let reasoning_format = json["default_generation_settings"]
                        .get("params")
                        .and_then(|p| p.get("reasoning_format"))
                        .and_then(|rf| rf.as_str())
                        .unwrap_or("none");

                    let supports_preserve_reasoning = json["chat_template_caps"]
                        .get("supports_preserve_reasoning")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);

                    // Check if the model has thinking-related tokens in the vocabulary
                    let has_thinking_tokens = json
                        .get("vocab_type")
                        .and_then(|v| v.as_str())
                        .map(|t| t.contains("thinking") || t.contains("reasoning"))
                        .unwrap_or(false);

                    println!("[CAPABILITY] reasoning_format: {}", reasoning_format);
                    println!(
                        "[CAPABILITY] supports_preserve_reasoning: {}",
                        supports_preserve_reasoning
                    );
                    println!("[CAPABILITY] has_thinking_tokens: {}", has_thinking_tokens);

                    // Improved detection: thinking is supported if the template accepts enable_thinking parameter
                    // This is the PRIMARY check - if the template has enable_thinking, it supports thinking
                    // supports_preserve_reasoning is a separate capability for preserving reasoning in history
                    let thinking_supported = template_has_enable_thinking
                        || template_has_think_token
                        || template_has_thought_channel;

                    let thinking = if thinking_supported {
                        let status = if template_has_enable_thinking {
                            CapabilityStatus::Supported // Template explicitly accepts enable_thinking
                        } else if template_has_think_token || template_has_thought_channel {
                            CapabilityStatus::Supported // Template has thinking tokens/channels
                        } else if reasoning_format == "deepseek"
                            || reasoning_format == "qwen"
                            || supports_preserve_reasoning
                        {
                            CapabilityStatus::Supported
                        } else {
                            CapabilityStatus::Unknown
                        };

                        let controllable = template_has_enable_thinking
                            || matches!(reasoning_format, "deepseek" | "qwen")
                            || supports_preserve_reasoning;

                        ThinkingCapability {
                            status,
                            enabled_by_default: false,
                            controllable,
                            has_enable_thinking: template_has_enable_thinking,
                            // Effort levels come from the chat template
                            // itself: Qwen4 enumerates ('xhigh','high',
                            // 'low','off'), gpt-oss takes free-form
                            // low/medium/high. Advertising levels the
                            // template rejects would show a picker whose
                            // selection can never be sent.
                            effort_levels: crate::core::parse_chat_template_thinking(
                                chat_template,
                            )
                            .effort_levels,
                            reason: format!("Template check: enable_thinking={}, <think|>={}, thought_channel={}, reasoning_format={}, supports_preserve_reasoning={}",
                                           template_has_enable_thinking, template_has_think_token, template_has_thought_channel, reasoning_format, supports_preserve_reasoning),
                        }
                    } else {
                        ThinkingCapability {
                            status: CapabilityStatus::Unsupported,
                            enabled_by_default: false,
                            controllable: false,
                            has_enable_thinking: false,
                            effort_levels: vec![],
                            reason: "Template does not contain enable_thinking, <think|>, or thought channel".to_string(),
                        }
                    };

                    // Detect vision capability from modalities.
                    // llama-server reports this either as an object
                    // {"vision": bool, "video": bool, "audio": bool}
                    // or (older builds) as an array of strings.
                    let modalities_obj = json.get("modalities");
                    let has_vision_modality = modalities_obj
                        .and_then(|m| {
                            if let Some(obj) = m.as_object() {
                                Some(
                                    obj.get("vision")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false)
                                        || obj.get("video")
                                            .and_then(|v| v.as_bool())
                                            .unwrap_or(false),
                                )
                            } else {
                                m.as_array().map(|arr| {
                                    arr.iter().filter_map(|v| v.as_str()).any(|s| {
                                        s == "vision" || s == "video" || s == "audio"
                                    })
                                })
                            }
                        })
                        .unwrap_or(false);
                    let modalities_desc = modalities_obj
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| "absent".to_string());

                    let vision = if modalities_obj.is_some() {
                        if has_vision_modality {
                            VisionCapability {
                                status: CapabilityStatus::Supported,
                                requires_mmproj: false,
                                mmproj_available: true,
                                mmproj_path: None,
                                reason: format!("Modalities reported by /props: {}", modalities_desc),
                            }
                        } else {
                            VisionCapability {
                                status: CapabilityStatus::Unsupported,
                                requires_mmproj: false,
                                mmproj_available: false,
                                mmproj_path: None,
                                reason: format!("Modalities reported by /props: {}", modalities_desc),
                            }
                        }
                    } else {
                        // Fallback: check architecture in metadata
                        let architecture = json
                            .get("architecture")
                            .and_then(|a| a.as_str())
                            .unwrap_or("unknown");

                        let known_vision_archs = ["llava", "clip", "siglip", "gemma-vision"];
                        let is_vision_arch = known_vision_archs
                            .iter()
                            .any(|&arch| architecture.contains(arch));

                        if is_vision_arch {
                            VisionCapability {
                                status: CapabilityStatus::Unknown,
                                requires_mmproj: true,
                                mmproj_available: false,
                                mmproj_path: None,
                                reason: format!(
                                    "Architecture {} suggests vision but no modalities in /props",
                                    architecture
                                ),
                            }
                        } else {
                            VisionCapability {
                                status: CapabilityStatus::Unsupported,
                                requires_mmproj: false,
                                mmproj_available: false,
                                mmproj_path: None,
                                reason: format!(
                                    "No modalities in /props, architecture: {}",
                                    architecture
                                ),
                            }
                        }
                    };

                    // Tools capability from chat_template_caps
                    let supports_tools = json["chat_template_caps"]
                        .get("supports_tools")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true); // Default to true if not specified

                    let tools = ToolCapability {
                        status: if supports_tools {
                            CapabilityStatus::Supported
                        } else {
                            CapabilityStatus::Unsupported
                        },
                        reason: if supports_tools {
                            "supports_tools=true in /props".to_string()
                        } else {
                            "supports_tools=false in /props".to_string()
                        },
                    };

                    // /props reports WHETHER vision works but not the
                    // mmproj details — enrich those from GGUF file
                    // detection so the UI can show the projector used.
                    let mut vision = vision;
                    if vision.status == CapabilityStatus::Supported {
                        let file_caps = detect_vision_capability(&self.model_path);
                        vision.requires_mmproj = file_caps.requires_mmproj;
                        vision.mmproj_available = file_caps.mmproj_available;
                        vision.mmproj_path = file_caps.mmproj_path;
                        if vision.reason.is_empty() {
                            vision.reason = file_caps.reason;
                        }
                    }

                    // Use server-reported thinking capability directly (no fallback)
                    let (thinking, thinking_source) = (thinking, "server");

                    let vision_source = "server";
                    let tools_source = "server";

                    println!("[CAPABILITY] Detection results - Vision: {:?} ({}), Thinking: {:?} ({}), Tools: {:?} ({})",
                             vision.status, vision_source, thinking.status, thinking_source, tools.status, tools_source);

                    let caps = ModelCapabilitiesDetailed {
                        vision,
                        thinking,
                        tools,
                    };
                    *self.capabilities_cache.lock().await = Some(caps.clone());
                    Ok(Some(caps))
                } else {
                    println!("[CAPABILITY] Failed to parse /props JSON");
                    Ok(None)
                }
            }
            Ok(resp) => {
                println!("[CAPABILITY] /props returned status {}", resp.status());
                Ok(None)
            }
            Err(e) => {
                println!("[CAPABILITY] Failed to fetch /props: {}", e);
                Ok(None)
            }
        }
    }
}
