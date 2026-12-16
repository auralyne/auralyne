---
name: Regression Testing
description: Convert every production bug into a permanent test so the same defect can never silently return.
version: 1.0.0
author: Auralyne
tags: []
---

# Regression Testing

## Purpose
Make bugs impossible to reintroduce — every fixed bug leaves behind a test
that fails if the bug returns.

## The bug → test workflow

1. **Reproduce first**: write a test that FAILS with the current buggy code.
   If you can't write the failing test, you don't understand the bug yet.
2. **Name it after the bug**: `regression_zip_slip_rejected`,
   `regression_null_config_doesnt_panic`.
3. **Fix the code** — test goes green.
4. **Commit test + fix together** — they tell the story.

```rust
// Regression: GHSA-xxxx — zip slip via crafted archive
#[test]
fn regression_zip_slip_rejected() {
    let zip = build_zip_with_entry("../escape.txt", b"pwned");
    let result = preview_zip(&zip);
    assert!(result.is_err(), "path traversal must be rejected");
}
```

## Regression suite hygiene

- Tag regression tests: `#[test]` + comment linking to issue/commit.
- Group them: `tests/regression.rs` or a `regression_` prefix.
- Review regression tests in PRs — a test that can't fail is worthless.
- Periodically verify they actually catch the bug: revert the fix temporarily,
  confirm the test fails, restore.

## Beyond unit regressions

- **Integration regressions**: the bug spanned modules — test the seam.
- **E2E regressions**: user-visible breakage — automate the user journey.
- **Performance regressions**: benchmarks with thresholds (careful with CI
  flakiness — use generous bounds or dedicated runners).
- **Data regressions**: schema migrations — test old data loads correctly.

## When NOT to add a regression test

- One-off environment issues (missing dep, wrong path) — fix env, not code.
- Bugs in third-party code you don't control — pin the version instead.
- Truly unreproducible flakes — investigate the flake itself, that's the bug.
