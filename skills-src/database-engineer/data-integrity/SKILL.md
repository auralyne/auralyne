---
name: Data Integrity
description: Enforce correctness: constraints, foreign keys, transactions, validation and data quality rules.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Integrity

## Purpose
Guarantee the data is always correct — even when bugs, crashes, or malicious
input try to corrupt it.

## Integrity enforcement layers

### Database constraints (strongest)
```sql
CREATE TABLE skills (
    id INTEGER PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,          -- uniqueness enforced
    name TEXT NOT NULL,                 -- required
    version TEXT NOT NULL CHECK(version != ''),  -- domain rule
    size_bytes INTEGER NOT NULL DEFAULT 0 CHECK(size_bytes >= 0),
    FOREIGN KEY (category_id) REFERENCES categories(id)
);
```

Constraint types:
- **NOT NULL**: field must have a value.
- **UNIQUE**: no duplicate values.
- **CHECK**: custom validation (`age >= 0`, `status IN ('a','b','c')`).
- **FOREIGN KEY**: referential integrity — can't reference non-existent rows.
- **PRIMARY KEY**: unique + not null.

### Application validation (necessary but insufficient)
- Validate at boundaries: API input, file imports, user forms.
- Never rely on application code alone — bugs happen, DB constraints are the
  safety net.

### Transaction integrity
```sql
BEGIN;
  UPDATE accounts SET balance = balance - 100 WHERE id = 1;
  UPDATE accounts SET balance = balance + 100 WHERE id = 2;
  -- If either fails, ROLLBACK — no partial state
COMMIT;
```

## Common integrity violations

### Orphaned records
```sql
-- Bad: deleting skill leaves orphaned installations
DELETE FROM skills WHERE id = 1;

-- Good: cascade delete
FOREIGN KEY (skill_id) REFERENCES skills(id) ON DELETE CASCADE
```

### Invalid state transitions
```sql
-- Enforce valid states via CHECK
status TEXT CHECK(status IN ('pending', 'installing', 'installed', 'failed'))

-- Or via trigger (more complex)
CREATE TRIGGER prevent_invalid_transition
BEFORE UPDATE ON installations
WHEN OLD.status = 'installed' AND NEW.status = 'pending'
BEGIN SELECT RAISE(ABORT, 'Cannot revert installed to pending'); END;
```

### Data type mismatches
- Store dates as ISO 8601 TEXT or INTEGER (Unix timestamp), not "Jan 1, 2026".
- Store booleans as INTEGER 0/1, not 'true'/'false' strings.
- Store JSON as TEXT with validation, not separate columns for every field.

## Data quality checks

```sql
-- Find anomalies
SELECT * FROM skills WHERE version NOT GLOB '[0-9]*.[0-9]*.[0-9]*';
SELECT * FROM skills WHERE size_bytes < 0;
SELECT * FROM installations WHERE installed_at > datetime('now');

-- Regular integrity checks
PRAGMA integrity_check;
PRAGMA foreign_key_check;
```

## Migration safety

- **Backup before migrate**: `cp database.db database.db.bak`.
- **Test on copy**: never test migrations on production data.
- **Additive first**: add new schema → migrate data → remove old schema.
- **Verify after**: run integrity checks post-migration.
