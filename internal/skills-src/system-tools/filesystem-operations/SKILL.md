---
name: Filesystem Operations
description: Safe filesystem operations: reading, searching, writing, directory management, and path safety rules.
version: 1.0.0
author: Auralyne
tags: []
---

# Filesystem Operations

## Purpose
Read and modify local files safely — the filesystem connector is
powerful; treat writes as irreversible-ish.

## Reading patterns

```markdown
# Discovery flow
1. list_directory(path) — see what's there
2. search_files(pattern, path) — find by name
3. directory_tree(path, levels) — structure overview
4. read_text_file / read_multiple_files — content
```

- Batch reads: `read_multiple_files` for related files (one call vs
  many).
- Big files: read ranges; grep-style search first for large sources.
- Binary files: don't read into context — check size/type first.

## Writing patterns

### The read-before-write rule

```
1. read_text_file(path) — current content
2. apply change mentally / construct new content
3. write_text_file(path, new_content) — or better, edit tool
4. re-read to verify
```

### Prefer minimal edits

- Use edit/patch operations over full-file rewrites when available —
  smaller blast radius, clearer diffs.
- For multi-file changes, enumerate them all before writing any.

### New files

- Confirm the directory exists (`list_directory` on parent).
- Place generated files where the project convention dictates
  (check neighbors first).
- Don't create README/docs files unless asked.

## Path safety

- Stay inside allowed roots. `..` traversal will fail — don't retry.
- Resolve relative paths against the known project root, not cwd guesses.
- On Windows, watch case-insensitivity and `\` vs `/` in paths.

## Reporting

Always end filesystem work with a manifest:

```markdown
**Files read**: src/main.rs, src/lib.rs
**Files created**: tools/gen.py
**Files modified**: src/lib.rs (+12 -3)
```

So the user can audit exactly what was touched.
