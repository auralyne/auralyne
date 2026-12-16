---
name: SQL Mastery
description: Write efficient, correct SQL: joins, aggregations, window functions, CTEs and query optimization.
version: 1.0.0
author: Auralyne
tags: []
---

# SQL Mastery

## Purpose
Write SQL that is correct first, fast second — and readable enough for the
next engineer.

## Core query patterns

### Joins
```sql
-- INNER JOIN: only matching rows
SELECT s.name, i.installed_at
FROM skills s
INNER JOIN installations i ON s.id = i.skill_id;

-- LEFT JOIN: all skills, installations if they exist
SELECT s.name, i.installed_at
FROM skills s
LEFT JOIN installations i ON s.id = i.skill_id;

-- Multiple joins
SELECT s.name, u.username, i.installed_at
FROM skills s
JOIN installations i ON s.id = i.skill_id
JOIN users u ON i.user_id = u.id;
```

### Aggregations
```sql
-- Count, group
SELECT category, COUNT(*) as skill_count
FROM skills
GROUP BY category
ORDER BY skill_count DESC;

-- Conditional aggregation
SELECT
    COUNT(*) as total,
    SUM(CASE WHEN enabled = 1 THEN 1 ELSE 0 END) as enabled_count
FROM skills;

-- Having (filter on aggregates)
SELECT category, COUNT(*) as cnt
FROM skills
GROUP BY category
HAVING COUNT(*) > 5;
```

### Window functions
```sql
-- Row number within partition
SELECT name, version,
       ROW_NUMBER() OVER (PARTITION BY name ORDER BY version DESC) as rn
FROM skills;

-- Running total
SELECT installed_at, skill_id,
       SUM(size_bytes) OVER (ORDER BY installed_at) as cumulative_size
FROM installations;

-- Lag/lead for comparisons
SELECT name, version,
       LAG(version) OVER (PARTITION BY name ORDER BY version) as prev_version
FROM skills;
```

### CTEs (Common Table Expressions)
```sql
-- Readable multi-step queries
WITH recent_installs AS (
    SELECT skill_id, MAX(installed_at) as last_install
    FROM installations
    GROUP BY skill_id
),
skill_stats AS (
    SELECT s.slug, s.name, ri.last_install
    FROM skills s
    JOIN recent_installs ri ON s.id = ri.skill_id
)
SELECT * FROM skill_stats ORDER BY last_install DESC;
```

## Query optimization

### Index usage
```sql
-- Check if index is used
EXPLAIN QUERY PLAN
SELECT * FROM skills WHERE slug = 'code-reviewer';
-- Output: SEARCH skills USING INDEX idx_skills_slug (slug=?)

-- Without index: SCAN skills — full table scan
```

### Avoiding full scans
- **WHERE on indexed columns**: ensure indexes exist.
- **LIMIT early**: `SELECT ... LIMIT 10` stops after 10 rows.
- **Avoid functions on indexed columns**: `WHERE LOWER(name) = 'x'` can't use
  index on `name` — use `WHERE name = 'x'` or functional index.

### Join optimization
- **Filter early**: WHERE clauses reduce rows before joins.
- **Join order matters**: smaller tables first, indexed columns.
- **EXPLAIN ANALYZE**: see actual row counts and timing.

## SQLite-specific

```sql
-- WAL mode for concurrency
PRAGMA journal_mode=WAL;

-- Foreign keys
PRAGMA foreign_keys=ON;

-- Prepared statement pattern (in Rust)
let mut stmt = conn.prepare("SELECT * FROM skills WHERE slug = ?1")?;
let skills = stmt.query_map([slug], |row| { ... })?;
```

## Anti-patterns

- **SELECT ***: fetches unnecessary columns — specify what you need.
- **N+1 queries**: loop calling single-row queries — use JOIN or IN.
- **Implicit conversions**: comparing TEXT to INTEGER silently fails.
- **Missing indexes** on foreign keys and frequent WHERE columns.
- **Functions in WHERE**: `WHERE DATE(created_at) = '2026-01-01'` prevents
  index use — use range: `WHERE created_at >= '2026-01-01' AND created_at <
  '2026-01-02'`.
