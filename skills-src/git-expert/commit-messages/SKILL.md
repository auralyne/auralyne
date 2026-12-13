---
name: Commit Messages
description: Write clear, atomic commit messages that explain why, follow conventions, and serve as documentation.
version: 1.0.0
author: Auralyne
tags: []
---

# Commit Messages

## Purpose
Commits are the primary documentation of change — write them for the
archaeologist reading history in 2 years.

## The format

```
<type>(<scope>): <imperative subject>

<blank line>
<body explaining WHY, not WHAT>

<blank line>
<footer: breaking changes, issue refs>
```

### Subject line rules
- **Imperative mood**: "add feature" not "added feature" or "adds feature".
- **≤72 characters**: fits in terminal, GitHub UI.
- **No period** at the end.
- **Lowercase after type**: `feat(skills): add catalog sync`.

### Types
- `feat`: new feature
- `fix`: bug fix
- `docs`: documentation only
- `style`: formatting, no code change
- `refactor`: code change that neither fixes nor adds
- `test`: adding/updating tests
- `chore`: maintenance, deps, tooling
- `perf`: performance improvement

### Body rules
- Explain **why** the change was needed, not what it does (the diff shows
  what).
- Wrap at 72 characters.
- Include context: links to issues, ADRs, related commits.

### Footer rules
- `BREAKING CHANGE:` for incompatible changes.
- `Closes #123`, `Fixes #456` for issue tracking.
- `Co-authored-by:` for pair programming.

## Examples

### Good
```
feat(skills): add GitHub release catalog sync

Fetches skills-catalog.zip from latest skills-* release and caches
descriptors locally. Falls back to bundled skills when offline.

Closes #42
```

### Bad
```
fix stuff
```
```
updated files
```
```
WIP
```

## Atomic commits

Each commit should be:
- **One logical change**: feature, fix, refactor, docs.
- **Independently revertable**: `git revert` should work cleanly.
- **Buildable**: codebase compiles/tests at every commit.

### Splitting commits
```bash
# Stage specific files
git add src/auth.rs
git commit -m "feat(auth): add OAuth2 flow"

git add src/skills.rs
git commit -m "feat(skills): add catalog sync"

git add Cargo.toml Cargo.lock
git commit -m "chore(deps): add reqwest dependency"
```

## Tools

- **Conventional Commits**: the format above is a standard.
- **commitlint**: enforce format in CI.
- **git-cz**: interactive commit helper.
- **git rebase -i**: squash/fixup commits before merging.
