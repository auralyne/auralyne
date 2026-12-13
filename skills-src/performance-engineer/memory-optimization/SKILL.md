---
name: Memory Optimization
description: Reduce memory usage: eliminate leaks, minimize allocations, use compact data structures, stream large data.
version: 1.0.0
author: Auralyne
tags: []
---

# Memory Optimization

## Purpose
Keep memory usage bounded and efficient — critical for desktop apps, mobile,
and any long-running process.

## Memory problem types

### Leaks — memory grows forever
- **Unbounded caches**: no size limit, no eviction.
- **Unclosed resources**: files, sockets, listeners never released.
- **Circular references**: GC can't collect (JS/Python specific).
- **Growing buffers**: logs, history, queues with no cap.

Detection: heap snapshots over time, allocator stats, RSS monitoring.

### Excessive allocation — churn
- Allocating in hot loops: `String::new()` per iteration vs. reusing buffer.
- Copying large structures when references suffice.
- Boxing/heap-allocating small values unnecessarily.
- Creating objects that could be stack-allocated or pooled.

### Oversized structures
- Loading entire files into memory when streaming suffices.
- Storing all results when only aggregates needed.
- Using `Vec<T>` when `HashMap<K,V>` is more appropriate (or vice versa).
- Unicode strings stored as UTF-32 when UTF-8 suffices.

## Techniques

### Allocation reduction
```rust
// Bad: allocates per iteration
for item in items {
    let s = format!("{}", item); // new String each time
    process(&s);
}

// Good: reuse buffer
let mut buf = String::with_capacity(64);
for item in items {
    buf.clear();
    write!(buf, "{}", item).unwrap();
    process(&buf);
}
```

### Streaming vs. loading
```rust
// Bad: loads entire file
let content = fs::read_to_string(path)?; // 2GB file = 2GB RAM

// Good: stream line by line
let file = File::open(path)?;
for line in BufReader::new(file).lines() {
    process(line?);
}
```

### Compact representations
- `Vec<bool>` → bitvec (8x smaller).
- `String` keys → interned IDs (u32 instead of String).
- Sparse data → HashMap instead of dense array.
- Struct-of-arrays for SIMD-friendly layout.

### Object pools & arenas
- Reuse expensive-to-create objects (connections, buffers).
- Arena allocation for batch processing — allocate once, free once.

## Measurement

- **Heaptrack/valgrind**: allocation counts, sizes, lifetimes.
- **Custom allocators**: track bytes allocated/freed.
- **RSS monitoring**: `ps`, `/proc/self/status`, platform APIs.
- **Before/after benchmarks**: same workload, compare peak memory.
