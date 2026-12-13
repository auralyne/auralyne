// ModelPlacementService — persists per-model GPU placements and reusable
// hardware profiles in the app database.
//
// Tables (created in Database::new):
//   model_gpu_placement(model_name PK, placement JSON, profile_id, updated_at)
//   gpu_profiles(id PK, name, placement JSON, builtin, updated_at)
use crate::gpu::allocation;
use crate::gpu::types::{GpuPlacement, GpuProfile, ModelGpuConfig};
use crate::core::Database;
use anyhow::Result;
use rusqlite::params;

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn parse_placement(json: &str) -> Result<GpuPlacement> {
    serde_json::from_str(json).map_err(|e| anyhow::anyhow!("invalid placement JSON: {}", e))
}

// ---------- model placements ----------

impl Database {
    pub fn get_model_gpu_placement(&self, model_name: &str) -> Result<Option<ModelGpuConfig>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT model_name, placement, profile_id, updated_at
             FROM model_gpu_placement WHERE model_name = ?1",
        )?;
        let mut rows = stmt.query(params![model_name])?;
        match rows.next()? {
            Some(row) => {
                let placement_json: String = row.get(1)?;
                Ok(Some(ModelGpuConfig {
                    model_name: row.get(0)?,
                    placement: parse_placement(&placement_json)?,
                    profile_id: row.get(2)?,
                    updated_at: row.get(3)?,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn set_model_gpu_placement(
        &self,
        model_name: &str,
        placement: &GpuPlacement,
        profile_id: Option<&str>,
    ) -> Result<()> {
        let json = serde_json::to_string(placement)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO model_gpu_placement (model_name, placement, profile_id, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(model_name) DO UPDATE SET
                placement = excluded.placement,
                profile_id = excluded.profile_id,
                updated_at = excluded.updated_at",
            params![model_name, json, profile_id, now()],
        )?;
        Ok(())
    }

    pub fn delete_model_gpu_placement(&self, model_name: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM model_gpu_placement WHERE model_name = ?1",
            params![model_name],
        )?;
        Ok(())
    }


    // ---------- profiles ----------

    /// All profiles: built-ins merged with user-saved ones. Built-ins are
    /// seeded on first access so the UI always has the standard set.
    pub fn list_gpu_profiles(&self) -> Result<Vec<GpuProfile>> {
        self.seed_builtin_profiles()?;
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, placement, builtin, updated_at FROM gpu_profiles ORDER BY builtin DESC, name",
        )?;
        let rows = stmt.query_map([], |row| {
            let placement_json: String = row.get(2)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                placement_json,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, name, placement_json, builtin, updated_at) = r?;
            out.push(GpuProfile {
                id,
                name,
                placement: parse_placement(&placement_json)?,
                builtin: builtin != 0,
                updated_at,
            });
        }
        Ok(out)
    }

    fn seed_builtin_profiles(&self) -> Result<()> {
        let conn = self.lock_conn();
        for p in allocation::builtin_profiles() {
            let json = serde_json::to_string(&p.placement)?;
            conn.execute(
                "INSERT OR IGNORE INTO gpu_profiles (id, name, placement, builtin, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![p.id, p.name, json, p.builtin as i64, p.updated_at],
            )?;
        }
        Ok(())
    }

    pub fn get_gpu_profile(&self, id: &str) -> Result<Option<GpuProfile>> {
        let profiles = self.list_gpu_profiles()?;
        Ok(profiles.into_iter().find(|p| p.id == id))
    }

    /// Create or update a user profile. Built-in ids are protected.
    pub fn save_gpu_profile(&self, profile: &GpuProfile) -> Result<()> {
        let existing = self.get_gpu_profile(&profile.id)?;
        if let Some(e) = &existing {
            if e.builtin {
                anyhow::bail!("Cannot modify built-in profile '{}'", profile.id);
            }
        }
        let json = serde_json::to_string(&profile.placement)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO gpu_profiles (id, name, placement, builtin, updated_at)
             VALUES (?1, ?2, ?3, 0, ?4)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                placement = excluded.placement,
                updated_at = excluded.updated_at",
            params![profile.id, profile.name, json, now()],
        )?;
        Ok(())
    }

    pub fn delete_gpu_profile(&self, id: &str) -> Result<()> {
        if let Some(p) = self.get_gpu_profile(id)? {
            if p.builtin {
                anyhow::bail!("Cannot delete built-in profile '{}'", id);
            }
        }
        let conn = self.lock_conn();
        conn.execute("DELETE FROM gpu_profiles WHERE id = ?1", params![id])?;
        Ok(())
    }
}
