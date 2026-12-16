---
name: Schema Migrations
description: Plan and execute safe schema evolutions: versioned migrations, rollback strategies, and zero-downtime changes.
version: 1.0.0
author: Auralyne
tags: []
---

# Schema Migrations

## Purpose
Evolve the database schema safely — without downtime, data loss, or broken
clients.

## Migration types

### Additive (safe, no downtime)
```sql
-- Add column (nullable or with default)
ALTER TABLE skills ADD COLUMN description TEXT;

-- Add table
CREATE TABLE skill_tags (...);

-- Add index
CREATE INDEX idx_skills_category ON skills(category);
```

### Destructive (requires care)
```sql
-- Remove column (SQLite: requires table rebuild)
-- Drop table
DROP TABLE old_table;

-- Rename column (SQLite 3.25+)
ALTER TABLE skills RENAME COLUMN old_name TO new_name;
```

## Migration strategy: expand-contract

For breaking changes, use the **expand-contract** pattern over 3 releases:

```
Release N:   ADD new_column (nullable), dual-write to both old and new
Release N+1: Backfill new_column from old_column, switch reads to new
Release N+2: DROP old_column, remove dual-write
```

This ensures zero downtime and easy rollback at each step.

## Versioned migrations

```
migrations/
  001_initial.sql
  002_add_subskills.sql
  003_add_installed_components.sql
  004_add_update_history.sql
```

Track applied migrations:
```sql
CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);
```

## Rollback strategies

### Reversible migrations
```sql
-- Up
ALTER TABLE skills ADD COLUMN new_field TEXT;

-- Down (in separate file)
ALTER TABLE skills DROP COLUMN new_field;  -- SQLite 3.35+
```

### Irreversible migrations
- **Backup before**: `cp db.db db.db.pre-migration`.
- **Document manual rollback**: what steps reverse this change?
- **Feature flags**: gate new schema usage so you can disable without rollback.

## Zero-downtime checklist

- [ ] Migration is additive only (no drops, no renames in same release).
- [ ] New columns are nullable or have defaults.
- [ ] Indexes created `CONCURRENTLY` (Postgres) or offline (SQLite).
- [ ] Backfill is batched (not one giant UPDATE).
- [ ] Application handles both old and new schema during transition.
- [ ] Rollback plan documented and tested.

## Testing migrations

```rust
#[test]
fn migration_003_adds_installed_components() {
    let db = setup_db_with_migrations(&["001", "002"]);
    apply_migration("003");
    assert!(table_exists(&db, "installed_components"));
    // Verify existing data preserved
    assert_eq!(count_skills(&db), original_count);
}
```
