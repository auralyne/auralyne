---
name: Unit Testing
description: Write fast, isolated tests for individual functions and modules using arrange-act-assert.
version: 1.0.0
author: Auralyne
tags: []
---

# Unit Testing

## Purpose
Verify a single unit of logic in complete isolation — milliseconds per test,
no external dependencies.

## The AAA pattern

```rust
#[test]
fn parse_version_extracts_semver() {
    // Arrange — set up inputs and dependencies
    let input = "v1.2.3-beta";
    // Act — execute the unit under test
    let v = parse_version(input).unwrap();
    // Assert — verify the outcome
    assert_eq!(v.major, 1);
    assert_eq!(v.minor, 2);
    assert_eq!(v.patch, 3);
    assert!(v.is_prerelease());
}
```

## Isolation techniques

- **Dependency injection**: pass dependencies (clock, RNG, I/O) as parameters
  — the test controls them.
- **Fakes**: lightweight in-memory implementations (HashMap as DB).
- **Stubs**: canned responses for external calls.
- **Mocks**: verify interactions — use sparingly, prefer state assertions.

```rust
// Injectable clock — testable time logic
fn is_expired(token: &Token, now: u64) -> bool {
    token.expires_at < now
}
// Test: is_expired(&tok, 999) — no sleeping, no mocking
```

## Test doubles decision guide

| Situation | Use |
|-----------|-----|
| Pure function | No double needed |
| Needs filesystem | tempdir + real fs (integration-ish) or trait fake |
| Needs network | HTTP mock server or trait stub |
| Needs time | Inject clock |
| Needs randomness | Inject seed/RNG |
| Needs database | in-memory SQLite or repository fake |

## Anti-patterns

- **Testing implementation**: asserting internal state instead of outputs.
- **Brittle tests**: coupled to exact log strings, object identities.
- **Giant setup**: if Arrange takes 30 lines, extract a builder/factory.
- **Asserting nothing meaningful**: `assert!(result.is_ok())` alone rarely
  suffices — check the actual value.
- **Tests that can't fail**: tautologies, assertions on constants.
