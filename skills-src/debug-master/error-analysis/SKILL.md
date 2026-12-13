---
name: Error Analysis
description: Interpret error messages, stack traces, exit codes and logs to extract the real failure signal.
version: 1.0.0
author: Auralyne
tags: []
---

# Error Analysis

## Purpose
Extract maximum information from failure output before touching code.

## Reading stack traces

- Start at the TOP for interpreted languages (Python, JS) — the innermost
  frame is where it broke; the BOTTOM shows who called it.
- For compiled languages (Rust, C++) the panic message + `RUST_BACKTRACE=1`
  gives the chain — read it bottom-up from `main` if confused.
- Identify the error TYPE first: panic vs. error-return vs. assertion vs.
  timeout — each implies a different debugging path.

## Common error patterns

| Error | Likely causes | First check |
|-------|---------------|-------------|
| `undefined is not a function` | wrong import, race in init, typo | call site + import |
| `cannot find module` | missing dep, wrong cwd, casing | resolve path manually |
| `EACCES`/`Permission denied` | file locks, AV, path ownership | try same op outside app |
| `timeout`/`ETIMEDOUT` | network, deadlock, slow resource | is it waiting or computing? |
| `out of memory` | leak, unbounded buffer, huge input | memory profile over time |
| `deadlock`/`freeze` | lock ordering, sync-in-async | thread/lock dump |
| assertion failed | invariant violated | what assumed true? |

## Log analysis

- Last log line before failure = boundary of working state.
- Look for the FIRST anomaly, not the last — earlier warnings often predict.
- Correlate timestamps across processes/services.
- Grep for the error code, then widen to the operation that preceded it.

## Exit codes & signals

- 0 = success, 1 = general error, 2 = misuse, 126/127 = permission/not found,
  128+n = killed by signal n, 137 = SIGKILL (often OOM).
- 139/segfault = memory bug — use ASan/valgrind/Debug build.
- 124 = timeout (GNU timeout) — the program hung, didn't crash.

## Structured approach

1. Quote the FULL error, not just the headline.
2. Classify: syntax/compile, runtime, logic, environment, resource.
3. Form the first hypothesis from the error TYPE + location.
4. Verify against code — does the reported line actually do what the error
   claims?
