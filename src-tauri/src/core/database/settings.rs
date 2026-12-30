use super::*;

/// Column order shared by every model_settings SELECT. The row mapper
/// below relies on these exact positions — keep them in sync.
const MODEL_SETTINGS_COLUMNS: &str = "model_name, temperature, top_p, top_k, min_p, repeat_penalty, repeat_last_n, seed,
    context_size, batch_size, micro_batch_size, gpu_layers, flash_attention, threads, backend, stop_sequences,
    presence_penalty, max_tokens, threads_batch, cache_type_k, cache_type_v, fit_disabled,
    frequency_penalty, typical_p, top_n_sigma, xtc_probability, xtc_threshold,
    dynatemp_range, dynatemp_exponent, mirostat, mirostat_tau, mirostat_eta,
    dry_multiplier, dry_base, dry_allowed_length, dry_penalty_last_n, dry_sequence_breakers,
    ignore_eos";

fn model_settings_from_row(row: &rusqlite::Row) -> rusqlite::Result<ModelSettings> {
    Ok(ModelSettings {
        model_name: row.get(0)?,
        temperature: row.get(1)?,
        top_p: row.get(2)?,
        top_k: row.get(3)?,
        min_p: row.get(4)?,
        repeat_penalty: row.get(5)?,
        repeat_last_n: row.get(6)?,
        presence_penalty: row.get(16)?,
        max_tokens: row.get(17)?,
        threads_batch: row.get(18)?,
        cache_type_k: row.get(19)?,
        cache_type_v: row.get(20)?,
        seed: row.get(7)?,
        context_size: row.get(8)?,
        batch_size: row.get(9)?,
        micro_batch_size: row.get(10)?,
        gpu_layers: row.get(11)?,
        flash_attention: row.get::<_, i32>(12)? == 1,
        threads: row.get(13)?,
        backend: row.get(14)?,
        stop_sequences: row.get(15)?,
        fit_disabled: row.get::<_, i32>(21)? == 1,
        frequency_penalty: row.get(22)?,
        typical_p: row.get(23)?,
        top_n_sigma: row.get(24)?,
        xtc_probability: row.get(25)?,
        xtc_threshold: row.get(26)?,
        dynatemp_range: row.get(27)?,
        dynatemp_exponent: row.get(28)?,
        mirostat: row.get(29)?,
        mirostat_tau: row.get(30)?,
        mirostat_eta: row.get(31)?,
        dry_multiplier: row.get(32)?,
        dry_base: row.get(33)?,
        dry_allowed_length: row.get(34)?,
        dry_penalty_last_n: row.get(35)?,
        dry_sequence_breakers: row.get(36)?,
        ignore_eos: row.get::<_, i32>(37)? == 1,
    })
}

impl Database {
    pub fn update_conversation_title(&self, id: i64, title: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, now, id],
        )?;

        Ok(())
    }

    /// Set the preferred model for a single conversation. An empty string
    /// means "no preference": the globally loaded model is used.
    pub fn update_conversation_model(&self, id: i64, model: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE conversations SET model = ?1, updated_at = ?2 WHERE id = ?3",
            params![model, now, id],
        )?;

        Ok(())
    }

    // User Settings methods
    pub fn get_user_settings(&self) -> Result<UserSettings> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT custom_instructions, use_default_instructions, developer_mode, inference_profile, default_context_size, paste_threshold, nickname, llama_autostart, llama_idle_timeout_minutes, chat_retention_days, max_image_dimension, vision_enabled, language, mtp_enabled, models_dir FROM user_settings WHERE id = 1"
        )?;

        let result = stmt.query_row([], |row| {
            Ok(UserSettings {
                custom_instructions: row.get(0)?,
                use_default_instructions: row.get::<_, i32>(1)? == 1,
                developer_mode: row.get::<_, i32>(2)? == 1,
                inference_profile: row
                    .get::<_, Option<String>>(3)?
                    .unwrap_or_else(|| "custom".to_string()),
                default_context_size: row.get::<_, Option<i32>>(4)?.unwrap_or(0),
                paste_threshold: row.get::<_, Option<i32>>(5)?.unwrap_or(2000),
                nickname: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                llama_autostart: row.get::<_, Option<i32>>(7)?.unwrap_or(0) == 1,
                llama_idle_timeout_minutes: row
                    .get::<_, Option<i32>>(8)?
                    .unwrap_or(5),
                chat_retention_days: row
                    .get::<_, Option<i32>>(9)?
                    .unwrap_or(30),
                max_image_dimension: row.get::<_, Option<i32>>(10)?.unwrap_or(3200),
                vision_enabled: row.get::<_, Option<i32>>(11)?.unwrap_or(1) == 1,
                language: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                mtp_enabled: row.get::<_, Option<i32>>(13)?.unwrap_or(1) == 1,
                models_dir: row.get::<_, Option<String>>(14)?.unwrap_or_default(),
            })
        });

        match result {
            Ok(settings) => Ok(settings),
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // Return default settings
                Ok(UserSettings {
                    custom_instructions: String::new(),
                    use_default_instructions: true,
                    developer_mode: false,
                    inference_profile: "custom".to_string(),
                    default_context_size: 0,
                    paste_threshold: 2000,
                    nickname: String::new(),
                    llama_autostart: false,
                    llama_idle_timeout_minutes: 5,
                    chat_retention_days: 30,
                    max_image_dimension: 3200,
                    vision_enabled: true,
                    language: String::new(),
                    mtp_enabled: true,
                    models_dir: String::new(),
                })
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn update_user_settings(&self, settings: &UserSettings) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "UPDATE user_settings
             SET custom_instructions = ?1, use_default_instructions = ?2, developer_mode = ?3, inference_profile = ?4,
                 default_context_size = ?5, paste_threshold = ?7, updated_at = ?6,
                 nickname = ?8, llama_autostart = ?9, llama_idle_timeout_minutes = ?10,
                 chat_retention_days = ?11, max_image_dimension = ?12, vision_enabled = ?13,
                 language = ?14, mtp_enabled = ?15, models_dir = ?16
             WHERE id = 1",
            params![
                &settings.custom_instructions,
                if settings.use_default_instructions { 1 } else { 0 },
                if settings.developer_mode { 1 } else { 0 },
                &settings.inference_profile,
                settings.default_context_size,
                now,
                settings.paste_threshold,
                &settings.nickname,
                if settings.llama_autostart { 1 } else { 0 },
                settings.llama_idle_timeout_minutes,
                settings.chat_retention_days,
                settings.max_image_dimension,
                if settings.vision_enabled { 1 } else { 0 },
                &settings.language,
                if settings.mtp_enabled { 1 } else { 0 },
                &settings.models_dir,
            ],
        )?;

        Ok(())
    }

    /// Aggregated inference stats for a single model (marketplace metrics).
    pub fn model_metrics_summary(&self, model_name: &str) -> Result<crate::core::ModelMetricsSummary> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(AVG(generated_tokens), 0),
                    COALESCE(AVG(prompt_tokens), 0),
                    COALESCE(SUM(generated_tokens) * 1000.0 / NULLIF(SUM(eval_ms), 0), 0),
                    COALESCE(SUM(prompt_tokens) * 1000.0 / NULLIF(SUM(prompt_eval_ms), 0), 0),
                    COALESCE(AVG(reasoning_tokens), 0),
                    MAX(created_at)
             FROM inference_metrics
             WHERE model_name = ?1 AND status = 'completed'",
            params![model_name],
            |row| {
                Ok(crate::core::ModelMetricsSummary {
                    model_name: model_name.to_string(),
                    runs: row.get(0)?,
                    avg_generated_tokens: row.get(1)?,
                    avg_prompt_tokens: row.get(2)?,
                    avg_generation_tps: row.get(3)?,
                    avg_prompt_tps: row.get(4)?,
                    avg_reasoning_tokens: row.get(5)?,
                    last_used_at: row.get(6)?,
                })
            },
        ).map_err(Into::into)
    }

    // Model Settings methods
    pub fn get_model_settings(&self, model_name: &str) -> Result<Option<ModelSettings>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM model_settings WHERE model_name = ?1",
            MODEL_SETTINGS_COLUMNS
        ))?;

        let result = stmt.query_row(params![model_name], model_settings_from_row);

        match result {
            Ok(settings) => Ok(Some(settings)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_model_settings(&self, settings: &ModelSettings) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "INSERT OR REPLACE INTO model_settings
             (model_name, temperature, top_p, top_k, min_p, repeat_penalty, repeat_last_n, seed,
              context_size, batch_size, micro_batch_size, gpu_layers, flash_attention, threads, backend, stop_sequences,
              presence_penalty, max_tokens, threads_batch, cache_type_k, cache_type_v, fit_disabled,
              frequency_penalty, typical_p, top_n_sigma, xtc_probability, xtc_threshold,
              dynatemp_range, dynatemp_exponent, mirostat, mirostat_tau, mirostat_eta,
              dry_multiplier, dry_base, dry_allowed_length, dry_penalty_last_n, dry_sequence_breakers,
              ignore_eos, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                     ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39)",
            params![
                &settings.model_name,
                settings.temperature,
                settings.top_p,
                settings.top_k,
                settings.min_p,
                settings.repeat_penalty,
                settings.repeat_last_n,
                settings.seed,
                settings.context_size,
                settings.batch_size,
                settings.micro_batch_size,
                settings.gpu_layers,
                if settings.flash_attention { 1 } else { 0 },
                settings.threads,
                &settings.backend,
                settings.stop_sequences.as_deref(),
                settings.presence_penalty,
                settings.max_tokens,
                settings.threads_batch,
                &settings.cache_type_k,
                &settings.cache_type_v,
                if settings.fit_disabled { 1 } else { 0 },
                settings.frequency_penalty,
                settings.typical_p,
                settings.top_n_sigma,
                settings.xtc_probability,
                settings.xtc_threshold,
                settings.dynatemp_range,
                settings.dynatemp_exponent,
                settings.mirostat,
                settings.mirostat_tau,
                settings.mirostat_eta,
                settings.dry_multiplier,
                settings.dry_base,
                settings.dry_allowed_length,
                settings.dry_penalty_last_n,
                settings.dry_sequence_breakers.as_deref(),
                if settings.ignore_eos { 1 } else { 0 },
                now,
            ],
        )?;

        Ok(())
    }

    /// Persist only the auto-fit decline flag. Upsert: creates a stub row
    /// (column defaults for everything else) when the model has no full
    /// settings row yet, and never overwrites the other columns.
    pub fn set_model_fit_disabled(&self, model_name: &str, disabled: bool) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO model_settings (model_name, fit_disabled, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(model_name) DO UPDATE SET fit_disabled = excluded.fit_disabled, updated_at = excluded.updated_at",
            params![model_name, if disabled { 1 } else { 0 }, now],
        )?;
        Ok(())
    }

    pub fn get_all_model_settings(&self) -> Result<Vec<ModelSettings>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM model_settings ORDER BY model_name",
            MODEL_SETTINGS_COLUMNS
        ))?;

        let settings = stmt
            .query_map([], model_settings_from_row)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(settings)
    }

    pub fn delete_model_settings(&self, model_name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM model_settings WHERE model_name = ?1",
            params![model_name],
        )?;
        Ok(())
    }

    // --- Inference metrics ---

    pub fn record_inference_metric(&self, metric: &InferenceMetric) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO inference_metrics
             (model_name, conversation_id, prompt_tokens, generated_tokens,
              prompt_eval_ms, eval_ms, total_time_ms, reasoning_tokens,
              draft_n, draft_n_accepted, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                &metric.model_name,
                metric.conversation_id,
                metric.prompt_tokens,
                metric.generated_tokens,
                metric.prompt_eval_ms,
                metric.eval_ms,
                metric.total_time_ms,
                metric.reasoning_tokens,
                metric.draft_n,
                metric.draft_n_accepted,
                &metric.status,
                now,
            ],
        )?;
        Ok(())
    }

    /// Per-model pooled averages over completed, valid measurements.
    /// Speeds are token/time pooled across observations (not averages of averages).
    pub fn get_model_usage_stats(&self) -> Result<Vec<ModelUsageStats>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT model_name,
                    COUNT(*),
                    SUM(prompt_tokens) * 1000.0 / NULLIF(SUM(prompt_eval_ms), 0),
                    SUM(generated_tokens) * 1000.0 / NULLIF(SUM(eval_ms), 0),
                    MAX(created_at)
             FROM inference_metrics
             WHERE status = 'completed'
               AND prompt_eval_ms > 0 AND eval_ms > 0
               AND prompt_tokens > 0 AND generated_tokens > 0
             GROUP BY model_name
             ORDER BY MAX(created_at) DESC",
        )?;

        let stats = stmt
            .query_map([], |row| {
                Ok(ModelUsageStats {
                    model_name: row.get(0)?,
                    samples: row.get(1)?,
                    avg_prefill_tokens_per_sec: row.get(2)?,
                    avg_generation_tokens_per_sec: row.get(3)?,
                    last_used_at: row.get(4)?,
                    is_installed: false, // resolved by caller against discovered models
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(stats)
    }
}
