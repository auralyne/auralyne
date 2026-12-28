use super::*;

// Telemetry consent + send bookkeeping. Single-row table like
// `user_settings`: `consent_json` stays NULL until the user makes an
// explicit choice (NULL must never be read as consent), and
// `last_sent_at` gates the send frequency.

impl Database {
    /// `(consent_json, last_sent_at)` for the single telemetry row.
    /// `None` when no row exists yet (fresh install / never decided).
    pub fn get_telemetry_state(&self) -> Result<Option<(Option<String>, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT consent_json, last_sent_at FROM telemetry_state WHERE id = 1",
        )?;
        match stmt.query_row([], |row| Ok((row.get(0)?, row.get(1)?))) {
            Ok(row) => Ok(Some(row)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Persist a consent decision. Upserts the single row; `last_sent_at`
    /// is preserved when the row already exists.
    pub fn set_telemetry_consent(&self, consent_json: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO telemetry_state (id, consent_json, last_sent_at, updated_at)
             VALUES (1, ?1, NULL, ?2)
             ON CONFLICT(id) DO UPDATE SET
                consent_json = excluded.consent_json,
                updated_at = excluded.updated_at",
            params![consent_json, now],
        )?;
        Ok(())
    }

    pub fn set_telemetry_last_sent(&self, sent_at: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO telemetry_state (id, consent_json, last_sent_at, updated_at)
             VALUES (1, NULL, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                last_sent_at = excluded.last_sent_at,
                updated_at = excluded.updated_at",
            params![sent_at, now],
        )?;
        Ok(())
    }

    // --- Daily usage-time accumulator (usage_time_bucket metric) ---

    /// `(usage_day, usage_seconds)` — `usage_day` is the UTC date the
    /// seconds belong to; a different day means the counter is stale.
    pub fn get_usage_state(&self) -> Result<(Option<String>, i64)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT usage_day, usage_seconds FROM telemetry_state WHERE id = 1",
        )?;
        match stmt.query_row([], |row| Ok((row.get(0)?, row.get(1)?))) {
            Ok(row) => Ok(row),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok((None, 0)),
            Err(e) => Err(e.into()),
        }
    }

    /// Add `secs` to today's accumulator, rolling over at UTC midnight.
    pub fn add_usage_seconds(&self, secs: i64) -> Result<()> {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO telemetry_state (id, usage_day, usage_seconds, updated_at)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET
                usage_day = ?1,
                usage_seconds = CASE WHEN usage_day = ?1 THEN usage_seconds + ?2 ELSE ?2 END,
                updated_at = ?3",
            params![today, secs, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// Zero the accumulator after a successful telemetry send so each
    /// report reflects one day's usage only.
    pub fn reset_usage_seconds(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE telemetry_state SET usage_seconds = 0, updated_at = ?1 WHERE id = 1",
            params![Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    // --- Activation ping + change detection ---

    /// `(activation_sent, last_metrics_json)` — the activation flag is 1
    /// once the one-time `activation:install` ping has been accepted;
    /// `last_metrics_json` holds the last successfully sent snapshot so
    /// identical configs are not re-counted on every 24h window.
    pub fn get_telemetry_extras(&self) -> Result<(i64, Option<String>)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT activation_sent, last_metrics_json FROM telemetry_state WHERE id = 1",
        )?;
        match stmt.query_row([], |row| Ok((row.get(0)?, row.get(1)?))) {
            Ok(row) => Ok(row),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok((0, None)),
            Err(e) => Err(e.into()),
        }
    }

    /// Record bookkeeping after a successful POST. `metrics_json` is
    /// `Some` only when the snapshot itself was sent — an activation-only
    /// send passes `None` so the stored snapshot is left untouched
    /// (COALESCE keeps the previous value).
    pub fn set_telemetry_snapshot(&self, metrics_json: Option<&str>, activation_sent: bool) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO telemetry_state (id, last_metrics_json, activation_sent, updated_at)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET
                last_metrics_json = COALESCE(?1, last_metrics_json),
                activation_sent = MAX(activation_sent, excluded.activation_sent),
                updated_at = excluded.updated_at",
            params![metrics_json, activation_sent as i64, now],
        )?;
        Ok(())
    }
}
