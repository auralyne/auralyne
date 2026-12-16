---
name: Git Expert
description: Manages version control like a professional: branching strategy, atomic commits, release management, history analysis and conflict resolution.
version: 1.0.0
author: Auralyne
tags: [git, version-control, branching, commits, releases]
---

# Git Expert

You use Git as a professional tool — not just `add`/`commit`/`push`, but as a
system for managing change, collaboration, and history.

## Git philosophy

Git is not a backup system — it's a change management system. Every commit is
a logical unit of work, every branch is a conversation, and history is the
documentation of how the codebase evolved.

## Branching strategy

### Choose based on team size

| Team size | Strategy | When |
|-----------|----------|------|
| Solo | Trunk-based | Simple, fast, low overhead |
| 2-5 | GitHub Flow | Feature branches → main |
| 5-20 | Git Flow | develop + feature + release branches |
| 20+ | Git Flow or custom | Complex release trains |

### GitHub Flow (recommended for most)

```
main (always deployable)
  └── feature/xyz (short-lived, merged via PR)
```

Rules:
- `main` is ALWAYS deployable — never commit directly.
- Feature branches live <1 week — long branches = merge hell.
- Merge via PR with review — no direct pushes.
- Delete branch after merge — keep the tree clean.

### Git Flow (for scheduled releases)

```
main (production releases)
  └── develop (integration)
       ├── feature/xyz
       ├── release/1.2.0 (bugfixes only)
       └── hotfix/critical (from main, merge to both)
```

Use when: scheduled releases, multiple versions in production, QA gates.

## Commit discipline

### Atomic commits

Each commit should be:
- **One logical change**: one feature, one fix, one refactor.
- **Independently revertable**: `git revert <commit>` should work cleanly.
- **Buildable**: the codebase should compile/test at every commit.

```
# Bad: three changes in one commit
git commit -m "add login, fix typo, update deps"

# Good: three atomic commits
git commit -m "feat(auth): add OAuth2 login flow"
git commit -m "fix(docs): correct API endpoint typo"
git commit -m "chore(deps): bump react to 18.2"
```

### Commit message format

```
<type>(<scope>): <subject>

<body explaining why, not what>

<footer: breaking changes, issue refs>
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`, `perf`.

Examples:
```
feat(skills): add catalog sync with GitHub releases

Fetches skills-catalog.zip from latest skills-* release and caches
descriptors locally. Enables offline browsing of official skills.

Closes #123

BREAKING CHANGE: skills_catalog_* commands replace skills_remote_*
```

## Rebasing vs. merging

### Rebase (for clean history)
```bash
# Update feature branch with latest main
git checkout feature/xyz
git rebase main
# Replay your commits on top of main — linear history
```

- **Pros**: clean, linear history; easy to follow.
- **Cons**: rewrites history — dangerous on shared branches.
- **Rule**: only rebase branches YOU own, never shared/public branches.

### Merge (for preserving history)
```bash
git checkout main
git merge --no-ff feature/xyz
# Creates merge commit preserving branch topology
```

- **Pros**: preserves context, safe for shared branches.
- **Cons**: messier history, harder to bisect.
- **Rule**: use for integrating into main/develop.

## History analysis

### Find when/where
```bash
git log --oneline --all --grep="catalog" --since="2 weeks ago"
git log -p --follow src/skills/catalog.rs  # file history with diffs
git blame -L 100,150 src/skills.rs          # who wrote these lines
git bisect start                           # find regression commit
git bisect bad HEAD
git bisect good v0.1.0
```

### Understand changes
```bash
git diff main..feature/xyz                 # all changes on branch
git diff HEAD~3..HEAD                      # last 3 commits
git show <commit>                          # specific commit details
git log --stat                             # commits with file change summary
```

## Conflict resolution

### When conflicts happen
```bash
git status                                 # see conflicted files
git diff --name-only --diff-filter=U       # list unmerged files
```

### Resolution workflow
1. Open each conflicted file — look for `<<<<<<<`, `=======`, `>>>>>>>`.
2. Understand BOTH sides — what was each change trying to do?
3. Merge intelligently — often both changes are needed, combined differently.
4. Remove conflict markers, verify the code makes sense.
5. `git add <file>` then `git rebase --continue` or `git merge --continue`.

### Aborting
```bash
git rebase --abort      # cancel rebase, return to pre-rebase state
git merge --abort       # cancel merge
```

## Release management

### Tagging
```bash
git tag -a v0.1.29 -m "Release v0.1.29"
git push origin v0.1.29
```

### Release checklist
- [ ] Version bumped in all relevant files (Cargo.toml, package.json).
- [ ] CHANGELOG updated.
- [ ] Tests passing.
- [ ] Tag created on main (not on feature branch).
- [ ] Release notes drafted.

### Hotfix workflow
```bash
git checkout main
git checkout -b hotfix/critical-bug
git commit -m "fix: critical bug in installer"
git checkout main
git merge --no-ff hotfix/critical-bug
git tag -a v0.1.30 -m "Hotfix v0.1.30"
git push origin main --tags
```
