---
name: Integration Testing
description: Verify module interactions, database behavior, IPC boundaries and file-format handling with real components.
version: 1.0.0
author: Auralyne
tags: []
---

# Integration Testing

## Purpose
Verify that units work correctly TOGETHER — the seams where bugs actually
live (serialization, transactions, lifecycle).

## What to integrate-test

### Database layer
- Real SQLite (temp file or `:memory:`) — test migrations, constraints,
  transactions, rollback.
- Never mock the DB in integration tests — the point is testing real SQL.

```rust
#[test]
fn skill_install_is_atomic() {
    let db = test_db();
    db.begin().unwrap();
    db.insert_skill("a").unwrap();
    db.rollback().unwrap();
    assert!(db.get_skill("a").is_none()); // rollback worked
}
```

### IPC boundary (Tauri)
- Command serialization: does the frontend payload deserialize correctly?
- Error propagation: does a Rust error reach the frontend as a readable
  message?
- Event flow: does a backend event reach the subscribed listener?

### File formats
- Real zip files with real SKILL.md content — test the actual parser.
- Corrupt/truncated files — does the pipeline reject gracefully?
- Path traversal attempts — security-critical, always tested.

### Module seams
- skills.rs ↔ import.rs: preview → install round-trip.
- catalog.rs ↔ content_sync.rs: index fetch → descriptor fetch → cache.

## Setup & teardown

- Each test gets a fresh tempdir — no shared state between tests.
- Clean up tempdirs in teardown (or use RAII guards).
- For expensive setup (DB migrations), share via lazy static — but ensure
  tests don't depend on each other's mutations.

## Speed budget

- Integration tests: <1s each ideally, <5s acceptable.
- If slower, ask: is the slowness testing something valuable (real I/O) or
  accidental (sleep, network)?
- Mark slow tests explicitly so they can run in a separate CI job.
