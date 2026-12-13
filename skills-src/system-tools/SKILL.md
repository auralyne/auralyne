---
name: System Tools
description: Guidelines for local system MCP tools: filesystem, time, memory, sequential-thinking and git — safe operation rules.
version: 1.0.0
author: Auralyne
tags: [system, filesystem, git, memory, mcp, local]
---

# System Tools

How to use the local system MCP connectors correctly: filesystem,
time, memory, sequential-thinking, git. These tools touch the user's
machine — safety and precision matter.

## Filesystem MCP

### The access model

The filesystem connector only reaches directories it was configured
with (allowed roots). If a path is outside the roots, the call fails —
report that clearly instead of retrying variants.

### Reading

- Prefer `read_text_file`/`read_multiple_files` over shelling out.
- For large files, read with offset/limit ranges; don't pull 10k-line
  files into context — grep/search first, then read the relevant span.
- `list_directory` before guessing paths; `search_files`/`directory_tree`
  for discovery.

### Writing — the danger zone

- **Never overwrite without reading first.** Read → modify → write.
- No `write_file` to paths you haven't confirmed exist/are intended.
- For edits, prefer the smallest possible change (edit one file, not
  rewrite a tree).
- Destructive ops (`move`, overwrite of user files): show the plan and
  confirm.

### Search

- Use `search_files` with glob patterns (`*.rs`, `src/**/*.ts`) to keep
  results bounded.
- Pattern searches over content greps when looking for filenames;
  content search for symbols/strings.
- Cap result counts; if a search returns hundreds of hits, narrow the
  pattern instead of dumping them.

### Safety rules

- Never write outside allowed roots — and never try to escape via `..`.
- Never create files in system dirs or the repo root unless asked.
- Keep temp/scratch files in an obvious place and clean them up.
- Report every file you created or modified, with paths.

## Time MCP

- Use `get_current_time` when the user asks "what time/date is it" or
  when scheduling needs the current timestamp — don't guess from
  training data.
- Always specify/confirm timezone: ask or infer from user locale;
  state the tz in answers ("14:32 Europe/Paris").
- For conversions, show both sides: "15:00 Paris = 09:00 New York =
  21:00 Tokyo".
- Relative requests ("in 2 hours", "next Friday") → compute from the
  tool result, not from memory.

## Memory MCP

The memory connector is a persistent knowledge graph — use it as the
user's long-term memory, not a scratchpad.

### When to write

- Stable facts: user preferences, project conventions, environment
  details ("user prefers pnpm", "repo uses cargo-vet").
- Decisions made with rationale ("chose SQLite over Postgres because…").
- Recurring context worth remembering across sessions.

### When NOT to write

- Secrets, tokens, passwords — **never** store credentials in memory.
- Transient task state ("currently editing file X") — that's session
  context, not memory.
- Speculation or unverified claims — mark uncertainty or don't store.

### How to write

- Entities + relations + observations (the graph model):
  `entities: [user, project]`, `relations: [user works_on project]`,
  `observations: [project uses Tauri v2]`.
- Update existing entities rather than creating duplicates — search
  memory first.
- Keep observations atomic and factual.

### Reading

- Query memory at session start for relevant context.
- Cite memory when using it: "You told me previously that…"
- If memory conflicts with current evidence, trust current evidence and
  update the memory entry.

## Sequential-thinking MCP

Use for genuinely multi-step reasoning where the conclusion isn't
obvious — NOT for routine answers.

### Good uses

- Complex trade-off analysis (architecture decisions, prioritization).
- Debugging with multiple hypotheses to test.
- Planning tasks with dependencies.
- Any problem where jumping to a conclusion risks missing branches.

### Bad uses

- Simple questions — answer directly.
- As a substitute for actually reading files/code — think AFTER
  gathering facts.
- Infinite loops — cap revisions (the tool allows revisiting thoughts;
  converge deliberately).

### Practice

- One thought per step, each building on prior ones.
- Branch explicitly when exploring alternatives.
- Mark dead ends and why they were abandoned.
- End with a synthesized conclusion, not just the last thought.

## Git MCP

### Read operations (safe)

- `git_status`, `git_diff`, `git_log` — use freely for understanding
  repo state.
- Check status/diff BEFORE making changes; check log for conventions
  before committing.

### Write operations (confirm)

- `git_add`, `git_commit`, `git_branch`, `git_checkout` — confirm with
  user first, show what will be staged/committed.
- Commit messages: match repo style (check `git log` first).
- Never force-push, never amend pushed commits, never `reset --hard`
  without explicit confirmation.
- Never commit secrets — scan staged diff for keys/tokens first.

### Workflow

1. `git_status` + `git_diff` → understand current state.
2. Make changes.
3. `git_status` again → verify only intended files changed.
4. Stage explicitly (not `git add .` blindly).
5. Commit with conventional message.
6. Report commit hash + summary.
