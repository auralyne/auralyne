---
name: Naming Conventions
description: Choose names that reveal intent, stay consistent with the codebase, and survive refactoring.
version: 1.0.0
author: Auralyne
tags: []
---

# Naming Conventions

## Purpose
Names are the primary documentation — invest in them disproportionately.

## Rules by construct

### Variables
- Nouns describing content: `skill_count`, `download_path`, `is_installed`.
- No abbreviations unless universally known (`id`, `url`, `db`, `api` are OK;
  `usr`, `cfg`, `tmp` are not — unless truly temporary).
- Units in the name: `timeout_ms`, `size_bytes`, `rate_per_sec`.
- Collections are plural: `skills`, `errors`, `pending_tasks`.

### Functions/methods
- Verb phrases: `install_skill()`, `verify_checksum()`, `list_updates()`.
- Predictable prefixes: `get_`/`is_`/`has_`/`can_` for queries,
  `set_`/`add_`/`remove_` for mutations, `create_`/`build_`/`make_` for
  factories, `handle_`/`on_` for event handlers.
- Boolean returns must read as questions: `is_valid()`, `contains()`.

### Types/classes/modules
- Nouns naming the concept: `SkillCatalog`, `DownloadManager`, `ZipExtractor`.
- Avoid `Manager`, `Helper`, `Util`, `Common` — they signal "no clear
  responsibility". If you can't name it, the module boundary is wrong.
- Interfaces/traits: capability names (`Installable`, `Renderable`), not
  `I`-prefixed or `-able` everywhere.

### Constants/enums
- SCREAMING_SNAKE for true constants: `MAX_RETRIES`, `DEFAULT_TIMEOUT`.
- Enum variants describe the state, not the type: `DownloadState::Failed`
  not `DownloadState::Failure`.

## Consistency beats perfection

- Survey the codebase FIRST — match its conventions even if you'd choose
  differently. `camelCase` in a snake_case file is a bug.
- When conventions conflict, pick the dominant local pattern and note the
  inconsistency for a separate cleanup.
- Renames must be atomic — use the IDE/refactoring tool, never partial
  find-replace.

## Anti-patterns

- `data`, `info`, `item`, `result`, `handler`, `manager` as primary names.
- Names that lie: `getUser()` that also creates a record.
- Names encoding type: `strName`, `intCount` — the type system does this.
- Humor or cleverness: `killEmAll()`, `explode()` — professional codebases
  need professional names.
