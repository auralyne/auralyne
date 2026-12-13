---
name: Readability
description: Make code self-explanatory through naming, structure, formatting and reducing cognitive load.
version: 1.0.0
author: Auralyne
tags: []
---

# Readability

## Purpose
A reader should understand what code does at their current zoom level without
needing to open other files — and understand *why* when they zoom in.

## Techniques

### Naming as documentation
- Variables named for what they hold, functions for what they do.
- Loop variables: `for skill in skills` not `for s in list`.
- Booleans read as propositions: `if is_valid && has_permission`.

### Structure for scanning
- Blank lines separate logical phases (setup → work → cleanup).
- Consistent indentation — let the formatter own it.
- Early returns keep the happy path at the left margin.
- Related code stays together; unrelated code gets distance.

### Reduce cognitive load
- One concept per function — the reader holds one idea at a time.
- Locality: define things near their use.
- Hide complexity behind well-named operations: `install_verified_archive()`
  is clearer than 40 lines of inline steps.
- Symmetry: similar operations should look similar — parallel structure aids
  pattern recognition.

### Comments that earn their place
- Explain WHY: `// retry 3x because the API flakes under load (see ADR-7)`.
- Warn about traps: `// do NOT reorder — checksum must be verified first`.
- Reference specs: `// RFC 7231 §6.5.4`.

### Formatting
- Follow the language formatter religiously — consistency is readability.
- Line length: ~100 chars is a good default — long enough for expression,
  short enough to scan.
- Align related declarations; don't align everything (it fights the
  formatter).

## The 30-second test

Give a competent engineer 30 seconds on a function. They should be able to
say: what it takes, what it returns, what it might break. If not, rename,
split, or comment.
