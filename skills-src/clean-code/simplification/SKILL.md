---
name: Simplification
description: Reduce complexity: flatten nesting, replace conditionals with data, remove indirection, delete speculative code.
version: 1.0.0
author: Auralyne
tags: []
---

# Simplification

## Purpose
Complexity is the enemy of correctness — every branch, every indirection is
a place bugs hide. Simplify relentlessly, but only with a safety net.

## Techniques

### Flatten nesting
- Guard clauses: `if (!ok) return err;` at the top beats `if (ok) { ... }`.
- Invert conditions to exit early — the happy path stays at margin 0.
- Extract nested blocks into named functions — depth ≤3 is a good ceiling.

### Replace conditionals with data
- Switch on type/status → lookup table or polymorphic dispatch.
- Long if/else chains assigning values → map/dictionary.
- Boolean flag parameters → split into two functions or enum.

```python
# Before: flag argument + nested logic
def send(msg, urgent=False): ...

# After: explicit operations
def send_urgent(msg): ...
def send_normal(msg): ...
```

### Remove indirection
- Pass-through wrappers: call the real function directly.
- Single-implementation interfaces: inline unless polymorphism is real.
- Getter/setter pairs in same module: access the field (within encapsulation
  rules).

### Delete speculative code
- Parameters never passed, branches never taken, config options never used.
- "Might need it later" abstractions — YAGNI.
- Commented-out code, TODO comments older than the project.

### Consolidate duplication
- Rule of three: extract on third occurrence.
- Similar functions differing in one step → parameterize or template.
- Parallel hierarchies that always change together → merge.

## Constraints

- Simplify ONLY with tests green — simplification without verification is
  gambling.
- Preserve behavior exactly — if behavior must change, that's a separate
  commit/PR.
- Don't simplify what isn't broken and isn't confusing — churn has cost.
