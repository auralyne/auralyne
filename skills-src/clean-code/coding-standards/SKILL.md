---
name: Coding Standards
description: Apply language and project conventions consistently: formatting, linting, idioms, and review-enforceable rules.
version: 1.0.0
author: Auralyne
tags: []
---

# Coding Standards

## Purpose
Consistency is a force multiplier — when every file follows the same rules,
readers navigate on autopilot and reviewers focus on substance.

## Establishing standards

1. **Find the existing standard** — formatter config, linter config,
   CONTRIBUTING.md, dominant file patterns.
2. **Follow it everywhere** — even in files you're "just fixing".
3. **If none exists, propose minimal ones**: formatter + linter + naming doc.

## Language idioms (examples)

### Rust
- `?` for error propagation, not match-and-rethrow.
- `clippy::pedantic`-style lints where reasonable.
- `#[must_use]` on pure functions returning values.
- Prefer iterators + `collect` over manual loops for transforms.
- `std::fs` sync in async context is a bug — use `tokio::fs`.

### TypeScript/JavaScript
- `const` by default, `let` when reassigned, never `var`.
- Strict TypeScript: no `any` without justification comment.
- Async: `await` every promise, handle rejections, no floating promises.
- ESM imports, no CommonJS in new code.

### Python
- Type hints on public functions.
- `pathlib` over `os.path`, f-strings over `%`/`.format`.
- Context managers for resources (`with open(...)`).
- `ruff`/`black` formatting.

## Enforcement

- **Automated**: formatter + linter in CI/pre-commit — non-negotiable.
- **Review**: standards violations are review findings, not preferences.
- **Documented**: a `STYLE.md` or section in CONTRIBUTING for rules tools
  can't check (naming philosophy, when comments are required).

## Handling violations in existing code

- Don't mass-reformat unrelated code in a feature PR.
- Fix violations in code you're already touching (boy scout rule).
- Propose a dedicated formatting PR for repo-wide cleanup.
