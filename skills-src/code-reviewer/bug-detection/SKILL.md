---
name: Bug Detection
description: Spot potential bugs by tracing execution paths, checking invariants, and testing edge cases mentally.
version: 1.0.0
author: Auralyne
tags: []
---

# Bug Detection

## Purpose
Find defects before they ship by systematically exercising the code in your
head — and by writing the test that would have caught them.

## Tracing technique

For each function, ask: "What are ALL the ways this can exit?"

- Every `return`, `?`, `panic!`/`unwrap`, `break`, `continue`.
- For each exit: is state consistent? Are resources released? Is the caller
  prepared for this result?

## Invariant checklist

- **Null/empty**: what happens with empty string, empty vec, None/null, 0,
  negative numbers?
- **Bounds**: index arithmetic, slice ranges, off-by-one in loops.
- **Overflow**: integer arithmetic near MAX; float NaN/Infinity.
- **Ordering**: does the code assume sorted input that isn't guaranteed?
- **Concurrency**: two threads touching the same state — is there a lock, an
  atomic, or a happens-before edge?
- **Time**: timezones, DST, clock skew, timeout-vs-work-duration confusion.
- **Encoding**: UTF-8 boundaries, unicode normalization, locale-dependent
  sorting/formatting.

## State machine thinking

For stateful code, enumerate the states and transitions:

```
States: idle → downloading → verifying → installing → done | failed
Check: can `installing` be reached without `verifying`? Can `failed` retry?
Is there a transition that skips cleanup?
```

## The "what would the test look like" test

For every suspicious path, write the failing test mentally:

```rust
#[test]
fn rejects_path_traversal() {
    let r = install("../../etc/passwd");
    assert!(r.is_err());
}
```

If you can't imagine the test, you haven't understood the bug yet.

## High-yield bug patterns

- `unwrap()`/`expect()` on fallible external input.
- Missing `await` (floating promise / unpolled future).
- `==` instead of `equals` on arrays/objects (reference equality).
- Regex/validation that accepts empty string when it shouldn't.
- Cache returning stale data after mutation — missing invalidation.
- Error swallowed by empty `catch`/`map_err(|_| ...)`.
