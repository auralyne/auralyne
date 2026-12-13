---
name: Git Workflows
description: Work with git via MCP: status checks, diffing, commits, branching, and safe repository operations.
version: 1.0.0
author: Auralyne
tags: []
---

# Git Workflows

## Purpose
Version control done right — understand state before changing it,
commit deliberately, never destroy history.

## Pre-flight (always)

```bash
git status          # what's changed/untracked
git diff            # what exactly changed
git log --oneline -10   # commit style + recent context
```

Never edit blind: uncommitted user changes may exist — don't overwrite
or `checkout --` them.

## Commit workflow

1. `git status` → identify intended files only.
2. `git diff --staged` (after add) → review what's actually staged.
3. Scan for secrets: keys, tokens, `.env` files — never commit.
4. Commit message: match repo convention (`git log` shows it —
   conventional commits? freeform? prefix style?).
5. Focus message on **why**, not what.

```bash
git add <specific files>     # never bare `git add -A` without review
git commit -m "skills catalog: add remote index + install pipeline"
```

## Branching

- `git checkout -b feature/x` for new work; confirm branch name with
  user if a convention exists (`git branch -a` shows patterns).
- Keep branches short-lived; don't stack unrelated work.

## Dangerous ops — always confirm

| Command | Risk |
|---------|------|
| `git push --force` | Rewrites remote history |
| `git reset --hard` | Destroys uncommitted work |
| `git checkout -- <file>` | Discards changes |
| `git clean -fd` | Deletes untracked files |
| `git rebase` on shared branches | Rewrites others' history |
| `git branch -D` | Loses unmerged work |

If the user asks for one of these, restate exactly what will be lost
and get explicit confirmation.

## Inspecting

- `git log -p <file>` — history of a file.
- `git blame <file>` — who/when per line.
- `git diff main...HEAD` — branch changes vs base.
- `git stash list` — check for shelved work before switching.

## Reporting

After git ops, report: branch, commit hash, files touched, and
anything unexpected (pre-commit hook modifications, merge conflicts).
