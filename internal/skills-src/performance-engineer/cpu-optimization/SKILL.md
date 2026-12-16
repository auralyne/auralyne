---
name: CPU Optimization
description: Reduce CPU work: eliminate redundant computation, improve cache locality, enable vectorization, parallelize hot paths.
version: 1.0.0
author: Auralyne
tags: []
---

# CPU Optimization

## Purpose
Make code do less work or do it faster — measured in cycles, not guesses.

## CPU optimization techniques

### Eliminate redundant work
- **Hoist invariants**: compute loop-invariant values outside loops.
- **Memoize**: cache results of expensive pure functions.
- **Lazy evaluation**: compute only what's needed.
- **Short-circuit**: `&&`/`||` order — cheapest/most-discriminating first.

### Improve cache locality
- **Sequential access**: iterate arrays in order, not random.
- **Struct-of-arrays**: group same-type fields for cache-line efficiency.
- **Prefetch**: hint at upcoming data access.
- **Avoid pointer chasing**: linked lists → arrays where possible.

### Enable vectorization (SIMD)
- Contiguous arrays, no branches in inner loop.
- `#[repr(C)]` structs for predictable layout.
- Compiler flags: `-O3`, `-march=native` (with caution for portability).
- Intrinsics or `std::simd` where stable.

### Parallelization
- **Embarrassingly parallel**: independent items → threads/rayon.
- **Data parallelism**: split data, process in parallel, merge results.
- **Pipeline parallelism**: stages overlap (download while processing).
- **Async I/O**: overlap waits, don't block threads.

```rust
// Rayon parallel map — near-linear speedup for CPU-bound work
use rayon::prelude::*;
let results: Vec<_> = items.par_iter().map(expensive_fn).collect();
```

### Branch optimization
- Sort data to make branches predictable.
- Branchless code for simple conditionals: `mask = (a > b) as u32`.
- Lookup tables for dense mappings (256-entry table vs. 8 comparisons).

## What to avoid

- **Over-parallelization**: thread overhead exceeds work saved for small inputs.
  Threshold: only parallelize above ~10K items.
- **False sharing**: threads writing adjacent memory locations — pad structs.
- **Lock contention**: parallel code with shared mutable state can be slower
  than sequential. Profile before and after.
- **Premature SIMD**: scalar code that's already fast enough doesn't need
  vectorization complexity.
