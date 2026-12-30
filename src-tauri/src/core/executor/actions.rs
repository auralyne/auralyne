use super::*;

impl ToolExecutor {
    /// Queue a question for the user. No UI yet: the question is stored in
    /// `PENDING_QUESTIONS` (retrievable via the ask_user Tauri commands) and
    /// the model is told to proceed with a stated assumption.
    pub(crate) async fn execute_ask_user(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let question = args
            .get("question")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid question"))?;
        let options: Vec<String> = args
            .get("options")
            .or_else(|| args.get("choices"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        set_pending_question(conv_id, question, options.clone());
        println!("[ASK_USER] conv {} queued question: {}", conv_id, question);

        let opts_note = if options.is_empty() {
            String::new()
        } else {
            format!(" Suggested options: {}.", options.join(" / "))
        };
        Ok(format!(
            "Question sent to the user: \"{}\".{} No answer is available yet — proceed with your best reasonable assumption, state it explicitly in your reply, and continue the task. Do not call ask_user again for the same question.",
            question, opts_note
        ))
    }

    /// Run the project's test suite. Auto-detects the runner from project
    /// files (package.json, Cargo.toml, pyproject, go.mod, pubspec) or uses
    /// an explicit `command` override.
    pub(crate) async fn execute_run_tests(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
        let project_arg = args.get("project").and_then(|v| v.as_str());
        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        let root = PathBuf::from(&project.root_path);
        let command = if let Some(cmd) = args.get("command").and_then(|v| v.as_str()) {
            cmd.to_string()
        } else if root.join("package.json").is_file() {
            "npm test".to_string()
        } else if root.join("Cargo.toml").is_file() {
            "cargo test".to_string()
        } else if root.join("pyproject.toml").is_file()
            || root.join("pytest.ini").is_file()
            || root.join("setup.cfg").is_file()
            || root.join("tests").is_dir()
        {
            "python -m pytest".to_string()
        } else if root.join("go.mod").is_file() {
            "go test ./...".to_string()
        } else if root.join("pubspec.yaml").is_file() {
            "flutter test".to_string()
        } else {
            return Err(anyhow::anyhow!(
                "Could not detect a test runner (no package.json, Cargo.toml, pyproject.toml, go.mod or pubspec.yaml). Pass an explicit 'command' argument instead."
            ));
        };

        let mut run_args = serde_json::json!({
            "command": command,
            "timeout": args.get("timeout").and_then(|v| v.as_u64()).unwrap_or(120),
        });
        if let Some(d) = args.get("working_directory").and_then(|v| v.as_str()) {
            run_args["working_directory"] = serde_json::json!(d);
        }
        if let Some(p) = project_arg {
            run_args["project"] = serde_json::json!(p);
        }
        self.execute_run_command(&run_args, conv_id).await
    }

    /// Return the top-level symbols (functions, classes, ...) of a file
    /// without dumping its whole content — cheap exploration of large files.
    pub(crate) async fn execute_outline_file(&self, args: &serde_json::Value, conv_id: i64) -> Result<String> {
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
            println!("[OUTLINE] Self-heal before outline_file failed: {}", e);
        }

        let full_path = PathBuf::from(&project.root_path).join(relative_path);
        let root = PathBuf::from(&project.root_path);
        let contained = full_path
            .canonicalize()
            .ok()
            .zip(root.canonicalize().ok())
            .map(|(f, r)| f.starts_with(&r))
            .unwrap_or(false);
        if !contained || !full_path.is_file() {
            return Err(anyhow::anyhow!(
                "File not found inside project root: {}",
                relative_path
            ));
        }
        // Check size BEFORE reading: fs::read materializes the whole file,
        // so a multi-GB target would exhaust RAM before the 2MB guard ran.
        let file_size = std::fs::metadata(&full_path)
            .map(|m| m.len())
            .unwrap_or(u64::MAX);
        if file_size > 2 * 1024 * 1024 {
            return Err(anyhow::anyhow!("File too large to outline (>2MB)"));
        }
        let bytes =
            fs::read(&full_path).map_err(|e| anyhow::anyhow!("Failed to read file: {}", e))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(anyhow::anyhow!("File too large to outline (>2MB)"));
        }
        let content = String::from_utf8_lossy(&bytes);
        let ext = full_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string();
        let symbols = extract_symbols(&content, &ext);

        if symbols.is_empty() {
            return Ok(format!(
                "No symbols detected in {} ({} lines).",
                relative_path,
                content.lines().count()
            ));
        }
        let mut out = format!("Symbols in {} ({} found):\n", relative_path, symbols.len());
        for (line, kind, name) in symbols.iter().take(300) {
            out.push_str(&format!("  {}:{} {}\n", line, kind, name));
        }
        if symbols.len() > 300 {
            out.push_str(&format!("... and {} more.\n", symbols.len() - 300));
        }
        out.push_str("Use read_file with line_start/line_end around a symbol to inspect it.");
        Ok(out)
    }

    /// Perform an HTTP request (GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS).
    /// Returns status, content-type and a bounded body. For JSON APIs, pass
    /// a JSON string in `body` plus a Content-Type header.
    pub(crate) async fn execute_http_request(
        &self,
        args: &serde_json::Value,
        _conv_id: i64,
    ) -> Result<String> {
        if !crate::net::is_online() {
            return Err(anyhow::anyhow!(
                "No internet connection — http_request is unavailable while offline."
            ));
        }
        let url_str = args
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid url"))?;
        let parsed = url::Url::parse(url_str)
            .map_err(|e| anyhow::anyhow!("Invalid URL '{}': {}", url_str, e))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(anyhow::anyhow!(
                "Only http:// and https:// URLs are allowed"
            ));
        }
        // Same SSRF guard as the web tools: cloud metadata endpoints and
        // link-local targets are never legitimate model fetches.
        if crate::web::is_blocked_fetch_url(url_str) {
            return Err(anyhow::anyhow!(
                "Blocked URL (metadata/link-local target is not fetchable): {}",
                url_str
            ));
        }

        let method = args
            .get("method")
            .and_then(|v| v.as_str())
            .unwrap_or("GET")
            .to_uppercase();
        let method = match method.as_str() {
            "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" => method,
            other => {
                return Err(anyhow::anyhow!(
                    "Unsupported method '{}'. Allowed: GET POST PUT PATCH DELETE HEAD OPTIONS",
                    other
                ))
            }
        };
        let timeout = args
            .get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(30)
            .min(120);

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(timeout))
            .user_agent("Auralyne/1.0 (+local assistant)")
            // Re-check every redirect hop: a public URL answering 302 to
            // a metadata/link-local target must not be followed.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if crate::web::is_blocked_fetch_url(attempt.url().as_str()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to build HTTP client: {}", e))?;

        let mut req = client.request(
            method
                .parse::<reqwest::Method>()
                .map_err(|e| anyhow::anyhow!("Invalid HTTP method: {}", e))?,
            parsed,
        );

        if let Some(headers) = args.get("headers").and_then(|v| v.as_object()) {
            for (k, v) in headers {
                if let Some(val) = v.as_str() {
                    req = req.header(k.as_str(), val);
                }
            }
        }
        if let Some(body) = args.get("body").and_then(|v| v.as_str()) {
            req = req.body(body.to_string());
        }

        let resp = req
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("HTTP request failed: {}", e))?;
        let status = resp.status();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        // Stream the body with a hard cap: resp.bytes() used to download
        // the ENTIRE response before the 12k display truncation ran — a
        // multi-GB endpoint could exhaust memory on a single tool call.
        const MAX_DOWNLOAD: usize = 48 * 1024;
        let mut body_bytes: Vec<u8> = Vec::new();
        {
            use futures_util::StreamExt;
            let mut stream = resp.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk
                    .map_err(|e| anyhow::anyhow!("Failed to read response body: {}", e))?;
                let room = MAX_DOWNLOAD.saturating_sub(body_bytes.len());
                if room == 0 {
                    break;
                }
                body_bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
            }
        }
        const MAX_BODY: usize = 12_000;
        let body_text = String::from_utf8_lossy(&body_bytes);
        let mut body_out = String::new();
        if body_text.len() > MAX_BODY {
            let mut end = MAX_BODY;
            while !body_text.is_char_boundary(end) {
                end -= 1;
            }
            body_out.push_str(&body_text[..end]);
            body_out.push_str(&format!(
                "\n[... truncated, {} total bytes ...]",
                body_bytes.len()
            ));
        } else {
            body_out.push_str(&body_text);
        }

        Ok(format!(
            "HTTP {} {}\ncontent-type: {}\nbody:\n{}",
            status.as_u16(),
            status.canonical_reason().unwrap_or(""),
            content_type,
            body_out
        ))
    }

    /// Report machine hardware/software info: OS, CPU, RAM (sticks + total),
    /// GPUs with VRAM, disks and system language. Read-only, no arguments.
    pub(crate) async fn execute_get_system_info(
        &self,
        _args: &serde_json::Value,
        _conv_id: i64,
    ) -> Result<String> {
        let mut out = String::new();

        // --- OS ---
        let mut sys = sysinfo::System::new_all();
        sys.refresh_all();
        out.push_str("## Operating System\n");
        out.push_str(&format!("- OS family: {}\n", std::env::consts::OS));
        if let Some(name) = sysinfo::System::name() {
            out.push_str(&format!("- Name: {}\n", name));
        }
        if let Some(long) = sysinfo::System::long_os_version() {
            out.push_str(&format!("- Version: {}\n", long));
        }
        if let Some(ver) = sysinfo::System::os_version() {
            out.push_str(&format!("- OS version: {}\n", ver));
        }
        if let Some(k) = sysinfo::System::kernel_version() {
            out.push_str(&format!("- Kernel: {}\n", k));
        }
        out.push_str(&format!("- Architecture: {}\n", std::env::consts::ARCH));

        // --- CPU ---
        out.push_str("\n## CPU\n");
        if let Some(cpu) = sys.cpus().first() {
            out.push_str(&format!("- Model: {}\n", cpu.brand()));
        }
        out.push_str(&format!("- Logical cores: {}\n", sys.cpus().len()));
        out.push_str(&format!("- Physical cores (approx): {}\n", num_cpus::get()));

        // --- RAM ---
        out.push_str("\n## RAM\n");
        if let Some(mem) = crate::system::system_memory() {
            out.push_str(&format!(
                "- Total: {:.1} GB\n",
                mem.total_phys_bytes as f64 / 1e9
            ));
            out.push_str(&format!(
                "- Available: {:.1} GB\n",
                mem.avail_phys_bytes as f64 / 1e9
            ));
            if let Some(load) = mem.memory_load_percent {
                out.push_str(&format!("- Usage: {}%\n", load));
            }
        } else {
            out.push_str(&format!(
                "- Total: {:.1} GB\n",
                sys.total_memory() as f64 / 1e9
            ));
            out.push_str(&format!(
                "- Available: {:.1} GB\n",
                sys.available_memory() as f64 / 1e9
            ));
        }

        // RAM sticks: Windows via CIM, Linux via dmidecode/sysfs fallback.
        let sticks = ram_sticks_info();
        match &sticks {
            Some(list) if !list.is_empty() => {
                out.push_str(&format!("- Sticks: {} module(s)\n", list.len()));
                for s in list {
                    out.push_str(&format!("  - {}\n", s));
                }
            }
            _ => out.push_str("- Sticks: unknown (not exposed by OS)\n"),
        }

        // --- GPU ---
        out.push_str("\n## GPU\n");
        let gpus = crate::system::detect_gpus();
        if gpus.is_empty() {
            out.push_str("- No GPU detected (or detection unsupported on this OS)\n");
        } else {
            for g in &gpus {
                if g.is_software {
                    continue;
                }
                let vram_gb = g.dedicated_memory_bytes as f64 / 1e9;
                out.push_str(&format!(
                    "- {} ({}) - {:.1} GB VRAM dedicated",
                    g.name, g.vendor, vram_gb
                ));
                if g.shared_memory_bytes > 0 {
                    out.push_str(&format!(
                        ", {:.1} GB shared",
                        g.shared_memory_bytes as f64 / 1e9
                    ));
                }
                out.push('\n');
            }
        }

        // --- Disks ---
        out.push_str("\n## Disks\n");
        let disks = sysinfo::Disks::new_with_refreshed_list();
        for disk in disks.list() {
            let name = disk.name().to_string_lossy();
            let mount = disk.mount_point().to_string_lossy();
            let fs = disk.file_system().to_string_lossy();
            let total = disk.total_space() as f64 / 1e9;
            let avail = disk.available_space() as f64 / 1e9;
            let pct = if total > 0.0 {
                avail / total * 100.0
            } else {
                0.0
            };
            out.push_str(&format!(
                "- {} [{}] at {}: {:.1} GB total, {:.1} GB free ({:.0}% free)\n",
                name, fs, mount, total, avail, pct
            ));
        }

        // --- System language ---
        out.push_str("\n## System language\n");
        match system_language() {
            Some(l) => out.push_str(&format!("- {}\n", l)),
            None => out.push_str("- unknown\n"),
        }

        Ok(out)
    }

    /// Report what Auralyne is (app, creator, stack, modes, tools) plus the
    /// live session context: current mode, model, thinking state, and what is
    /// attached to this conversation (files, projects, paste documents).
    /// Read-only. Optional arg `topic` filters the knowledge base to the
    /// matching section(s); omitted = full knowledge base.
    pub(crate) async fn execute_about_auralyne(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let session = self.session.lock().await.clone();

        let attachments = self
            .db
            .get_attachments_for_conversation(conv_id)
            .unwrap_or_default();
        let projects = self
            .db
            .get_conversation_projects(conv_id)
            .unwrap_or_default();
        let pastes = crate::paste_vault::PasteVault::global()
            .list_for_conversation(self.db.as_ref(), Some(conv_id))
            .unwrap_or_default();
        let conv = self.db.get_conversation(conv_id).ok().flatten();

        let fmt_size = |bytes: i64| -> String {
            let b = bytes.max(0) as f64;
            if b >= 1_048_576.0 {
                format!("{:.1} MB", b / 1_048_576.0)
            } else if b >= 1024.0 {
                format!("{:.1} KB", b / 1024.0)
            } else {
                format!("{} B", bytes.max(0))
            }
        };

        let mut out = String::new();
        out.push_str("# About Auralyne — live session context\n\n");
        out.push_str(&format!("- App: Auralyne v{} (local-first AI chat & coding assistant)\n", env!("CARGO_PKG_VERSION")));
        let autonomy = crate::permissions::PermissionStore::global().get_mode();
        out.push_str(&format!(
            "- Autonomy: {} — {}\n",
            match autonomy {
                crate::permissions::PermissionMode::Ask => "Ask",
                crate::permissions::PermissionMode::Standard => "Smart",
                crate::permissions::PermissionMode::Bypass => "Bypass",
            },
            match autonomy {
                crate::permissions::PermissionMode::Ask => "asks before every sensitive action",
                crate::permissions::PermissionMode::Standard => "acts on its own, asks only for sensitive actions",
                crate::permissions::PermissionMode::Bypass => "full autonomy, never asks",
            }
        ));
        out.push_str(&format!(
            "- Model: {}\n",
            if session.model_name.is_empty() {
                "default (see model picker)".to_string()
            } else {
                session.model_name.clone()
            }
        ));
        out.push_str(&format!(
            "- Thinking mode: {}\n",
            if session.thinking_enabled { "enabled" } else { "disabled" }
        ));
        if let Some(c) = &conv {
            out.push_str(&format!(
                "- Conversation: \"{}\" (id {}, tools {})\n",
                c.title,
                c.id,
                if c.tools_enabled { "enabled" } else { "disabled" }
            ));
        }

        out.push_str("\n## Attached to this conversation\n");
        if attachments.is_empty() && projects.is_empty() && pastes.is_empty() {
            out.push_str("- Nothing attached: no files, no projects, no paste documents.\n");
        }
        if !attachments.is_empty() {
            out.push_str(&format!("- Files ({}):\n", attachments.len()));
            for a in &attachments {
                out.push_str(&format!(
                    "  - {} ({}, {})\n",
                    a.original_name,
                    if a.extension.is_empty() { "file" } else { &a.extension },
                    fmt_size(a.size_bytes)
                ));
            }
        }
        if !projects.is_empty() {
            out.push_str(&format!("- Projects ({}):\n", projects.len()));
            for p in &projects {
                out.push_str(&format!("  - {} → {}\n", p.name, p.root_path));
            }
        }
        if !pastes.is_empty() {
            out.push_str(&format!("- Paste vault documents ({}):\n", pastes.len()));
            for d in &pastes {
                let state = if d.pending {
                    "pending (not yet sent)"
                } else if d.referenced {
                    "attached to messages"
                } else {
                    "in vault"
                };
                out.push_str(&format!(
                    "  - {} — {} lines, {} chars ({})\n",
                    d.filename, d.line_count, d.character_count, state
                ));
            }
        }

        // Knowledge base: full by default, or filtered by `topic`.
        let topic = args
            .get("topic")
            .and_then(|t| t.as_str())
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        out.push_str("\n---\n\n# Auralyne knowledge base\n\n");
        match topic {
            Some(t) => out.push_str(&knowledge_sections_for_topic(AURALYNE_KNOWLEDGE, &t)),
            None => out.push_str(AURALYNE_KNOWLEDGE),
        }

        Ok(out)
    }

    /// Search file contents: matching lines with numbers and optional context.
    /// Literal substring by default; regex when `regex`=true. Skips binary
    /// and oversized files, caps results to protect the context window.
    pub(crate) async fn execute_search_in_files_v2(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid query"))?;
        let path_filter = args.get("path_filter").and_then(|v| v.as_str());
        let extension_filter = args.get("extension_filter").and_then(|v| v.as_str());
        let is_regex = args.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
        let case_sensitive = args
            .get("case_sensitive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let context_lines = args
            .get("context_lines")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(5) as usize;
        let max_results = args
            .get("max_results")
            .and_then(|v| v.as_u64())
            .unwrap_or(50)
            .min(300) as usize;
        let project_arg = args.get("project").and_then(|v| v.as_str());

        let project = crate::edit_engine::resolve_project(self.db.as_ref(), conv_id, project_arg)
            .map_err(|e| anyhow::anyhow!(e))?;

        if let Err(e) =
            crate::commands::project::ensure_project_indexed(self.db.as_ref(), &project).await
        {
            println!("[SEARCH] Self-heal before search failed: {}", e);
        }

        let re = if is_regex {
            let pattern = if case_sensitive {
                query.to_string()
            } else {
                format!("(?i){}", query)
            };
            Some(regex::Regex::new(&pattern).map_err(|e| anyhow::anyhow!("Invalid regex: {}", e))?)
        } else {
            None
        };
        let needle = if case_sensitive {
            query.to_string()
        } else {
            query.to_lowercase()
        };

        let files = self.db.get_project_files(project.id)?;
        const MAX_FILE_BYTES: u64 = 512 * 1024;
        const MAX_OUTPUT_CHARS: usize = 40_000;

        let mut out = String::new();
        let mut match_count = 0usize;
        let mut files_with_matches = 0usize;
        let mut truncated = false;

        'files: for file in files {
            if match_count >= max_results {
                truncated = true;
                break;
            }
            if let Some(filter) = path_filter {
                if !filter.is_empty() && !file.relative_path.replace('\\', "/").contains(filter) {
                    continue;
                }
            }
            if let Some(filter) = extension_filter {
                if !filter.is_empty() && file.extension.as_deref() != Some(filter) {
                    continue;
                }
            }
            let rel = file.relative_path.replace('\\', "/");

            // Format-aware search: documents and databases are searched in
            // their own structure (SQLite columns, spreadsheet cells, extracted
            // document text) instead of a raw byte grep that always misses on
            // binary formats.
            let ext = file
                .extension
                .clone()
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| {
                    std::path::Path::new(&file.relative_path)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_string()
                })
                .to_lowercase();
            if crate::documents::is_document_extension(&ext) {
                // Documents get a larger size budget than the 512 KiB grep
                // cap: databases and PDFs legitimately exceed it.
                const MAX_DOC_BYTES: u64 = 512 * 1024 * 1024;
                if file.size_bytes.map(|s| s as u64).unwrap_or(0) > MAX_DOC_BYTES {
                    continue;
                }
                let full_path = PathBuf::from(&project.root_path).join(&file.relative_path);
                // Index size can be stale — a document that grew past the
                // cap since indexing would be fully extracted to text.
                if std::fs::metadata(&full_path)
                    .map(|m| m.len() > MAX_DOC_BYTES)
                    .unwrap_or(true)
                {
                    continue;
                }
                match crate::documents::universal::search_document_file(
                    &full_path,
                    query,
                    is_regex,
                    case_sensitive,
                    max_results.saturating_sub(match_count),
                ) {
                    Ok(hits) => {
                        let mut file_hits = 0usize;
                        for hit in hits {
                            if match_count >= max_results {
                                truncated = true;
                                break 'files;
                            }
                            match_count += 1;
                            file_hits += 1;
                            if file_hits == 1 {
                                out.push_str(&format!("{}\n", rel));
                            }
                            out.push_str(&format!("  > {}\n", hit));
                            if out.len() > MAX_OUTPUT_CHARS {
                                truncated = true;
                                break 'files;
                            }
                        }
                        if file_hits > 0 {
                            files_with_matches += 1;
                        }
                    }
                    Err(e) => {
                        println!("[SEARCH] Document search skipped {}: {}", rel, e);
                    }
                }
                continue;
            }

            if file.size_bytes.map(|s| s as u64).unwrap_or(0) > MAX_FILE_BYTES {
                continue;
            }
            let full_path = PathBuf::from(&project.root_path).join(&file.relative_path);
            // The index size can be stale (file grew since indexing) or
            // NULL — verify on disk before materializing the bytes.
            if std::fs::metadata(&full_path)
                .map(|m| m.len() > MAX_FILE_BYTES)
                .unwrap_or(true)
            {
                continue;
            }
            let bytes = match fs::read(&full_path) {
                Ok(b) => b,
                Err(_) => continue,
            };
            // Binary heuristic: NUL byte in the first 8 KiB.
            if bytes.iter().take(8192).any(|&b| b == 0) {
                continue;
            }
            let content = String::from_utf8_lossy(&bytes);
            let rel = file.relative_path.replace('\\', "/");
            let lines: Vec<&str> = content.lines().collect();
            let mut file_hits = 0usize;

            for (i, line) in lines.iter().enumerate() {
                let hit = match &re {
                    Some(re) => re.is_match(line),
                    None => {
                        if case_sensitive {
                            line.contains(query)
                        } else {
                            line.to_lowercase().contains(&needle)
                        }
                    }
                };
                if !hit {
                    continue;
                }
                file_hits += 1;
                match_count += 1;

                let ctx_start = i.saturating_sub(context_lines);
                let ctx_end = (i + context_lines).min(lines.len().saturating_sub(1));
                let mut block = String::new();
                if file_hits == 1 {
                    block.push_str(&format!("{}\n", rel));
                }
                for ln in ctx_start..=ctx_end {
                    let marker = if ln == i { ">" } else { " " };
                    block.push_str(&format!("  {} {} | {}\n", marker, ln + 1, lines[ln]));
                }
                if out.len() + block.len() > MAX_OUTPUT_CHARS {
                    truncated = true;
                    break 'files;
                }
                out.push_str(&block);
                if match_count >= max_results {
                    truncated = true;
                    break 'files;
                }
            }
            if file_hits > 0 {
                files_with_matches += 1;
            }
        }

        if match_count == 0 {
            return Ok("No matches found".to_string());
        }
        let mut header = format!(
            "{} match(es) in {} file(s){}:\n",
            match_count,
            files_with_matches,
            if truncated { " (truncated)" } else { "" }
        );
        header.push_str(&out);
        Ok(header)
    }

    /// `search_mcp` — discover MCP connectors (installed + catalog).
    pub(crate) async fn execute_search_mcp(&self, args: &serde_json::Value) -> Result<String> {
        let query = args.get("query").and_then(|v| v.as_str());
        let limit = args.get("limit").and_then(|v| v.as_u64()).map(|v| v as usize);
        let mut out = crate::mcp::meta::search(query, limit).await;
        // Tag each result with the skill(s) that teach driving that
        // connector, and auto-install matching catalog playbooks so the
        // model can actually read them.
        if let Some(results) = out.get_mut("results").and_then(|r| r.as_array_mut()) {
            let mut ids: Vec<String> = Vec::new();
            for r in results.iter() {
                if let Some(id) = r.get("id").and_then(|v| v.as_str()) {
                    if !ids.iter().any(|x| x == id) {
                        ids.push(id.to_string());
                    }
                }
            }
            self.ensure_connector_skills(&ids).await;
            for r in results.iter_mut() {
                if let Some(id) = r.get("id").and_then(|v| v.as_str()).map(str::to_string) {
                    let skills = crate::skills::SkillManager::global()
                        .skills_for_connector(self.db.as_ref(), &id);
                    if !skills.is_empty() {
                        r["skills"] = serde_json::json!(
                            skills.iter().map(|s| s.id.clone()).collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
        Ok(serde_json::to_string_pretty(&out).unwrap_or_else(|_| out.to_string()))
    }

    /// `describe_mcp` — tool list (or one tool's full schema) of a connector.
    pub(crate) async fn execute_describe_mcp(&self, args: &serde_json::Value) -> Result<String> {
        let connector = args
            .get("connector")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid connector"))?;
        let tool = args.get("tool").and_then(|v| v.as_str());
        self.ensure_connector_skills(&[connector.to_string()]).await;
        let out = crate::mcp::meta::describe(connector, tool).await?;
        let mut text = serde_json::to_string_pretty(&out).unwrap_or_else(|_| out.to_string());
        if let Some(hint) = self.mcp_skill_hint(connector) {
            text.push_str(&format!("\n\n{}", hint));
        }
        Ok(text)
    }

    /// `call_mcp_tool` — execute a connector tool through the shared
    /// sensitive-operation approval gate.
    pub(crate) async fn execute_call_mcp_tool(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let connector = args
            .get("connector")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid connector"))?;
        let tool = args
            .get("tool")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing or invalid tool"))?;
        // `arguments` is normally an object; tolerate a JSON-encoded
        // string since small models sometimes emit it that way.
        let mut arguments = match args.get("arguments").cloned().unwrap_or_else(|| serde_json::json!({})) {
            serde_json::Value::String(s) => {
                serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s))
            }
            v => v,
        };
        let tool_l = tool.to_lowercase();
        let is_code_tool = tool_l.contains("code")
            || tool_l.contains("exec")
            || tool_l.contains("script");
        // Blender code pre-flight: small models mangle bpy snippets in a
        // small set of predictable ways (bPy casing, merged statements,
        // primitive ops without _add, unlink= kwarg…). Repair the safe
        // subset locally instead of burning a Blender round-trip on a
        // guaranteed SyntaxError/AttributeError.
        let mut repair_note: Option<String> = None;
        let is_blender_code = tool_l.contains("execute_blender_code")
            || (connector.to_lowercase().contains("blender") && is_code_tool);
        if is_blender_code {
            if let Some(code) = arguments.get("code").and_then(|c| c.as_str()) {
                let repaired = crate::mcp::blender_repair::repair(code);
                if repaired.code != code {
                    println!(
                        "[MCP] Auto-repaired blender code before dispatch: {:?}",
                        repaired.fixes
                    );
                    repair_note = Some(format!(
                        "[auto-fixed before execution: {}]",
                        repaired.fixes.join(", ")
                    ));
                    arguments["code"] =
                        serde_json::Value::String(repaired.code);
                }
            }
        } else if is_code_tool {
            // Non-Blender code tools (execute_*_code, run_script…): same
            // bracket sanity pass — closes unclosed/mismatched brackets
            // before the snippet reaches the target runtime. The scanner is
            // Python-oriented, so skip tools that plainly run another
            // language: `//` comments, template literals or `#`-less
            // strings would produce phantom brackets and corrupt the code.
            let non_python_code = [
                "javascript", "typescript", "node", "shell", "bash",
                "powershell", "lua", "ruby", "perl",
            ]
            .iter()
            .any(|k| tool_l.contains(k));
            if !non_python_code {
                if let Some(code) = arguments.get("code").and_then(|c| c.as_str()) {
                    let bal = crate::codefix::balance(code);
                    if bal.code != code {
                        println!(
                            "[MCP] Auto-balanced brackets in {} code: {:?}",
                            tool, bal.fixes
                        );
                        repair_note = Some(format!(
                            "[auto-fixed before execution: {}]",
                            bal.fixes.join(", ")
                        ));
                        arguments["code"] =
                            serde_json::Value::String(bal.code);
                    }
                }
            }
        }
        self.ensure_connector_skills(&[connector.to_string()]).await;
        let result = crate::mcp::meta::call(connector, tool, &arguments, conv_id).await;
        // Local models often emit malformed Python into execute_*_code
        // tools (merged statements, wrong bpy API names, bad casing).
        // Match the specific failure and hand back the exact correction —
        // weak models rarely follow a "go read a skill" pointer, so the
        // fix must be in the error itself.
        let mut result_text = match &result {
            Ok(s) => s.clone(),
            Err(e) => format!("Error: {}", e),
        };
        if let Some(note) = &repair_note {
            result_text = format!("{}\n{}", note, result_text);
        }
        let err_l = result_text.to_lowercase();
        let code_error_hint = if !is_code_tool {
            None
        } else {
            // Targeted remediation first — the exact API fact that was wrong.
            let specific = if err_l.contains("could not be found")
                && err_l.contains("operator")
            {
                Some(
                    "The bpy.ops name does not exist in this Blender version. \
                     Valid mesh primitives (Blender 5.x): bpy.ops.mesh.primitive_cube_add, \
                     primitive_uv_sphere_add, primitive_ico_sphere_add, primitive_cylinder_add, \
                     primitive_cone_add, primitive_torus_add, primitive_monkey_add, \
                     primitive_grid_add, primitive_plane_add, primitive_circle_add, \
                     primitive_quad_sphere_add — every one ends in _add. Retry with an exact name."
                        .to_string(),
                )
            } else if err_l.contains("bpyopfunction") || err_l.contains("not iterable") {
                Some(
                    "bpy.ops.* operators are NOT iterable — never loop over them. \
                     Call them directly: bpy.ops.mesh.primitive_cube_add(size=2)."
                        .to_string(),
                )
            } else if err_l.contains("blenddataobjects.remove")
                || err_l.contains("required parameter \"object\"")
                || err_l.contains("invalid keyword argument")
            {
                Some(
                    "bpy.data.objects.remove signature is remove(object, do_unlink=True) — \
                     pass the OBJECT, not its name: bpy.data.objects.remove(ob, do_unlink=True)."
                        .to_string(),
                )
            } else if err_l.contains("'bpy' is not defined")
                || err_l.contains("name 'bpy'")
                || err_l.contains("bpy')")
            {
                Some(
                    "The module is `bpy` all-lowercase — `bPy`, `Bpy`, `by` are NameErrors. \
                     Always start with `import bpy`."
                        .to_string(),
                )
            } else if err_l.contains("poll() failed") || err_l.contains("poll failed") {
                Some(
                    "A bpy.ops call failed its poll() check — Blender is probably in \
                     Edit/Paint/Sculpt mode. Start the script with: \
                     if bpy.context.object and bpy.context.object.mode != 'OBJECT': \
                     bpy.ops.object.mode_set(mode='OBJECT')"
                        .to_string(),
                )
            } else {
                None
            };
            // Generic parse-failure path: point at the modeling sub-skill.
            let skill_pick = (err_l.contains("syntaxerror")
                || err_l.contains("taberror")
                || err_l.contains("indentationerror"))
            .then(|| {
                let skills = crate::skills::SkillManager::global()
                    .skills_for_connector(self.db.as_ref(), connector);
                skills.iter().find_map(|s| {
                    let pick = s
                        .subskills
                        .iter()
                        .find(|c| {
                            let c = c.to_lowercase();
                            c.contains("model") || c.contains("code") || c.contains("exec")
                        })
                        .cloned()
                        .or_else(|| s.subskills.first().cloned())
                        .unwrap_or_else(|| s.id.clone());
                    Some(format!(
                        "[Hint] That code failed to parse inside the target app. Load skill '{}' (or its sub-skills via list_subskills) for language/API correctness rules, rewrite the script cleanly — spaces only, ONE statement per line, no truncated lines — and retry once.",
                        pick
                    ))
                })
            })
            .flatten();
            match (specific, skill_pick) {
                (Some(s), Some(k)) => Some(format!("{}\n{}", s, k)),
                (Some(s), None) => Some(s),
                (None, k) => k,
            }
        };
        // Missing-target path remediation: weak models mangle absolute
        // paths (wrong separators, doubled/dropped spaces). When the MCP
        // tool reports the target does not exist, match the argument's
        // basename against the linked project index and hand back the
        // exact absolute path to retry with.
        let path_hint = if err_l.contains("does not exist")
            || err_l.contains("enoent")
            || err_l.contains("target_unavailable")
            || err_l.contains("no such file")
        {
            self.mcp_missing_path_hint(&arguments, conv_id).await
        } else {
            None
        };
        let code_error_hint = match (code_error_hint, path_hint) {
            (Some(a), Some(b)) => Some(format!("{}\n\n{}", a, b)),
            (a, b) => a.or(b),
        };
        // Consecutive-failure circuit breaker: weak models retry
        // near-identical scripts dozens of times (observed: 972 calls,
        // ~50% errors on one conversation). The identical-call detector
        // only catches exact repeats; count error streaks per
        // (conversation, tool) and inject an escalating
        // stop-and-simplify nudge into the result itself.
        let streak_guard = if is_code_tool {
            let failed = result.is_err()
                || result_text.starts_with("Error")
                || result_text.contains("Error executing code");
            code_error_streak_bump(conv_id, tool, failed)
        } else {
            None
        };
        let mut body = match (self.mcp_skill_hint(connector), code_error_hint) {
            (Some(hint), Some(err)) => format!("{}\n\n{}\n\n{}", result_text, hint, err),
            (Some(hint), None) => format!("{}\n\n{}", result_text, hint),
            (None, Some(err)) => format!("{}\n\n{}", result_text, err),
            (None, None) => {
                if streak_guard.is_none() {
                    return result;
                }
                result_text.clone()
            }
        };
        if let Some(g) = streak_guard {
            body.push_str("\n\n");
            body.push_str(&g);
        }
        Ok(body)
    }

    /// When an MCP tool reports a missing target (ENOENT / "does not
    /// exist"), the model usually mangled an absolute path — wrong
    /// separators, doubled or dropped spaces. Recover by matching the
    /// path-like argument's basename against the linked project index
    /// and return the exact absolute path(s) to retry with.
    async fn mcp_missing_path_hint(
        &self,
        arguments: &serde_json::Value,
        conv_id: i64,
    ) -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        if let serde_json::Value::Object(map) = arguments {
            for (k, v) in map {
                let kl = k.to_lowercase();
                if v.is_string()
                    && (kl.contains("path")
                        || kl.contains("file")
                        || kl.contains("dir")
                        || kl.contains("target"))
                {
                    if let Some(s) = v.as_str() {
                        candidates.push(s.to_string());
                    }
                }
            }
        }
        for cand in candidates {
            let cand = cand.trim();
            if cand.is_empty() {
                continue;
            }
            let base = cand
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(cand)
                .to_string();
            if base.is_empty() {
                continue;
            }
            let project = match crate::edit_engine::resolve_project(
                self.db.as_ref(),
                conv_id,
                None,
            ) {
                Ok(p) => p,
                Err(_) => return None,
            };
            let files = match self.db.get_project_files(project.id) {
                Ok(f) => f,
                Err(_) => return None,
            };
            let matches: Vec<String> = files
                .iter()
                .filter(|f| {
                    let rel = f.relative_path.replace('\\', "/");
                    rel.rsplit('/').next() == Some(base.as_str())
                })
                .map(|f| {
                    std::path::Path::new(&project.root_path)
                        .join(f.relative_path.replace('\\', "/"))
                        .display()
                        .to_string()
                })
                .collect();
            match matches.len() {
                1 => {
                    return Some(format!(
                        "[Hint] The path '{}' does not exist. The project contains exactly one file named '{}'. Retry with this exact absolute path, copied character by character: {}",
                        cand, base, matches[0]
                    ));
                }
                n if n > 1 => {
                    let list = matches
                        .iter()
                        .take(5)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    return Some(format!(
                        "[Hint] The path '{}' does not exist. Files named '{}' in the project:\n  {}\nRetry with the exact absolute path.",
                        cand, base, list
                    ));
                }
                _ => {}
            }
        }
        None
    }

    /// One-line hint appended to MCP tool results when a skill teaches
    /// how to drive the connector — the model is expected to read_skill
    /// it before complex work.
    fn mcp_skill_hint(&self, connector_id: &str) -> Option<String> {
        let skills = crate::skills::SkillManager::global()
            .skills_for_connector(self.db.as_ref(), connector_id);
        if skills.is_empty() {
            return None;
        }
        let ids: Vec<String> = skills.iter().take(3).map(|s| format!("'{}'", s.id)).collect();
        Some(format!(
            "[Skills] Connector '{}' has usage skill(s) {} — read_skill / list_subskills to load the playbook BEFORE complex or repeated work on it.",
            connector_id,
            ids.join(", ")
        ))
    }

    /// Auto-install skills-catalog playbooks matching the given MCP
    /// connectors (tag/id match), once per connector per session, so the
    /// hints above always point at something readable. Bundled skills
    /// (e.g. blender-mcp) need no install and match directly.
    async fn ensure_connector_skills(&self, connector_ids: &[String]) {
        use std::collections::HashSet;
        use std::sync::{Mutex, OnceLock};
        static ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        let attempted = ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()));
        let cat = crate::skills::catalog::SkillsCatalog::global();
        let mgr = crate::skills::SkillManager::global();
        let (entries, _) = cat.load().await;
        if entries.is_empty() {
            return;
        }
        let mut installed: HashSet<String> = mgr
            .list_summaries(self.db.as_ref())
            .map(|v| v.into_iter().map(|s| s.id).collect())
            .unwrap_or_default();
        for cid in connector_ids {
            let cid_l = cid.trim().to_lowercase();
            if cid_l.is_empty() {
                continue;
            }
            {
                let mut guard = attempted.lock().unwrap();
                if !guard.insert(cid_l.clone()) {
                    continue;
                }
            }
            let mut done = 0;
            for e in entries.iter() {
                if done >= 2 {
                    break;
                }
                if installed.contains(&e.id) {
                    continue;
                }
                if !crate::skills::tools::connector_skill_match(&e.id, &e.tags, &cid_l) {
                    continue;
                }
                if cat.install(mgr, self.db.as_ref(), &e.id, false).await.is_ok() {
                    installed.insert(e.id.clone());
                    done += 1;
                }
            }
        }
    }

    /// `search_tools` — discover REAL registered tools that are not in
    /// the model's current schema list. Reads the shared registry so the
    /// answer can never contain invented tool names.
    pub(crate) async fn execute_search_tools(&self, args: &serde_json::Value) -> Result<String> {
        let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
        Ok(crate::core::tool_filter::search_tools(query, limit))
    }

    /// `call_tool` — execute any registered tool by name, including ones
    /// hidden from the current schema list. Forwards to `execute_by_name`
    /// so tool_prefs, argument normalization and every per-tool
    /// permission gate apply exactly as for a directly listed call.
    pub(crate) async fn execute_call_tool(
        &self,
        args: &serde_json::Value,
        conv_id: i64,
    ) -> Result<String> {
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("call_tool requires a non-empty 'name'"))?;

        // Guard rails: no self-recursion, and MCP connector tools keep
        // their dedicated path (connector resolution + approval gate).
        if name == "call_tool" || name == "search_tools" {
            return Err(anyhow::anyhow!(
                "'{}' cannot be invoked through call_tool — it is already directly available",
                name
            ));
        }
        if name.starts_with("mcp__") {
            return Err(anyhow::anyhow!(
                "'{}' is an MCP connector tool — use call_mcp_tool with connector + tool instead",
                name
            ));
        }

        // `arguments` is normally an object; tolerate a JSON-encoded
        // string since small models sometimes emit it that way.
        let arguments = match args.get("arguments").cloned().unwrap_or_else(|| serde_json::json!({})) {
            serde_json::Value::String(s) => s,
            v => serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_string()),
        };

        // Sticky exposure: once the model needed this tool, keep its
        // schema in subsequent requests instead of re-discovering it.
        crate::core::tool_filter::activate_tool(&name);
        println!("[TOOLS] call_tool -> {} (activated)", name);
        // Boxed: execute_by_name -> execute_call_tool -> execute_by_name
        // is a genuine recursion cycle for the async state machine.
        Box::pin(self.execute_by_name(&name, &arguments, conv_id)).await
    }

    pub async fn execute_by_name(
        &self,
        tool_name: &str,
        arguments: &str,
        conv_id: i64,
    ) -> Result<String> {
        println!("[TOOLS] Executing tool by name: {}", tool_name);

        // Tools the user disabled in the composer Tools sheet are rejected
        // here too — the model never sees them, but a stale/hallucinated
        // call from older history must not bypass the toggle.
        if !crate::tool_prefs::is_tool_enabled(tool_name) {
            return Err(anyhow::anyhow!(
                "Tool '{}' is disabled in the Tools settings",
                tool_name
            ));
        }

        // Parse arguments
        let args_json: serde_json::Value = serde_json::from_str(arguments)
            .unwrap_or_else(|_| serde_json::json!({"raw": arguments}));
        // Content args may arrive as an array of lines (models use this to
        // avoid escaping '\n' inside JSON strings) - join them here as well
        // so every caller path is covered, not only the chat dispatch.
        let args_json = crate::commands::message::normalize_line_array_args(
            tool_name,
            Some(&args_json),
        )
        .unwrap_or(args_json);

        match tool_name {
            "list_files" => self.execute_list_files(&args_json, conv_id).await,
            "read_file" => self.execute_read_file(&args_json, conv_id).await,
            "write_file" => self.execute_write_file(&args_json, conv_id).await,
            "edit_file" => self.execute_edit_file(&args_json, conv_id).await,
            "run_command" => self.execute_run_command(&args_json, conv_id).await,
            "search_in_files" => self.execute_search_in_files_v2(&args_json, conv_id).await,
            "find_files" => self.execute_find_files(&args_json, conv_id).await,
            "ask_user" => self.execute_ask_user(&args_json, conv_id).await,
            "run_tests" => self.execute_run_tests(&args_json, conv_id).await,
            "outline_file" => self.execute_outline_file(&args_json, conv_id).await,
            "http_request" => self.execute_http_request(&args_json, conv_id).await,
            "get_system_info" => self.execute_get_system_info(&args_json, conv_id).await,
            "about_auralyne" => self.execute_about_auralyne(&args_json, conv_id).await,
            "create_directory" => self.execute_create_directory(&args_json, conv_id).await,
            "delete_path" => self.execute_delete_path(&args_json, conv_id).await,
            "list_file_versions" => self.execute_list_file_versions(&args_json, conv_id).await,
            "restore_file_version" => self.execute_restore_file_version(&args_json, conv_id).await,
            "list_deleted_files" => self.execute_list_deleted_files(&args_json, conv_id).await,
            "restore_deleted_file" => self.execute_restore_deleted_file(&args_json, conv_id).await,
            "search_mcp" => self.execute_search_mcp(&args_json).await,
            "describe_mcp" => self.execute_describe_mcp(&args_json).await,
            "call_mcp_tool" => self.execute_call_mcp_tool(&args_json, conv_id).await,
            "search_tools" => self.execute_search_tools(&args_json).await,
            "call_tool" => self.execute_call_tool(&args_json, conv_id).await,
            "internet_search" => Ok(format!(
                "Internet search tool executed with arguments: {}",
                arguments
            )),
            "open_webpage" => Ok(format!(
                "Open webpage tool executed with arguments: {}",
                arguments
            )),
            // Plugin tools (scripted tools installed from the marketplace),
            // then MCP tools (mcp__<connector>__<tool>).
            _ => match crate::plugins::tools::maybe_execute(
                self.db.as_ref(),
                conv_id,
                tool_name,
                &args_json,
            )
            .await
            {
                Some(res) => res,
                None => match crate::mcp::runtime::maybe_execute(tool_name, &args_json, conv_id).await {
                    Some(res) => res,
                    None => Err(anyhow::anyhow!(
                        "Tool '{}' is not registered or has no executor",
                        tool_name
                    )),
                },
            },
        }
    }
}

impl Default for ToolExecutor {
    fn default() -> Self {
        Self::new(
            Arc::new(Database::new(PathBuf::from(":memory:")).unwrap()),
            Arc::new(TokioMutex::new(SessionContext::default())),
        )
    }
}

/// Per-(conversation, tool) counter of consecutive code-tool failures.
/// Returns an escalating "stop and simplify" guard message once the streak
/// reaches 3; resets on any success.
fn code_error_streak_bump(conv_id: i64, tool: &str, failed: bool) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static STREAKS: OnceLock<Mutex<HashMap<(i64, String), u32>>> = OnceLock::new();
    let map = STREAKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (conv_id, tool.to_string());
    let mut g = map.lock().unwrap();
    if !failed {
        g.remove(&key);
        return None;
    }
    let n = {
        let entry = g.entry(key).or_insert(0);
        *entry += 1;
        *entry
    };
    if n < 3 {
        return None;
    }
    Some(format!(
        "[Loop guard] {} consecutive failures on '{}'. STOP retrying variants of the same script. \
         Write a MINIMAL version first (one primitive, e.g. bpy.ops.mesh.primitive_cube_add), confirm it \
         executes, then extend step by step. If you are unsure of an API name, load the connector's \
         modeling skill with read_skill BEFORE the next attempt.",
        n, tool
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Database, SessionContext};
    use crate::permissions::{PermissionMode, PermissionStore};
    use serde_json::json;
    use std::sync::Arc;
    use tokio::sync::Mutex as TokioMutex;

    struct TestProject {
        _root: std::path::PathBuf,
        _db_dir: std::path::PathBuf,
        db: Arc<Database>,
        conv_id: i64,
    }

    impl TestProject {
        fn new(tag: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "auralyne_tooltest_{}_{}",
                tag,
                std::process::id()
            ));
            let root = base.join("project");
            let db_dir = base.join("db");
            std::fs::create_dir_all(&root).unwrap();
            std::fs::create_dir_all(&db_dir).unwrap();
            let db = Arc::new(Database::new(db_dir.join("test.db")).unwrap());
            let conv_id = db.create_conversation("test", "test-model").unwrap();
            let project_id = db
                .create_project("testproj", root.to_str().unwrap())
                .unwrap();
            db.link_project_to_conversation(conv_id, project_id)
                .unwrap();
            Self { _root: root, _db_dir: db_dir, db, conv_id }
        }

        fn executor(&self) -> ToolExecutor {
            ToolExecutor::new(
                self.db.clone(),
                Arc::new(TokioMutex::new(SessionContext::default())),
            )
        }
    }

    #[tokio::test]
    async fn write_file_accepts_line_array_content() {
        PermissionStore::global().set_mode(PermissionMode::Bypass);
        let tp = TestProject::new("array");
        let ex = tp.executor();
        let args = json!({
            "relative_path": "gen/gen.py",
            "content": ["import os", "", "def main():", "    print('ok')"]
        });
        let res = ex
            .execute_by_name("write_file", &args.to_string(), tp.conv_id)
            .await
            .expect("write_file should succeed with array content");
        assert!(res.contains("written"), "unexpected result: {}", res);
        let written = std::fs::read_to_string(
            tp._root.join("gen").join("gen.py"),
        )
        .unwrap();
        assert_eq!(written, "import os\n\ndef main():\n    print('ok')");
    }

    #[tokio::test]
    async fn write_file_still_accepts_plain_string_content() {
        PermissionStore::global().set_mode(PermissionMode::Bypass);
        let tp = TestProject::new("string");
        let ex = tp.executor();
        let args = json!({
            "relative_path": "plain.txt",
            "content": "a\nb\nc"
        });
        let res = ex
            .execute_by_name("write_file", &args.to_string(), tp.conv_id)
            .await
            .expect("write_file should succeed with string content");
        assert!(res.contains("written"), "unexpected result: {}", res);
        assert_eq!(
            std::fs::read_to_string(tp._root.join("plain.txt")).unwrap(),
            "a\nb\nc"
        );
    }

    #[tokio::test]
    async fn edit_file_accepts_line_array_new_string() {
        PermissionStore::global().set_mode(PermissionMode::Bypass);
        let tp = TestProject::new("edit");
        std::fs::write(tp._root.join("app.py"), "x = 1\ny = 2\n").unwrap();
        let ex = tp.executor();
        let args = json!({
            "relative_path": "app.py",
            "operation": "replace",
            "old_string": "y = 2",
            "new_string": ["y = 2", "z = 3"]
        });
        let res = ex
            .execute_by_name("edit_file", &args.to_string(), tp.conv_id)
            .await
            .expect("edit_file should succeed with array new_string");
        assert!(!res.starts_with("Error"), "edit failed: {}", res);
        assert_eq!(
            std::fs::read_to_string(tp._root.join("app.py")).unwrap(),
            "x = 1\ny = 2\nz = 3\n"
        );
    }
}
