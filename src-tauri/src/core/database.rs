use super::*;

mod messages;
mod projects;
mod workspaces;
mod memory;
mod search;
mod tasks;
mod settings;
mod telemetry;

// --- Database ---

// Supported text/code extensions (public for use in commands)
pub const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "md",
    "json",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "html",
    "css",
    "js",
    "ts",
    "jsx",
    "tsx",
    "py",
    "java",
    "cpp",
    "c",
    "h",
    "hpp",
    "cs",
    "go",
    "rs",
    "rb",
    "php",
    "swift",
    "kt",
    "scala",
    "rust",
    "sql",
    "sh",
    "bash",
    "ps1",
    "csv",
    "log",
    "ino",
    "gradle",
    "pom",
    "dockerfile",
    "makefile",
    // Script/batch files
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vb",
    "sh",
    "zsh",
    "fish",
    "tcl",
    "pl",
    "pm",
    "r",
    "R",
    "lua",
    "ex",
    "exs",
    // Config files
    "env",
    "gitignore",
    "gitattributes",
    "htaccess",
    "procfile",
    // Other text formats
    "rst",
    "adoc",
    "tex",
    "bib",
    "cls",
    "sty",
];

// PDF extension (public for use in commands)
pub const PDF_EXTENSIONS: &[&str] = &["pdf"];

pub struct Database {
    pub conn: Arc<Mutex<Connection>>,
    /// Directory containing the database file — used for sidecar files
    /// (exports, caches) so dev and release installs never share state.
    pub data_dir: PathBuf,
}

impl Database {
    pub fn new(db_path: PathBuf) -> Result<Self> {
        let data_dir = db_path
            .parent()
            .map(|p| p.to_path_buf())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let conn = Connection::open(db_path)?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS conversations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                model TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                tools_enabled INTEGER DEFAULT 1
            )",
            [],
        )?;

        // Add tools_enabled column if it doesn't exist (migration for existing databases)
        conn.execute(
            "ALTER TABLE conversations ADD COLUMN tools_enabled INTEGER DEFAULT 1",
            [],
        )
        .ok(); // Ignore error if column already exists

        conn.execute(
            "CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                conversation_id INTEGER NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                reasoning_content TEXT,
                created_at TEXT NOT NULL,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
            )",
            [],
        )?;

        // Add reasoning_content column if it doesn't exist (migration for existing databases)
        conn.execute("ALTER TABLE messages ADD COLUMN reasoning_content TEXT", [])
            .ok(); // Ignore error if column already exists

        // Add rating column if it doesn't exist (1 = thumbs up, -1 = thumbs
        // down, NULL = unrated) — same idempotent migration pattern.
        conn.execute("ALTER TABLE messages ADD COLUMN rating INTEGER", [])
            .ok(); // Ignore error if column already exists

        // Reasoning ("thinking") content is no longer used or displayed:
        // purge any previously stored values.
        let _ = conn.execute("UPDATE messages SET reasoning_content = NULL", []);

        // Add tool_call_id column if it doesn't exist (migration for tool messages)
        conn.execute("ALTER TABLE messages ADD COLUMN tool_call_id TEXT", [])
            .ok(); // Ignore error if column already exists

        // Line-diff payload for file-modifying tool calls (UI badges/detail).
        conn.execute("ALTER TABLE tool_calls ADD COLUMN diff TEXT", [])
            .ok(); // Ignore error if column already exists
        // TaskFlow: which plan step a tool call belongs to (NULL = unplanned).
        conn.execute("ALTER TABLE tool_calls ADD COLUMN taskflow_step TEXT", [])
            .ok(); // Ignore error if column already exists
        // task_plan is plan management, never an operation: clear any step
        // tag older builds wrongly assigned to it (incl. __other__ tags).
        let _ = conn.execute(
            "UPDATE tool_calls SET taskflow_step = NULL WHERE tool_name = 'task_plan'",
            [],
        );

        // TaskFlow plans: one row per declared work plan. plan_json holds
        // steps (id/title/description/status/summary) - operations are NOT
        // duplicated here, they are linked through tool_calls.taskflow_step.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS taskflow_plans (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                conversation_id INTEGER NOT NULL,
                message_id INTEGER,
                plan_json TEXT NOT NULL,
                version INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_taskflow_plans_conv ON taskflow_plans(conversation_id)",
            [],
        )?;

        // Tool calls table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS tool_calls (
                id TEXT PRIMARY KEY,
                conversation_id INTEGER NOT NULL,
                message_id INTEGER,
                tool_name TEXT NOT NULL,
                description TEXT,
                arguments TEXT,
                state TEXT NOT NULL,
                result TEXT,
                error TEXT,
                created_at TEXT NOT NULL,
                completed_at TEXT,
                diff TEXT,
                taskflow_step TEXT,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE,
                FOREIGN KEY(message_id) REFERENCES messages(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_tool_calls_conversation ON tool_calls(conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_tool_calls_message ON tool_calls(message_id)",
            [],
        )?;

        // Conversation summaries table - stores compacted conversation history
        conn.execute(
            "CREATE TABLE IF NOT EXISTS conversation_summaries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                conversation_id INTEGER NOT NULL,
                summary TEXT NOT NULL,
                summary_version INTEGER NOT NULL,
                covered_message_id_start INTEGER NOT NULL,
                covered_message_id_end INTEGER NOT NULL,
                summary_tokens_estimate INTEGER,
                created_at TEXT NOT NULL,
                replaced_at TEXT,
                replaced_by_id INTEGER,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE,
                FOREIGN KEY(replaced_by_id) REFERENCES conversation_summaries(id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_summaries_conversation ON conversation_summaries(conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_summaries_version ON conversation_summaries(conversation_id, summary_version)",
            [],
        )?;

        // Conversation metadata table - tracks compaction state
        conn.execute(
            "CREATE TABLE IF NOT EXISTS conversation_metadata (
                conversation_id INTEGER PRIMARY KEY,
                current_summary_id INTEGER,
                total_compactions INTEGER DEFAULT 0,
                last_compaction_at TEXT,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE,
                FOREIGN KEY(current_summary_id) REFERENCES conversation_summaries(id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS attachments (
                id TEXT PRIMARY KEY,
                conversation_id INTEGER NOT NULL,
                original_name TEXT NOT NULL,
                stored_path TEXT NOT NULL,
                mime_type TEXT,
                extension TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                extraction_status TEXT NOT NULL DEFAULT 'pending',
                extraction_error TEXT,
                page_count INTEGER,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_attachments_conversation ON attachments(conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_attachments_sha256 ON attachments(sha256)",
            [],
        )?;

        // User settings table - persist across launches (was DROP+CREATE before,
        // which wiped settings on every startup). Additive migration only.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS user_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                custom_instructions TEXT,
                use_default_instructions BOOLEAN DEFAULT 1,
                developer_mode BOOLEAN DEFAULT 0,
                inference_profile TEXT DEFAULT 'custom',
                nickname TEXT DEFAULT '',
                llama_autostart BOOLEAN DEFAULT 0,
                llama_idle_timeout_minutes INTEGER DEFAULT 5,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        // Migration for databases created before inference_profile existed
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN inference_profile TEXT DEFAULT 'custom'",
            [],
        )
        .ok();

        // Migration for databases created before default_context_size existed.
        // 0 = Auto: the fit engine picks the largest window that fits.
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN default_context_size INTEGER DEFAULT 0",
            [],
        )
        .ok();

        // One-time migration: the legacy 12000 factory default becomes
        // Auto (0). ctx_auto_migrated guards it so a user who later pins
        // 12000 explicitly keeps it. Users on any other value are
        // untouched.
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN ctx_auto_migrated INTEGER DEFAULT 0",
            [],
        )
        .ok();
        conn.execute(
            "UPDATE user_settings SET default_context_size = 0 WHERE ctx_auto_migrated = 0 AND default_context_size = 12000",
            [],
        )
        .ok();
        conn.execute(
            "UPDATE user_settings SET ctx_auto_migrated = 1 WHERE ctx_auto_migrated = 0",
            [],
        )
        .ok();

        // Migration for databases created before paste_threshold existed
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN paste_threshold INTEGER DEFAULT 2000",
            [],
        )
        .ok();

        // Migrations for profile/display and llama-server lifecycle settings
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN nickname TEXT DEFAULT ''",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN llama_autostart BOOLEAN DEFAULT 0",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN llama_idle_timeout_minutes INTEGER DEFAULT 5",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN chat_retention_days INTEGER DEFAULT 30",
            [],
        )
        .ok();

        // Migrations for image settings
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN max_image_dimension INTEGER DEFAULT 3200",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN resend_images_in_history BOOLEAN DEFAULT 1",
            [],
        )
        .ok();

        // Migration for the vision (mmproj) on/off toggle
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN vision_enabled INTEGER DEFAULT 1",
            [],
        )
        .ok();

        // Migration for the MTP (speculative decoding) on/off toggle
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN mtp_enabled INTEGER DEFAULT 0",
            [],
        )
        .ok();

        // Migration for the UI/assistant language preference ('' = auto)
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN language TEXT DEFAULT ''",
            [],
        )
        .ok();

        // Custom models directory (downloads/imports/detection root)
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN models_dir TEXT DEFAULT ''",
            [],
        )
        .ok();

        // Insert default user settings if not exists
        conn.execute(
            "INSERT OR IGNORE INTO user_settings (id, custom_instructions, use_default_instructions, developer_mode, inference_profile, updated_at)
             VALUES (1, '', 1, 0, 'custom', datetime('now'))",
            [],
        )?;

        // BYOK provider connections. api_key_sealed holds the secrets::seal
        // envelope (enc:v1:...) — the plaintext key never touches the DB.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS api_providers (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                protocol TEXT NOT NULL,
                base_url TEXT NOT NULL,
                api_key_sealed TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        // Cached provider model catalogs (refreshed on demand, usable offline).
        conn.execute(
            "CREATE TABLE IF NOT EXISTS api_provider_models (
                provider_id TEXT NOT NULL,
                model_id TEXT NOT NULL,
                display_name TEXT NOT NULL DEFAULT '',
                capabilities TEXT NOT NULL DEFAULT '{}',
                fetched_at TEXT NOT NULL,
                PRIMARY KEY (provider_id, model_id)
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_api_provider_models_provider ON api_provider_models(provider_id)",
            [],
        )?;

        // Persisted engine selection (JSON EngineSelection). Empty/NULL =
        // legacy behavior (last_model.json decides the local model).
        conn.execute(
            "ALTER TABLE user_settings ADD COLUMN engine_selection TEXT DEFAULT ''",
            [],
        )
        .ok();

        // Model settings table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS model_settings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                model_name TEXT NOT NULL UNIQUE,
                temperature REAL DEFAULT 0.35,
                top_p REAL DEFAULT 0.93,
                top_k INTEGER DEFAULT 30,
                min_p REAL DEFAULT 0.05,
                repeat_penalty REAL DEFAULT 1.05,
                repeat_last_n INTEGER DEFAULT 64,
                presence_penalty REAL DEFAULT 0.0,
                max_tokens INTEGER DEFAULT -1,
                seed INTEGER DEFAULT -1,
                context_size INTEGER DEFAULT 0,
                batch_size INTEGER DEFAULT 2048,
                micro_batch_size INTEGER DEFAULT 512,
                gpu_layers INTEGER DEFAULT -1,
                flash_attention BOOLEAN DEFAULT 0,
                threads INTEGER DEFAULT -1,
                threads_batch INTEGER DEFAULT -1,
                cache_type_k TEXT DEFAULT 'q8_0',
                cache_type_v TEXT DEFAULT 'q8_0',
                backend TEXT DEFAULT 'auto',
                stop_sequences TEXT,
                fit_disabled INTEGER DEFAULT 0,
                frequency_penalty REAL DEFAULT 0.0,
                typical_p REAL DEFAULT 1.0,
                top_n_sigma REAL DEFAULT 1.0,
                xtc_probability REAL DEFAULT 0.0,
                xtc_threshold REAL DEFAULT 0.1,
                dynatemp_range REAL DEFAULT 0.0,
                dynatemp_exponent REAL DEFAULT 1.0,
                mirostat INTEGER DEFAULT 0,
                mirostat_tau REAL DEFAULT 5.0,
                mirostat_eta REAL DEFAULT 0.1,
                dry_multiplier REAL DEFAULT 0.8,
                dry_base REAL DEFAULT 1.75,
                dry_allowed_length INTEGER DEFAULT 2,
                dry_penalty_last_n INTEGER DEFAULT 4096,
                dry_sequence_breakers TEXT,
                ignore_eos INTEGER DEFAULT 0,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_model_settings_name ON model_settings(model_name)",
            [],
        )?;

        // Migrations for model_settings columns added after initial release
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN presence_penalty REAL DEFAULT 0.0",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN max_tokens INTEGER DEFAULT -1",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN threads_batch INTEGER DEFAULT -1",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN cache_type_k TEXT DEFAULT 'q8_0'",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN cache_type_v TEXT DEFAULT 'q8_0'",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE model_settings ADD COLUMN fit_disabled INTEGER DEFAULT 0",
            [],
        )
        .ok();
        // Advanced sampling columns (per-request params, llama.cpp defaults)
        for (col, ddl) in [
            ("frequency_penalty", "REAL DEFAULT 0.0"),
            ("typical_p", "REAL DEFAULT 1.0"),
            ("top_n_sigma", "REAL DEFAULT 1.0"),
            ("xtc_probability", "REAL DEFAULT 0.0"),
            ("xtc_threshold", "REAL DEFAULT 0.1"),
            ("dynatemp_range", "REAL DEFAULT 0.0"),
            ("dynatemp_exponent", "REAL DEFAULT 1.0"),
            ("mirostat", "INTEGER DEFAULT 0"),
            ("mirostat_tau", "REAL DEFAULT 5.0"),
            ("mirostat_eta", "REAL DEFAULT 0.1"),
            ("dry_multiplier", "REAL DEFAULT 0.8"),
            ("dry_base", "REAL DEFAULT 1.75"),
            ("dry_allowed_length", "INTEGER DEFAULT 2"),
            ("dry_penalty_last_n", "INTEGER DEFAULT 4096"),
            ("dry_sequence_breakers", "TEXT"),
            ("ignore_eos", "INTEGER DEFAULT 0"),
        ] {
            conn.execute(
                &format!("ALTER TABLE model_settings ADD COLUMN {} {}", col, ddl),
                [],
            )
            .ok();
        }

        // Inference metrics table - per-generation performance records.
        // model_name uses the GGUF filename (same key as model_settings).
        // conversation_id is SET NULL on conversation deletion so stats survive.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS inference_metrics (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                model_name TEXT NOT NULL,
                conversation_id INTEGER,
                prompt_tokens INTEGER,
                generated_tokens INTEGER,
                prompt_eval_ms REAL,
                eval_ms REAL,
                total_time_ms REAL,
                status TEXT NOT NULL DEFAULT 'completed',
                created_at TEXT NOT NULL,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE SET NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_inference_metrics_model ON inference_metrics(model_name, created_at)",
            [],
        )?;

        // Estimated thinking-token count per generation (chars/4 proxy —
        // llama-server does not report a reasoning token split).
        conn.execute(
            "ALTER TABLE inference_metrics ADD COLUMN reasoning_tokens INTEGER DEFAULT 0",
            [],
        )
        .ok();
        // Speculative decoding acceptance telemetry (MTP / DFlash).
        conn.execute(
            "ALTER TABLE inference_metrics ADD COLUMN draft_n INTEGER DEFAULT 0",
            [],
        )
        .ok();
        conn.execute(
            "ALTER TABLE inference_metrics ADD COLUMN draft_n_accepted INTEGER DEFAULT 0",
            [],
        )
        .ok();

        // Projects table for project mode
        conn.execute(
            "CREATE TABLE IF NOT EXISTS projects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                root_path TEXT NOT NULL UNIQUE,
                created_at TEXT NOT NULL,
                last_accessed_at TEXT NOT NULL,
                is_active BOOLEAN DEFAULT 0
            )",
            [],
        )?;

        // Conversation-Projects table to link projects to conversations
        conn.execute(
            "CREATE TABLE IF NOT EXISTS conversation_projects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                conversation_id INTEGER NOT NULL,
                project_id INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE,
                FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                UNIQUE(conversation_id, project_id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_projects_active ON projects(is_active)",
            [],
        )?;

        // Project files index table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS project_files (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_id INTEGER NOT NULL,
                relative_path TEXT NOT NULL,
                file_name TEXT NOT NULL,
                extension TEXT,
                size_bytes INTEGER,
                modified_time TEXT,
                sha256 TEXT,
                is_excluded BOOLEAN DEFAULT 0,
                last_indexed_at TEXT NOT NULL,
                FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_project_files_project ON project_files(project_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_project_files_path ON project_files(relative_path)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_project_files_extension ON project_files(extension)",
            [],
        )?;

        // Task state table for autonomous code generation
        conn.execute(
            "CREATE TABLE IF NOT EXISTS task_state (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                conversation_id INTEGER NOT NULL UNIQUE,
                original_request TEXT NOT NULL,
                current_plan TEXT,
                completed_steps TEXT,
                remaining_steps TEXT,
                modified_files TEXT,
                errors_encountered TEXT,
                test_results TEXT,
                status TEXT NOT NULL DEFAULT 'idle',
                iteration_count INTEGER DEFAULT 0,
                last_checkpoint_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_task_state_conversation ON task_state(conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_task_state_status ON task_state(status)",
            [],
        )?;

        // Paste Vault — large pasted texts stored as files, referenced by
        // conversations through paste_refs, read progress tracked per
        // (paste, conversation) in paste_read_ranges.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS paste_documents (
                id TEXT PRIMARY KEY,
                filename TEXT NOT NULL,
                storage_path TEXT NOT NULL,
                character_count INTEGER NOT NULL,
                size_bytes INTEGER NOT NULL,
                line_count INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'available',
                pending_conversation_id INTEGER,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                last_accessed_at TEXT,
                trash_op_id TEXT
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS paste_refs (
                paste_id TEXT NOT NULL,
                conversation_id INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (paste_id, conversation_id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_paste_refs_conv ON paste_refs(conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS paste_read_ranges (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                paste_id TEXT NOT NULL,
                conversation_id INTEGER NOT NULL,
                line_start INTEGER NOT NULL,
                line_end INTEGER NOT NULL,
                created_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_paste_read_paste ON paste_read_ranges(paste_id, conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_paste_docs_pending ON paste_documents(pending_conversation_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_paste_docs_expires ON paste_documents(expires_at)",
            [],
        )?;

        // Migration: trash_op_id for databases created before it existed.
        conn.execute(
            "ALTER TABLE paste_documents ADD COLUMN trash_op_id TEXT",
            [],
        )
        .ok();

        // ===== Workspaces =====
        // A workspace groups chats, shared folder projects, custom
        // instructions and persistent memory. It is independent from the
        // `projects` table, which indexes physical folders on disk.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS workspaces (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                instructions TEXT NOT NULL DEFAULT '',
                icon TEXT NOT NULL DEFAULT '',
                color TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                archived_at TEXT
            )",
            [],
        )?;

        // A conversation belongs to at most one workspace (NULL = standalone).
        conn.execute(
            "ALTER TABLE conversations ADD COLUMN workspace_id INTEGER",
            [],
        )
        .ok(); // Ignore error if column already exists

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_conversations_workspace ON conversations(workspace_id)",
            [],
        )?;

        // Pinned chats float to the top of the sidebar.
        conn.execute(
            "ALTER TABLE conversations ADD COLUMN pinned INTEGER DEFAULT 0",
            [],
        )
        .ok(); // Ignore error if column already exists

        // Folder projects shared by every chat of a workspace. The physical
        // `projects` rows and their file index are reused as-is.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS workspace_projects (
                workspace_id INTEGER NOT NULL,
                project_id INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (workspace_id, project_id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_workspace_projects_project ON workspace_projects(project_id)",
            [],
        )?;

        // Persistent workspace memory. `memory_key` identifies the fact so
        // writes upsert instead of duplicating. `status` separates AI
        // proposals from user-confirmed knowledge: an hypothesis can never
        // become a confirmed decision without explicit user action.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS workspace_memory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                workspace_id INTEGER NOT NULL,
                memory_key TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'fact',
                content TEXT NOT NULL,
                confidence TEXT NOT NULL DEFAULT 'medium',
                source_conversation_id INTEGER,
                source_message_id INTEGER,
                status TEXT NOT NULL DEFAULT 'proposed',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(workspace_id, memory_key)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_workspace_memory_ws ON workspace_memory(workspace_id, status)",
            [],
        )?;

        // AI-suggested memories awaiting explicit user validation.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS workspace_memory_proposals (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                workspace_id INTEGER NOT NULL,
                memory_key TEXT,
                category TEXT NOT NULL DEFAULT 'fact',
                content TEXT NOT NULL,
                source_conversation_id INTEGER,
                source_message_id INTEGER,
                status TEXT NOT NULL DEFAULT 'pending',
                created_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ws_mem_proposals_ws ON workspace_memory_proposals(workspace_id, status)",
            [],
        )?;

        // Default model applied to every chat of the workspace. NULL = use
        // whatever model the user picks per chat.
        conn.execute(
            "ALTER TABLE workspaces ADD COLUMN default_model TEXT",
            [],
        )
        .ok(); // Ignore error if column already exists

        // Files attached at workspace level: readable by every chat of the
        // workspace through the read_workspace_file tool. Paths are stored,
        // not copies (same convention as conversation attachments).
        conn.execute(
            "CREATE TABLE IF NOT EXISTS workspace_files (
                id TEXT PRIMARY KEY,
                workspace_id INTEGER NOT NULL,
                original_name TEXT NOT NULL,
                file_path TEXT NOT NULL,
                mime_type TEXT,
                extension TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_workspace_files_ws ON workspace_files(workspace_id)",
            [],
        )?;

        // GPU Manager: per-model hardware placement (JSON GpuPlacement)
        // and reusable hardware profiles (JSON GpuPlacement).
        conn.execute(
            "CREATE TABLE IF NOT EXISTS model_gpu_placement (
                model_name TEXT PRIMARY KEY,
                placement TEXT NOT NULL,
                profile_id TEXT,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS gpu_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                placement TEXT NOT NULL,
                builtin INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        // ===== Skills =====
        // Skills loaded into a conversation via the `/` menu. Content is
        // injected into the system prompt on each request while present.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS conversation_skills (
                conversation_id INTEGER NOT NULL,
                skill_id TEXT NOT NULL,
                activated_at TEXT NOT NULL,
                PRIMARY KEY (conversation_id, skill_id)
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_conv_skills_conv ON conversation_skills(conversation_id)",
            [],
        )?;

        // Per-skill preferences: enabled flag (hidden from the model when
        // off) and custom flag (user-created/imported vs bundled).
        conn.execute(
            "CREATE TABLE IF NOT EXISTS skill_prefs (
                skill_id TEXT PRIMARY KEY,
                enabled INTEGER NOT NULL DEFAULT 1,
                custom INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        // Release & Update Manager — registry of installed components
        // (skills, MCPs, plugins) shared by every catalog channel.
        // component_key = "<kind>:<id>" so channels never collide.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS installed_components (
                component_key TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                component_id TEXT NOT NULL,
                name TEXT NOT NULL DEFAULT '',
                version TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT 'local',
                catalog_tag TEXT,
                path TEXT,
                installed_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS component_update_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                component_key TEXT NOT NULL,
                kind TEXT NOT NULL,
                from_version TEXT,
                to_version TEXT,
                status TEXT NOT NULL,
                detail TEXT,
                created_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_component_history_key
             ON component_update_history(component_key, id)",
            [],
        )?;

        // Anonymous opt-in telemetry: single-row consent + frequency gate.
        // consent_json stays NULL until the user explicitly decides —
        // NULL is "undecided", never consent.
        conn.execute(
            "CREATE TABLE IF NOT EXISTS telemetry_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                consent_json TEXT,
                last_sent_at TEXT,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        // Daily usage-time accumulator for the usage_time_bucket metric.
        // Idempotent column adds, same pattern as the rest of the schema.
        conn.execute("ALTER TABLE telemetry_state ADD COLUMN usage_day TEXT", [])
            .ok();
        conn.execute("ALTER TABLE telemetry_state ADD COLUMN usage_seconds INTEGER DEFAULT 0", [])
            .ok();
        // One-time activation ping flag + last sent snapshot (change
        // detection so identical configs are not re-counted daily).
        conn.execute("ALTER TABLE telemetry_state ADD COLUMN activation_sent INTEGER NOT NULL DEFAULT 0", [])
            .ok();
        conn.execute("ALTER TABLE telemetry_state ADD COLUMN last_metrics_json TEXT", [])
            .ok();

        // FTS5 index over message contents. Workspace isolation is enforced
        // at query time through conversations.workspace_id, so moving a
        // conversation never requires reindexing and deleting one only
        // removes its own rows.
        conn.execute(
            "CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(content, content='messages', content_rowid='id')",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS messages_fts_ai AFTER INSERT ON messages BEGIN
                INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
            END",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS messages_fts_ad AFTER DELETE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content);
            END",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS messages_fts_au AFTER UPDATE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content);
                INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
            END",
            [],
        )?;

        Self::ensure_fts_healthy(&conn);

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            data_dir,
        })
    }

    /// Probe the messages_fts virtual table and repair it when broken.
    ///
    /// A corrupt FTS5 index ("vtable constructor failed", missing shadow
    /// tables after a crash or a copied DB) makes EVERY messages
    /// INSERT/UPDATE/DELETE fail through the triggers — chat and
    /// inference die with a SQLite error. Recovery order:
    ///   1. rebuild the index in place ('rebuild' command);
    ///   2. drop + recreate the virtual table and re-index manually;
    ///   3. last resort: drop the FTS triggers so messaging keeps
    ///      working without search (search degrades, nothing breaks).
    fn ensure_fts_healthy(conn: &Connection) {
        const TRIGGERS: [&str; 3] = [
            "messages_fts_ai",
            "messages_fts_ad",
            "messages_fts_au",
        ];
        let fts_create = "CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(content, content='messages', content_rowid='id')";
        let trigger_sql = [
            "CREATE TRIGGER IF NOT EXISTS messages_fts_ai AFTER INSERT ON messages BEGIN INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content); END",
            "CREATE TRIGGER IF NOT EXISTS messages_fts_ad AFTER DELETE ON messages BEGIN INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content); END",
            "CREATE TRIGGER IF NOT EXISTS messages_fts_au AFTER UPDATE ON messages BEGIN INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content); INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content); END",
        ];

        let probe = || -> Result<i64, rusqlite::Error> {
            conn.query_row("SELECT COUNT(*) FROM messages_fts", [], |r| r.get(0))
        };

        if probe().is_ok() {
            // Index alive — just resync if counts diverged.
            let msg_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))
                .unwrap_or(0);
            let fts_count = probe().unwrap_or(0);
            if msg_count != fts_count {
                println!(
                    "[WORKSPACE] messages_fts out of sync ({} vs {} messages), rebuilding",
                    fts_count, msg_count
                );
                if conn
                    .execute("INSERT INTO messages_fts(messages_fts) VALUES('rebuild')", [])
                    .is_err()
                {
                    println!("[WORKSPACE] FTS rebuild failed — recreating index");
                    Self::recreate_fts(conn, &TRIGGERS, fts_create, &trigger_sql);
                }
            }
            return;
        }

        println!("[WORKSPACE] messages_fts probe failed (vtable/corruption) — attempting repair");

        // Step 1: in-place rebuild (works when only shadow tables are stale).
        if conn
            .execute("INSERT INTO messages_fts(messages_fts) VALUES('rebuild')", [])
            .is_ok()
            && probe().is_ok()
        {
            println!("[WORKSPACE] messages_fts repaired via rebuild");
            return;
        }

        // Step 2: drop + recreate the virtual table, then re-index.
        Self::recreate_fts(conn, &TRIGGERS, fts_create, &trigger_sql);
        if probe().is_ok() {
            println!("[WORKSPACE] messages_fts recreated and healthy");
            return;
        }

        // Step 3: FTS5 itself is unusable on this build — drop the
        // triggers so message writes stop failing. Search is degraded
        // but the app keeps working.
        println!("[WORKSPACE] FTS5 unusable — disabling messages_fts triggers");
        for t in TRIGGERS {
            let _ = conn.execute(&format!("DROP TRIGGER IF EXISTS {}", t), []);
        }
    }

    fn recreate_fts(
        conn: &Connection,
        triggers: &[&str; 3],
        fts_create: &str,
        trigger_sql: &[&str; 3],
    ) {
        for t in triggers {
            let _ = conn.execute(&format!("DROP TRIGGER IF EXISTS {}", t), []);
        }
        // Corrupt shadow tables make even DROP TABLE messages_fts fail
        // ("vtable constructor failed"): drop them explicitly first.
        for shadow in [
            "messages_fts_idx",
            "messages_fts_data",
            "messages_fts_docsize",
            "messages_fts_config",
            "messages_fts_content",
        ] {
            let _ = conn.execute(&format!("DROP TABLE IF EXISTS {}", shadow), []);
        }
        if conn.execute("DROP TABLE IF EXISTS messages_fts", []).is_err() {
            // The vtable shell itself is wedged in sqlite_master: only a
            // schema-level delete removes it. Same transaction keeps the
            // schema consistent if anything fails halfway.
            println!("[WORKSPACE] messages_fts vtable drop failed — purging schema row");
            let _ = conn.execute("PRAGMA writable_schema=ON", []);
            let purged = conn.execute_batch(
                "BEGIN IMMEDIATE;
                 DELETE FROM sqlite_master WHERE name='messages_fts' OR name LIKE 'messages_fts_%';
                 COMMIT;",
            );
            let _ = conn.execute("PRAGMA writable_schema=OFF", []);
            if purged.is_err() {
                return;
            }
            // writable_schema edits bypass the schema cookie: bump
            // schema_version or this connection keeps the stale schema
            // and CREATE VIRTUAL TABLE reports "already exists".
            if let Ok(v) = conn.query_row("PRAGMA schema_version", [], |r| r.get::<_, i64>(0)) {
                let _ = conn.execute(&format!("PRAGMA schema_version={}", v + 1), []);
            }
        }
        if conn.execute(fts_create, []).is_err() {
            return;
        }
        for sql in trigger_sql {
            let _ = conn.execute(sql, []);
        }
        // Re-index every message row (external-content FTS accepts
        // direct rowid+content inserts, same as the triggers do).
        let _ = conn.execute(
            "INSERT INTO messages_fts(rowid, content) SELECT id, content FROM messages WHERE content IS NOT NULL",
            [],
        );
    }

    /// Lock the underlying SQLite connection for modules that keep their own
    /// SQL (e.g. paste_vault). Prefer dedicated methods when possible.
    pub(crate) fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap()
    }

    /// Content of the most recent user message in a conversation. Used to tag
    /// file-safety operations with the request that triggered them.
    pub fn last_user_message_content(&self, conversation_id: i64) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT content FROM messages WHERE conversation_id = ?1 AND role = 'user' ORDER BY id DESC LIMIT 1",
        )?;
        let mut rows = stmt.query(params![conversation_id])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get::<_, String>(0)?)),
            None => Ok(None),
        }
    }

    pub fn create_conversation(&self, title: &str, model: &str) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "INSERT INTO conversations (title, model, created_at, updated_at, tools_enabled) VALUES (?1, ?2, ?3, ?3, 1)",
            params![title, model, now],
        )?;

        Ok(conn.last_insert_rowid())
    }

    /// Duplicate a conversation: new row with the same model/tools/workspace
    /// and a full copy of its messages (roles, content, reasoning, tool
    /// call ids) in one transaction. Attachments and paste links are NOT
    /// copied — the fork is a clean text snapshot.
    pub fn duplicate_conversation(&self, source_id: i64, new_title: &str) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        let (model, tools_enabled, workspace_id): (String, i64, Option<i64>) = tx.query_row(
            "SELECT model, tools_enabled, workspace_id FROM conversations WHERE id = ?1",
            params![source_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        tx.execute(
            "INSERT INTO conversations (title, model, created_at, updated_at, tools_enabled, workspace_id)
             VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
            params![new_title, model, now, tools_enabled, workspace_id],
        )?;
        let new_id = tx.last_insert_rowid();

        tx.execute(
            "INSERT INTO messages (conversation_id, role, content, reasoning_content, tool_call_id, rating, created_at)
             SELECT ?1, role, content, reasoning_content, tool_call_id, rating, created_at
             FROM messages WHERE conversation_id = ?2 ORDER BY id",
            params![new_id, source_id],
        )?;

        tx.commit()?;
        Ok(new_id)
    }

    pub fn get_conversations(&self) -> Result<Vec<Conversation>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT c.id, c.title, c.model, c.created_at, c.updated_at, c.tools_enabled,
                    (SELECT COUNT(*) FROM conversation_projects cp WHERE cp.conversation_id = c.id) AS project_count,
                    (SELECT COUNT(*) FROM attachments a WHERE a.conversation_id = c.id)
                  + (SELECT COUNT(*) FROM paste_documents pd WHERE pd.status != 'trashed'
                      AND (pd.pending_conversation_id = c.id
                           OR EXISTS(SELECT 1 FROM paste_refs pr WHERE pr.paste_id = pd.id AND pr.conversation_id = c.id))) AS file_count,
                    c.workspace_id,
                    (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count,
                    c.pinned
             FROM conversations c ORDER BY c.pinned DESC, c.updated_at DESC"
        )?;

        let conversations = stmt
            .query_map([], |row| {
                let created_str: String = row.get(3)?;
                let updated_str: String = row.get(4)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                let tools_enabled: i64 = row.get(5)?;

                Ok(Conversation {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model: row.get(2)?,
                    created_at,
                    updated_at,
                    tools_enabled: tools_enabled != 0,
                    project_count: row.get(6).unwrap_or(0),
                    file_count: row.get(7).unwrap_or(0),
                    workspace_id: row.get(8).unwrap_or(None),
                    message_count: row.get(9).unwrap_or(0),
                    pinned: row.get::<_, i64>(10).unwrap_or(0) != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(conversations)
    }

    pub fn get_conversation(&self, id: i64) -> Result<Option<Conversation>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, model, created_at, updated_at, tools_enabled, workspace_id, pinned,
                    (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = conversations.id) AS message_count
             FROM conversations WHERE id = ?1"
        )?;

        let result = stmt.query_row(params![id], |row| {
            let created_str: String = row.get(3)?;
            let updated_str: String = row.get(4)?;

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let tools_enabled: i64 = row.get(5)?;

            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                created_at,
                updated_at,
                tools_enabled: tools_enabled != 0,
                project_count: 0,
                file_count: 0,
                workspace_id: row.get(6).unwrap_or(None),
                message_count: row.get(8).unwrap_or(0),
                pinned: row.get::<_, i64>(7).unwrap_or(0) != 0,
            })
        });

        match result {
            Ok(conv) => Ok(Some(conv)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn add_message(
        &self,
        conversation_id: i64,
        role: &str,
        content: &str,
        reasoning_content: Option<&str>,
    ) -> Result<i64> {
        self.add_message_with_tool_call_id(conversation_id, role, content, reasoning_content, None)
    }

    pub fn add_message_with_tool_call_id(
        &self,
        conversation_id: i64,
        role: &str,
        content: &str,
        reasoning_content: Option<&str>,
        tool_call_id: Option<&str>,
    ) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        if let Some(tcid) = tool_call_id {
            conn.execute(
                "INSERT INTO messages (conversation_id, role, content, reasoning_content, tool_call_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![conversation_id, role, content, reasoning_content, tcid, now],
            )?;
        } else {
            conn.execute(
                "INSERT INTO messages (conversation_id, role, content, reasoning_content, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![conversation_id, role, content, reasoning_content, now],
            )?;
        }

        // Update conversation timestamp
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now, conversation_id],
        )?;

        Ok(conn.last_insert_rowid())
    }

    pub fn get_messages(&self, conversation_id: i64) -> Result<Vec<Message>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, reasoning_content, tool_call_id, rating, created_at FROM messages WHERE conversation_id = ?1 ORDER BY id ASC"
        )?;

        let messages = stmt
            .query_map(params![conversation_id], |row| {
                let created_str: String = row.get(7)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(Message {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    reasoning_content: row.get(4)?,
                    tool_call_id: row.get(5)?,
                    rating: row.get(6)?,
                    created_at,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(messages)
    }

    /// Same rows as `get_messages` but `reasoning_content` is only
    /// materialized for the newest assistant message — the prompt builder
    /// strips reasoning from every older turn anyway (it is the largest
    /// token consumer in tool-heavy chats), so decoding megabytes of stale
    /// thinking per send was pure waste.
    pub fn get_messages_for_prompt(&self, conversation_id: i64) -> Result<Vec<Message>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, \
             CASE WHEN id = (SELECT MAX(id) FROM messages \
                             WHERE conversation_id = ?1 AND role = 'assistant') \
                  THEN reasoning_content ELSE NULL END, \
             tool_call_id, rating, created_at \
             FROM messages WHERE conversation_id = ?1 ORDER BY id ASC"
        )?;

        let messages = stmt
            .query_map(params![conversation_id], |row| {
                let created_str: String = row.get(7)?;

                let created_at = DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(Message {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    reasoning_content: row.get(4)?,
                    tool_call_id: row.get(5)?,
                    rating: row.get(6)?,
                    created_at,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(messages)
    }

    // --- Release & Update Manager registry ---

    /// Upsert an installed component and append an install/update
    /// history entry. `from_version` is the previously recorded
    /// version (None on first install); pass `detail` for context
    /// (catalog tag, source URL…).
    #[allow(clippy::too_many_arguments)]
    pub fn record_component_install(
        &self,
        kind: &str,
        component_id: &str,
        name: &str,
        version: &str,
        source: &str,
        catalog_tag: Option<&str>,
        path: Option<&str>,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let key = format!("{}:{}", kind, component_id);
        let now = Utc::now().to_rfc3339();
        let from_version: Option<String> = conn
            .query_row(
                "SELECT version FROM installed_components WHERE component_key = ?1",
                params![key],
                |r| r.get(0),
            )
            .ok();
        conn.execute(
            "INSERT INTO installed_components
                (component_key, kind, component_id, name, version, source,
                 catalog_tag, path, installed_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT(component_key) DO UPDATE SET
                name = excluded.name,
                version = excluded.version,
                source = excluded.source,
                catalog_tag = excluded.catalog_tag,
                path = excluded.path,
                updated_at = excluded.updated_at",
            params![
                key, kind, component_id, name, version, source,
                catalog_tag, path, now
            ],
        )?;
        conn.execute(
            "INSERT INTO component_update_history
                (component_key, kind, from_version, to_version, status, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, 'installed', ?5, ?6)",
            params![key, kind, from_version, version, detail, now],
        )?;
        Ok(())
    }

    /// Record a failed install/update attempt (no registry change).
    pub fn record_component_failure(
        &self,
        kind: &str,
        component_id: &str,
        attempted_version: &str,
        detail: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let key = format!("{}:{}", kind, component_id);
        conn.execute(
            "INSERT INTO component_update_history
                (component_key, kind, from_version, to_version, status, detail, created_at)
             VALUES (?1, ?2,
                (SELECT version FROM installed_components WHERE component_key = ?1),
                ?3, 'failed', ?4, ?5)",
            params![key, kind, attempted_version, detail, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// All registered components, optionally filtered by kind
    /// ('skill' | 'mcp' | 'plugin').
    pub fn list_installed_components(
        &self,
        kind: Option<&str>,
    ) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = if kind.is_some() {
            conn.prepare(
                "SELECT component_key, kind, component_id, name, version, source,
                        catalog_tag, path, installed_at, updated_at
                 FROM installed_components WHERE kind = ?1
                 ORDER BY component_id",
            )?
        } else {
            conn.prepare(
                "SELECT component_key, kind, component_id, name, version, source,
                        catalog_tag, path, installed_at, updated_at
                 FROM installed_components ORDER BY kind, component_id",
            )?
        };
        let rows = if let Some(k) = kind {
            stmt.query_map(params![k], component_row)?
        } else {
            stmt.query_map([], component_row)?
        };
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Recent install/update history across all channels (newest first).
    pub fn component_history(&self, limit: i64) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT component_key, kind, from_version, to_version, status, detail, created_at
             FROM component_update_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(serde_json::json!({
                "component_key": row.get::<_, String>(0)?,
                "kind": row.get::<_, String>(1)?,
                "from_version": row.get::<_, Option<String>>(2)?,
                "to_version": row.get::<_, Option<String>>(3)?,
                "status": row.get::<_, String>(4)?,
                "detail": row.get::<_, Option<String>>(5)?,
                "created_at": row.get::<_, String>(6)?,
            }))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // --- Conversation Summary CRUD ---
}

fn component_row(row: &rusqlite::Row) -> rusqlite::Result<serde_json::Value> {
    Ok(serde_json::json!({
        "component_key": row.get::<_, String>(0)?,
        "kind": row.get::<_, String>(1)?,
        "component_id": row.get::<_, String>(2)?,
        "name": row.get::<_, String>(3)?,
        "version": row.get::<_, String>(4)?,
        "source": row.get::<_, String>(5)?,
        "catalog_tag": row.get::<_, Option<String>>(6)?,
        "path": row.get::<_, Option<String>>(7)?,
        "installed_at": row.get::<_, String>(8)?,
        "updated_at": row.get::<_, String>(9)?,
    }))
}
