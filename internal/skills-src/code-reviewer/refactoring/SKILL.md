---
name: Refactoring
description: Propose behavior-preserving improvements: extract functions, rename for clarity, simplify conditionals, reduce coupling.
version: 1.0.0
author: Auralyne
tags: []
---

# Refactoring

## Purpose
Improve internal structure without changing external behavior — the golden
rule: refactor and feature-change in separate commits.

## Safe refactoring procedure

1. **Get tests green first** — refactoring without a safety net is rewriting.
   If no tests exist, write characterization tests for the current behavior.
2. **Make the smallest change that helps** — one refactoring per commit.
3. **Run tests after every step** — each micro-step should be verifiable.
4. **Use IDE/tooling refactorings** where available — they're semantics-aware.

## High-value refactorings

### Extract function/method
- A block with a coherent purpose gets a name → the name documents intent.
- Signals: comments inside code ("// now calculate X"), deep nesting.

### Rename for clarity
- `data` → `user_preferences`; `handle()` → `dispatch_event()`.
- Boolean names: `is_valid`, `has_permission`, `can_edit` — prefix with
  is/has/can/should.
- Rename across the whole codebase atomically — partial renames are worse
  than none.

### Replace conditional with polymorphism / strategy
- Long `if/else` or `switch` on type → each branch becomes a method.
- Only when branches share structure and differ in behavior.

### Introduce parameter object
- Functions with >4 related parameters → group into a struct/config object.

### Remove dead code
- Unused functions, unreachable branches, stale feature flags.
- Verify with the compiler/linter before deleting — trust but verify.

### Inline over-abstraction
- Single-use wrappers, pass-through layers, speculative generics.
- If abstraction has one implementation and no second is planned, inline it.

## What NOT to refactor during review

- Code the PR doesn't touch (separate cleanup PR).
- Style-only changes mixed with behavior changes.
- "Improving" code that works and is clear — churn has a cost.
- Rewriting in a different paradigm (sync→async) as a "refactor" — that's a
  migration, plan it separately.
