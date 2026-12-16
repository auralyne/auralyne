---
name: Diff Analysis
description: Analyze changes between versions: understand what changed, assess risk, review diffs effectively.
version: 1.0.0
author: Auralyne
tags: []
---

# Diff Analysis

## Purpose
Understand what changed between versions — for review, debugging, and
release notes.

## Essential commands

```bash
# Working tree vs. HEAD
git diff                    # unstaged changes
git diff --staged           # staged changes

# Between commits
git diff HEAD~3..HEAD       # last 3 commits
git diff main..feature/xyz  # branch vs. main

# Specific file
git diff HEAD~1 -- src/skills.rs

# Word-level diff
git diff --word-diff

# Stat summary (what changed, not how)
git diff --stat
git diff --shortstat        # "5 files changed, 120 insertions(+), 30 deletions(-)"
```

## Reading diffs effectively

### Start with stat
```bash
git diff --stat
# Shows: files changed, insertions, deletions per file
# Quickly identifies large/risky changes.
```

### Focus on key files
```bash
# Skip lock files, generated code
git diff -- . ':(exclude)Cargo.lock' ':(exclude)*.min.js'

# Only source files
git diff -- '*.rs' '*.ts' '*.tsx'
```

### Understand intent
- Read commit messages FIRST — they explain why.
- Check if changes are atomic (one logical change per commit).
- Look for patterns: same change repeated = refactoring; scattered changes =
  feature.

## Risk assessment

### High-risk changes
- Database migrations (schema changes).
- Auth/security code.
- Public API changes.
- Dependency updates (supply chain risk).
- Large deletions (>100 lines removed).

### Low-risk changes
- Documentation only.
- Test additions.
- Formatting/linting.
- Comment updates.

## Diff review checklist

- [ ] Does the diff match the commit message intent?
- [ ] Are changes atomic and focused?
- [ ] Any unintended changes (whitespace, formatting)?
- [ ] Security-sensitive code changed?
- [ ] Tests updated for behavior changes?
- [ ] Documentation updated for API changes?

## Tools

- **GitHub/GitLab PR diffs**: inline comments, suggestions.
- **git range-diff**: compare two branches' commit series.
- **git log -p**: history with diffs.
- **delta**: syntax-highlighted diff viewer.
