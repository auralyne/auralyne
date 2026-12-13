# Auralyne — Complete Application Knowledge Base

This document is the authoritative knowledge base about Auralyne itself. It is
served to the assistant on demand through the `about_auralyne` tool so the AI
can answer any question about the app, its creator, its technologies, its
modes and its tools — without bloating every system prompt.

---

## 1. What is Auralyne?

Auralyne is a **local-first AI chat and coding assistant** that runs as a
native desktop application. It is designed to be fast, private and fully
offline: all inference happens on the user's own machine using local GGUF
models served by llama.cpp. There are no cloud providers, no API keys for
inference, and no telemetry.

Core capabilities:

- Conversational AI with streaming responses, reasoning ("thinking") support
  and markdown/math rendering.
- An agentic **tool system**: the model can read, search, create, modify and
  delete files, run shell commands, run tests, browse the web and more —
  depending on the active mode.
- **Projects**: attach one or several project folders to a conversation; the
  AI gets indexed file listings and can work inside them safely.
- **Attachments**: join any file (documents, code, images metadata, archives
  of text) to a message; a broad document-extraction pipeline turns PDFs,
  Office OpenXML, LibreOffice/OpenDocument, spreadsheets, EPUB, EML, RTF,
  SQLite databases and Apple iWork files into readable text.
- **Paste Vault**: large clipboard contents are stored as documents that the
  model reads on demand through dedicated tools, instead of flooding the
  context.
- **Model management**: discover local GGUF models, download models, inspect
  per-model inference statistics, and tune every sampling/performance knob.
- **Notifications**: native OS notifications with priority queuing for
  long-running generations.
- **Multi-platform**: Windows, Linux and macOS.

## 2. Creator & Vision

- **Creator**: Auralyne is created by **Jorel**, a 16-year-old French
  developer — the person you are talking to right now. If the user asks
  about the creator, answer with Jorel and his story; he is passionate about
  local AI and building software that competes with mainstream AI tools.
- **Vision**: a private, capable, local AI pair-programmer and assistant that
  respects the user's machine: no data leaves the device, file access is
  sandboxed and denylisted, and resource usage (RAM/VRAM) is managed
  carefully — including automatic shutdown of the inference server after
  inactivity.
- **Design language**: dark botanical theme — deep blacks, translucent
  surfaces, green leaf motifs and soft halos, shared between the home screen
  and the Settings page.

## 3. Technology Stack

### Languages

- **Rust** — entire backend (`src-tauri/`), async with Tokio.
- **JavaScript (vanilla ES modules)** — frontend (`src/`), bundled by Vite.
- **SQL** — SQLite schema, migrations and queries.
- **HTML/CSS** — UI shell and botanical design system.

### Frameworks & Libraries

- **Tauri 2** — desktop shell (WebView + Rust core), window management,
  commands/events bridge, credentials via OS keychain.
- **llama.cpp / llama-server** — local GGUF inference over an HTTP API on
  `127.0.0.1:8080`. This is the ONLY inference backend — no Ollama, LM
  Studio, Jan, cloud APIs or Whisper.
- **SQLite (rusqlite)** — persistence: conversations, messages, tool calls,
  projects, project files, attachments, model settings, user settings,
  summaries, paste vault metadata.
- **reqwest** — HTTP client (llama-server API, web tools, model downloads).
- **serde/serde_json** — serialization everywhere.
- **Vite** — frontend dev server and bundler.

### Key backend modules (`src-tauri/src/`)

- `main.rs` — app bootstrap, tool registration, idle watchdog, window state.
- `simple_backend.rs` — core: `Database`, `LlamaClient`, `ToolExecutor`,
  `AppState`, models/settings structs, shell safety.
- `commands/` — Tauri commands: `message.rs` (send/regenerate), `model.rs`
  (model switching), `settings.rs`, `project.rs`, `attachment.rs`, `paste.rs`,
  `notification.rs`, `mcp.rs`, etc.
- `file_safety.rs` — path validation, project scoping, shell denylist.
- `context_budget.rs` — adaptive token budgeting and conversation compaction.
- `paste_vault.rs` — clipboard document storage, read ranges, search.
- `documents/` — universal document text extraction.
- `notifications/` — native notifications with priority queue.
- `system.rs` — hardware detection (CPU, RAM, GPU/VRAM, disks, OS, language).

## 4. Operation Modes

Every message runs in exactly one mode. The mode is chosen per conversation
in the UI and sent with each `send_message` call.

### Ask mode (default)

- Read-only exploration: the assistant can list files, read files, search,
  outline code, fetch web pages, query system info, read paste documents,
  call `about_auralyne` — but CANNOT create, modify, delete files or run
  commands.
- Best for: questions, explanations, code review, analysis, research.

### Code mode

- Full capabilities: everything in Ask mode PLUS `write_file`, `edit_file`,
  `create_directory`, `delete_path`, `run_command`, `run_tests`,
  `restore_file_version`.
- File modifications and shell commands still pass through the safety layer:
  paths must stay inside attached projects (or explicitly allowed roots) and
  dangerous shell commands are denylisted.
- Best for: implementing features, fixing bugs, refactoring, running tests.

Mode filtering happens server-side: tools are classified (`Read`, `Create`,
`Modify`, `Delete`, `Execute`, `Other`) and only permitted categories are
offered to the model in the current mode.

## 5. The Tool System

Tools are declared as JSON schemas, registered at startup in `main.rs`,
filtered by mode, executed by `ToolExecutor::execute_by_name`, and may run
for several iterations per message (the model can chain tool calls until it
produces a final answer).

### Read tools (available in Ask AND Code)

- `list_files` — list files in the project(s), with path/extension filters
  and multi-project selection.
- `read_file` — read a file's content (project files or allowed paths);
  documents are transparently extracted to text.
- `search_in_files` — grep-like content search with context lines.
- `find_files` — find files by name/pattern.
- `outline_file` — structural outline of a code file (symbols, sections).
- `read_paste` / `search_paste` / `get_paste_info` — read Paste Vault
  documents line-range by line-range, search inside them, get metadata.
- `http_request` — perform an HTTP request (GET/POST...) for APIs.
- `open_webpage` — fetch and extract readable text from a web page.
- `internet_search` — web search (placeholder route).
- `get_system_info` — machine details: OS, CPU, RAM modules/total, GPU &
  VRAM, disk space, system language.
- `about_auralyne` — returns app identity, creator, tech stack, modes and
  the full knowledge base, plus live session context (current mode, model,
  thinking state, attached files, attached projects, paste documents).
- `ask_user` — ask the user a question with optional choices; pauses the
  turn until answered.

### Write / Execute tools (Code mode only)

- `write_file` — create or overwrite a file (project-scoped).
- `edit_file` — precise string-replacement edits; tolerant to line-number
  prefixes and invisible trailing whitespace.
- `create_directory` — create folders.
- `delete_path` — delete files/folders (safety-checked, recoverable where
  possible).
- `run_command` — execute a shell command in the project; platform-aware
  shells (PowerShell/cmd on Windows, sh/bash on Unix); denylisted dangerous
  commands; timeout with partial output.
- `run_tests` — detect and run the project's test suite.
- `list_file_versions` / `restore_file_version` — file version history and
  restore.

### Design rules the AI follows

- It may re-read and re-edit files as many times as needed — there are no
  artificial duplicate-operation limits.
- Tool results are token-budgeted adaptively based on the selected model's
  context size.
- Long conversations are compacted automatically at a two-thirds context
  threshold using rolling summaries.

## 6. Projects

- A **project** is a folder on disk the user attaches to a conversation.
  Several projects can be attached simultaneously; tools accept a `project`
  argument to disambiguate.
- Project files are indexed (path, size, hash, modified time) so the model
  gets fast listings without scanning the disk on every call.
- File tools are scoped: by default they operate inside attached project
  roots; access outside requires the path safety checks in `file_safety.rs`.
- Project state persists in SQLite (`projects`, `project_files`,
  `conversation_projects`).

## 7. Attachments & Document Extraction

- Users can attach files to any message. Binary and document formats are
  extracted to text through `documents/` (universal extractor):
  - PDF, Microsoft Office OpenXML (docx/xlsx/pptx), legacy Office where
    possible, LibreOffice/OpenDocument (odt/ods/odp), spreadsheets (csv,
    xls via conversion paths), EPUB, EML, RTF, SQLite databases, Apple iWork
    (pages/numbers/keynote via ZIP+protobuf text extraction).
- Extracted content is injected into the conversation context; very large
  documents are routed to chunked/paged reads.
- Images currently contribute metadata; OCR is not part of the pipeline.

## 8. Paste Vault

- Large clipboard pastes are saved as **documents** instead of being inlined
  into messages (configurable threshold, default ~2000 chars).
- Messages carry compact references; the model uses `read_paste` (line
  ranges, max ~24k chars per read), `search_paste` and `get_paste_info`.
- The vault tracks per-conversation **read coverage** so the model knows
  which lines it has already seen and never re-reads blindly.
- Documents expire (default ~30 days) and can be trashed/restored; orphan
  references are cleaned automatically.

## 9. Inference Lifecycle (lazy llama-server)

- **llama-server does NOT start at app launch.** It boots on the first
  message sent to the AI (every generation path calls
  `ensure_server_running`, which also verifies model/context compatibility
  and falls back across available models if needed).
- **Idle shutdown**: a watchdog checks every 30 seconds; after **5 minutes**
  without inference activity — and never while a generation is in flight —
  it stops llama-server to free RAM/VRAM.
- Switching models while the server is stopped does NOT start it; the next
  message starts it with the new model. Changing server-affecting settings
  (context size, GPU layers, batch sizes...) while stopped also just saves
  them — applied on next start.
- Model loading time on first message can be noticeable (seconds to a
  minute depending on model size and hardware); subsequent messages are fast
  while the server stays warm.

## 10. Settings & Personalization

### User settings (`UserSettings`)

- `custom_instructions` — free-text personalized instructions appended to the
  system prompt (e.g. "always answer in French", "I'm a Rust developer").
- `use_default_instructions` — toggle between custom and built-in defaults.
- `developer_mode` — exposes developer-oriented behaviors.
- `inference_profile` — Warm / Serious / Code / Creative / Custom presets.
- `default_context_size` — global context length (slider 4k–128k).
- `paste_threshold` — clipboard size above which content goes to the vault.

### Per-model settings (`ModelSettings`)

- Sampling: `temperature`, `top_p`, `top_k`, `min_p`, `seed`,
  `stop_sequences`.
- Penalties: `repeat_penalty`, `repeat_last_n`, `presence_penalty`.
- Generation: `max_tokens` (-1 = until natural stop/context capacity).
- Context: `context_size` (0 = inherit global default).
- KV cache: `cache_type_k`, `cache_type_v` (default q8_0).
- Performance: `gpu_layers` (-1 = auto-fit to VRAM), `threads`,
  `threads_batch`, `batch_size`, `micro_batch_size`, `flash_attention`,
  `backend`.
- Statistics: usage count, prefill/generation tokens-per-second, last used.

### Inference profiles

- **Warm** — fast, casual answers.
- **Serious** — balanced, thoughtful.
- **Code** — optimized for code generation.
- **Creative** — higher temperature, more variety.
- **Custom** — user-defined values.

## 11. Notifications

- Native OS notifications for generation completion, errors and questions,
- with priority queuing, animations, accessibility support and interaction
  handling (click to focus the conversation).

## 12. Safety & Privacy

- **100% local**: prompts, files and conversations never leave the machine.
- Shell commands pass a denylist (`file_safety.rs`) blocking destructive
  operations (format, disk wipes, forced shutdowns, fork bombs, etc.).
- File tools are confined to project roots / allowed paths.
- Secrets (API keys for web services if any) live in the OS credential
  store, never in plain config files.
- The paste vault and attachments are stored under the app's local `data/`
  directory.

## 13. UI Landmarks

- **Home/chat**: conversation list, message stream, composer with attach (+)
  button, mode selector (Ask/Code), model picker, thinking toggle,
  regenerate, math rendering (KaTeX-style), collapsible long messages.
- **Settings page**: botanical theme shared with home; sections for Recent
  Models, Inference (profiles + sliders), per-model configuration,
  personalization.
- **Sidebar**: New Chat, Marketplace (model downloads), Settings.
