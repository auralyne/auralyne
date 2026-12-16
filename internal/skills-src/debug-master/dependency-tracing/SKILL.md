---
name: Dependency Tracing
description: Trace bugs through call chains, async flows, event handlers and cross-module interactions.
version: 1.0.0
author: Auralyne
tags: []
---

# Dependency Tracing

## Purpose
Follow a failure backwards through layers to find where correct code meets
incorrect assumptions.

## Building the call chain

1. **Start at the symptom** — the crash/error site.
2. **Walk backwards** — who called this? What arguments did they pass? What
   state did they assume?
3. **Mark trust boundaries** — IPC calls, file reads, network responses,
   deserialization: data crossing a boundary is UNTRUSTED until validated.
4. **Find the first wrong assumption** — the deepest point where reality
   diverged from what the code expected.

## Async & event tracing

Async bugs hide in ordering:

- Is the `await` actually awaited? (floating future = silent skip)
- Does the event fire before the listener registers?
- Are two async tasks racing on shared state?
- Does cancellation/timeout leave partial state?

Technique: add sequence numbers to log lines across async boundaries; the gap
in numbering reveals the lost/dropped step.

## Cross-module tracing (Tauri app context)

```
Frontend (React) → invoke('command') → Rust command → service → DB/fs
```

Trace the full path:

- Frontend: is the right payload sent? Is state updated optimistically?
- IPC boundary: are types serialized/deserialized correctly? Serde renames?
- Rust command: does it validate input? Does it spawn/block correctly?
- Service layer: transaction boundaries, error propagation.
- Persistence: is data actually written? Read-after-write consistency?

## Data-flow tracing

For data bugs, trace ONE value end-to-end:

- Where is it created? What transformations? Where is it consumed?
- At each step: is it the same value (immutable) or mutated? By whom?
- Print/hash the value at boundaries — find where it first becomes wrong.

## Tools

- Debugger breakpoints at boundaries (not everywhere — at trust edges).
- Structured logging with correlation IDs across async/process boundaries.
- `git blame`/`git log -L` on suspicious lines — when was this introduced?
