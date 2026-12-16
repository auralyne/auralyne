---
name: Scalability
description: Anticipate growth: identify bottlenecks early and design evolution triggers instead of premature scaling.
version: 1.0.0
author: Auralyne
tags: []
---

# Scalability

## Purpose
Ensure the architecture can grow 10x without a rewrite — by knowing exactly
where it will break first and what to do about it.

## Procedure

1. **Quantify the load** — requests/sec, data volume, concurrent users,
   message rates. Use real numbers from usage or reasonable estimates.
2. **Find the first bottleneck** — almost always one of: CPU-bound loop,
   synchronous I/O on the UI path, single-writer database, unbounded memory
   growth, O(n²) algorithm, chatty IPC.
3. **Apply the scale ladder** in order — exhaust cheap options first:
   - Algorithmic: better complexity beats more hardware.
   - Caching: memoize, index, cache-in-front-of-slow-path.
   - Batching: collect small operations into bulk operations.
   - Async/pipelining: overlap I/O waits.
   - Partitioning: shard data or work by key.
   - Replication/distribution: last resort, highest cost.
4. **Define trigger points** — "when X exceeds Y, do Z." Triggers turn scaling
   from a guess into a plan.

## Desktop-app specifics (Tauri context)

- WebView rendering is the UI bottleneck — virtualize long lists, memoize
  expensive renders, move heavy compute off the UI thread.
- Rust backend: prefer `tokio` tasks over threads; bound channel capacities to
  apply backpressure.
- SQLite: WAL mode, prepared statements, indexes on query paths, avoid N+1.
- File I/O: stream large files; never load multi-GB assets into memory.

## Capacity planning table

| Resource | Current | 10x projection | Mitigation | Trigger |
|----------|---------|----------------|------------|---------|
| skill catalog entries | 50 | 500 | index + lazy descriptors | >200 entries |
| chat history rows | 10k | 100k | pagination + archive | >50k |
| concurrent model downloads | 1 | 4 | queue with limits | user demand |

## Anti-patterns

- Scaling infrastructure before profiling proves the bottleneck.
- "It will scale" with no numbers behind it.
- Premature sharding of data that fits in RAM.
