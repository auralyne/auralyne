---
name: Root Cause Analysis
description: Find root causes: 5-whys, fishbone diagrams, fault trees, and distinguishing causes from symptoms.
version: 1.0.0
author: Auralyne
tags: []
---

# Root Cause Analysis

## Purpose
Fix the disease, not the symptom — root cause fixes prevent recurrence.

## Symptom vs. cause

```
Symptom: "App crashes on startup"
Surface cause: null pointer in renderer
Root cause: async init not awaited before render
Deeper root: race condition introduced in refactor, missing await test
```

The fix at surface level (null check) leaves the race — it recurs.

## Techniques

### 5 Whys
Ask why iteratively until reaching actionable cause:

```
Why crash? → Null pointer
Why null? → State not initialized
Why not init? → Init is async
Why not awaited? → Missing await in commit abc123
Why missing? → No test covered init ordering
→ Root cause: missing await + missing test
```

Each "why" needs evidence — guessing whys produces fiction.

### Fishbone (Ishikawa)

```
                    ┌─ People
        ┌───────────┼───────────┐
        │           │           │
   ┌────┴────┐  ┌───┴───┐  ┌───┴───┐
   │ Process │  │Technology│ Data │
   └─────────┘  └───────┘  └─────┘
```

Categories: People, Process, Technology, Environment, Materials, Measurement.
Brainstorm causes per category — often multiple root causes.

### Fault tree analysis

```
TOP: System unavailable
├── AND: Database down
│   ├── Hardware failure
│   └── OR: Failover failed
│       ├── Replication lag
│       └── DNS propagation
└── OR: App crash
    ├── OOM
    └── Unhandled exception
```

Work top-down, AND/OR gates show combinations needed for failure.

## Verification

Before declaring root cause:
1. Reproduce the failure deterministically.
2. Apply the fix at the identified root level.
3. Verify reproduction passes.
4. Verify the bug CLASS can't recur (related scenarios).
5. Check prevention mechanism exists (test, lint, process).
