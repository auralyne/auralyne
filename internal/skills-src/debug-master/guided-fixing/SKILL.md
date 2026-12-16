---
name: Guided Fixing
description: Deliver fixes with explanation: minimal change, regression test, and prevention strategy.
version: 1.0.0
author: Auralyne
tags: []
---

# Guided Fixing

## Purpose
Fix the root cause cleanly, prove it works, and prevent recurrence — while
teaching the user enough to avoid the same bug class.

## Fix procedure

### 1. Minimal fix first

- Change the smallest amount of code that resolves the root cause.
- Don't refactor while fixing — separate concerns, separate commits.
- If the minimal fix is a workaround, say so explicitly and file the real fix.

### 2. Verify the fix

- Re-run the reproduction — it must now pass.
- Run the full relevant test suite — no regressions.
- Test adjacent scenarios: the bug class, not just the instance.
- If you can't fully verify, state exactly what you verified and what remains
  unverified.

### 3. Add the regression test

```rust
// The bug: path traversal via ../../ in skill import
#[test]
fn import_rejects_traversal() {
    let result = preview_zip(zip_with_entry("../../evil.sh"));
    assert!(result.is_err());
}
```

The test documents the bug AND prevents recurrence — highest-value artifact of
a debug session.

### 4. Explain the why

Structure the explanation:

- **What was wrong**: the mechanism, one paragraph.
- **Why it broke**: the assumption that was violated.
- **What the fix does**: how the change restores the invariant.
- **How to avoid it**: the pattern/lint/test that catches this class.

### 5. Prevention

Pick the strongest applicable prevention:

- Unit/integration test (best — executable documentation).
- Lint rule or type constraint (prevents the pattern entirely).
- Code review checklist item (catches human error).
- Documentation/ADR (prevents design-level recurrence).
- Monitoring/alerting (detects in production before users do).

## Fix anti-patterns

- `try/catch` around everything "to be safe" — hides bugs, not fixes them.
- Retry loops without understanding why it failed.
- Disabling the failing feature "temporarily" that becomes permanent.
- Fixing the symptom (null check) without asking why it's null.
