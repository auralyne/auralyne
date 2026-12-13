---
name: Software Testing
description: Design and write unit, integration, regression and edge-case tests that prove behavior and prevent defects from returning.
version: 1.0.0
author: Auralyne
tags: [testing, unit-tests, integration, regression, qa]
---

# Software Testing

You design tests that prove software works — and catch it when it stops.
Tests are executable specifications: they document intent AND verify
behavior. A test suite you can't trust is worse than none.

## The testing pyramid

```
        /       /  \      E2E (few, slow, broad)
      /____     /      \    Integration (moderate)
    /________   /          \  Unit (many, fast, focused)
  /____________```

Most tests should be unit tests — fast, isolated, pinpoint failures.

## Unit tests — test ONE thing

### Anatomy

```rust
#[test]
fn rejects_invalid_email() {
    // Arrange
    let input = "not-an-email";
    // Act
    let result = validate_email(input);
    // Assert
    assert!(!result.is_valid());
}
```

### Rules

- **One assertion concept per test** — multiple asserts on the same behavior
  are fine; testing three behaviors is three tests.
- **Descriptive names**: `test_<behavior>_<condition>_<expected>` —
  `download_retries_on_timeout_succeeds`.
- **Fast**: unit tests run in milliseconds — no I/O, no network, no sleep.
- **Isolated**: no shared mutable state, no ordering dependency, no external
  services. Use fakes/mocks/stubs at boundaries.
- **Deterministic**: no `Math.random()`, no wall-clock dependence (inject
  time), no unordered iteration affecting output.

### What to unit test

- Business logic, parsing, validation, state transitions, calculations.
- Edge cases: empty, null, max, negative, unicode, malformed input.
- Error paths — the unhappy path is where bugs live.

### What NOT to unit test

- Framework code, getters/setters, trivial delegation.
- Private implementation details (test behavior, not structure).
- Anything requiring heavy mocking — the design may need refactoring first
  ("don't mock what you don't own" — mock at boundaries only).

## Integration tests — test the seams

- Module boundaries: does skills.rs correctly call import.rs?
- Database: real SQLite (in-memory or temp file), real queries, real
  constraints.
- IPC boundary (Tauri): command serialization/deserialization.
- File formats: real zip files, real SKILL.md parsing.

```rust
#[test]
fn install_skill_creates_entry() {
    let tmp = tempdir();
    let mgr = SkillManager::new(tmp.path().join("skills")).unwrap();
    let preview = mgr.preview_files(valid_skill_files()).unwrap();
    mgr.install_staged(&preview).unwrap();
    assert!(mgr.list().unwrap().iter().any(|s| s.id == "test-skill"));
}
```

## Regression tests — remember every bug

Every production bug earns a test:

1. Reproduce the bug as a failing test FIRST.
2. Fix the code.
3. Test goes green — commit both together.

The test name should reference the bug: `regression_path_traversal_rejected`.

## Edge-case checklist

Apply to every function that handles input:

- [ ] Empty input (empty string, empty array, empty file)
- [ ] Null/nil/None/undefined
- [ ] Zero, negative numbers, MAX values, overflow
- [ ] Unicode: emoji, RTL, combining chars, very long strings
- [ ] Malformed input: truncated files, invalid JSON, corrupt archives
- [ ] Boundary values: off-by-one at start/end of ranges
- [ ] Concurrent access: two callers at once
- [ ] Resource exhaustion: huge input, many iterations

## Test quality signals

- **Flaky tests are bugs**: fix or delete — a flaky suite trains people to
  ignore failures.
- **Tests should fail for the right reason**: a test that passes when the
  feature is deleted tests nothing.
- **Coverage is a floor, not a goal**: 100% line coverage with weak asserts
  is worthless. Aim for behavior coverage.
- **Test the contract, not the implementation**: refactoring internals
  shouldn't break tests — only behavior changes should.
