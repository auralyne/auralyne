---
name: Root Cause Analysis
description: Trace problems to their origin through dependency chains using 5-whys, fault trees, and change isolation.
version: 1.0.0
author: Auralyne
tags: []
---

# Root Cause Analysis

## Purpose
Find the deepest cause that, if fixed, prevents the entire failure class —
not just this instance.

## The 5 Whys (and when it fails)

Ask "why" iteratively until you reach a cause you can act on:

```
Q: Why did the download fail? A: Network timeout.
Q: Why timeout? A: Server didn't respond in 30s.
Q: Why no response? A: Server was single-threaded, blocked on disk.
Q: Why blocked? A: Synchronous fs call in request handler.
Q: Why synchronous? A: Legacy code predates async refactor.
→ Root cause: sync I/O in hot path. Fix: make handler async.
```

5 Whys fails when answers are guesses — verify each level with evidence.

## Fault tree analysis

For complex failures, enumerate causes top-down:

```
TOP: Install fails
├── Download fails
│   ├── Network error → check connectivity, proxy, TLS
│   ├── 404 asset → check release tag + asset name
│   └── Hash mismatch → corrupted download or wrong sha256
├── Extract fails
│   ├── Zip corrupt → re-download
│   └── Disk full → check space
└── Install fails
    ├── Permission denied → file locks, read-only dir
    └── Invalid manifest → schema validation
```

Test each branch systematically — don't stop at the first plausible one.

## Change isolation

- `git bisect` for regressions: finds the exact commit in O(log n) steps.
- `git log -p -- <file>` on recently changed files.
- Compare environments: works on machine A not B → diff env vars, versions,
  paths, permissions.
- Diff working vs. broken configs/data.

## Confirming root cause

Before declaring victory:

1. Reproduce the bug deterministically.
2. Apply the fix.
3. Verify the reproduction now passes.
4. Verify related scenarios (the bug class, not just the instance).
5. Check you didn't break adjacent behavior (run the test suite).
