---
name: Data Modeling
description: Design entity-relationship models: entities, attributes, relationships, normalization and denormalization trade-offs.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Modeling

## Purpose
Create a conceptual model of the data — entities, their attributes, and how
they relate — before writing any SQL.

## Modeling procedure

### 1. Extract entities
From requirements/stories, identify nouns:
- "A user installs skills" → User, Skill, Installation.
- "Skills have sub-skills" → Skill, SubSkill (or self-referencing Skill).

### 2. Define attributes
For each entity, list:
- **Identifier**: what uniquely identifies it? (slug, UUID, email)
- **Descriptive**: name, description, version.
- **Temporal**: created_at, updated_at, installed_at.
- **State**: enabled, status, flags.

### 3. Map relationships
```
User 1───* Installation *───1 Skill
Skill 1───* SubSkill *───1 Skill (self-referencing for hierarchy)
```

Relationship types:
- **1:1**: rare, often merge into one table.
- **1:N**: foreign key on the "many" side.
- **N:M**: junction table with FKs to both sides.

### 4. Normalize
- **1NF**: atomic values — no "tag1,tag2,tag3" strings.
- **2NF**: no partial dependencies — every non-key attribute depends on the
  whole key.
- **3NF**: no transitive dependencies — A→B→C means split B into its own table.

### 5. Consider denormalization
Only when:
- Read performance is critical AND measured.
- The denormalized data rarely changes.
- You accept write complexity and potential inconsistency.

## Example: Skills domain

```sql
-- Core entity
CREATE TABLE skills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,        -- natural key: "code-reviewer"
    name TEXT NOT NULL,
    description TEXT,
    version TEXT NOT NULL,
    author TEXT,
    category TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Sub-skills (self-referencing hierarchy)
CREATE TABLE skill_subskills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    skill_id INTEGER NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    version TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    UNIQUE(skill_id, name)
);

-- Many-to-many: skill tags
CREATE TABLE skill_tags (
    skill_id INTEGER NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (skill_id, tag)
);
```

## ER diagram (text)

```
┌─────────┐       ┌──────────────────┐       ┌─────────────┐
│  skills │1─────*│ skill_subskills  │*──────│  skill_tags │
│         │      │                  │       │             │
│ id (PK) │      │ skill_id (FK)    │       │ skill_id(FK)│
│ slug    │      │ name             │       │ tag         │
│ name    │      │ description      │       │             │
└─────────┘      └──────────────────┘       └─────────────┘
```
