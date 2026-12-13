---
name: I/O Optimization
description: Optimize file, network and database I/O: async patterns, batching, connection reuse, caching, and streaming.
version: 1.0.0
author: Auralyne
tags: []
---

# I/O Optimization

## Purpose
I/O is almost always the bottleneck — disk, network, database. Optimize the
pattern, not just the quantity.

## File I/O

### Async vs. sync
- **Never block the executor**: `std::fs` in async context stalls ALL tasks.
  Use `tokio::fs` or spawn_blocking for CPU-bound work.
- **Batch reads/writes**: one large read beats 1000 small ones.
- **Buffered I/O**: `BufReader`/`BufWriter` reduce syscall count.
- **Memory-mapped files**: for large files accessed repeatedly.

### Access patterns
- **Sequential > random**: sort accesses by file offset when possible.
- **Read-ahead**: prefetch data likely needed soon.
- **Write coalescing**: buffer small writes, flush in batches.

## Network I/O

### Connection management
- **Keep-alive**: reuse connections, don't reconnect per request.
- **Connection pools**: bounded pool size, checkout/checkin pattern.
- **HTTP/2**: multiplexing reduces connection overhead.
- **Timeouts**: connect, read, write, total — all bounded.

### Request optimization
- **Batch requests**: one request for 100 items beats 100 requests.
- **Compression**: gzip/brotli for text-heavy payloads.
- **Caching headers**: `Cache-Control`, `ETag` — let clients cache.
- **CDN/edge**: serve static assets from edge locations.

## Database I/O

### Query optimization
- **Indexes**: on WHERE, JOIN, ORDER BY columns — but indexes cost write
  performance and storage.
- **EXPLAIN QUERY PLAN**: understand the query plan before optimizing.
- **Avoid N+1**: one query for all related data, not one per parent row.
- **Prepared statements**: reuse query plans, prevent injection.

### Transaction patterns
- **Batch transactions**: group related writes in one transaction.
- **Read replicas**: route reads to replicas, writes to primary.
- **Connection pooling**: don't open/close per query.

### SQLite specifics (Auralyne context)
- **WAL mode**: concurrent reads + single writer.
- **PRAGMA tuning**: `synchronous=NORMAL`, `cache_size`, `mmap_size`.
- **Prepared statements**: `stmt.query(params)` not string formatting.
- **VACUUM**: reclaim space after bulk deletes.

## Streaming pattern

```rust
// Process large file without loading into memory
let file = File::open(path)?;
let reader = BufReader::new(file);
for line in reader.lines() {
    let line = line?;
    process_line(&line); // constant memory
}
```

## I/O anti-patterns

- **Sync I/O in async context** — blocks the entire runtime.
- **Polling instead of events** — wasted CPU checking "is it ready yet?".
- **Unbounded queues** — memory grows if consumer is slower than producer.
- **Ignoring backpressure** — if you can't keep up, slow down the producer.
