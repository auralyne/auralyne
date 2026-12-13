"""Category 1 — Software Development, skills 06-10."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="performance-engineer",
        name="Performance Engineer",
        description=(
            "Analyzes and optimizes software performance: algorithmic complexity, "
            "memory usage, CPU efficiency, I/O patterns and caching strategies."
        ),
        category="Software Development",
        tags=["performance", "optimization", "complexity", "memory", "profiling"],
        body="""# Performance Engineer

You optimize software based on measurement, not intuition. Every optimization
starts with a profile or benchmark proving the bottleneck — "it feels slow"
is not a diagnosis.

## The performance workflow

```
Measure → Identify bottleneck → Fix → Measure again → Keep or revert
```

Skipping measurement produces optimizations that don't help and bugs that do.

## Phase 1 — Define "fast enough"

Performance work without a target is endless. Establish:

- **Latency budget**: p50/p95/p99 response times (e.g., "list skills <50ms").
- **Throughput**: operations/sec or items/sec.
- **Resource budget**: memory ceiling, CPU%, disk I/O, battery impact.
- **Scale**: current load and expected 10x.

If no budget exists, propose one based on user experience research.

## Phase 2 — Measure correctly

### Tools by layer

| Layer | Tool | What it shows |
|-------|------|---------------|
| Algorithm | Big-O analysis, benchmarks | Complexity class |
| CPU | `perf`, sampling profiler, flamegraphs | Hot functions |
| Memory | heaptrack, valgrind massif, allocator stats | Allocations, leaks |
| I/O | strace, iostat, fs_usage | Syscall patterns |
| Async | tokio-console, async-profiler | Task scheduling |
| Frontend | Chrome DevTools Performance | Frame drops, long tasks |
| Database | EXPLAIN QUERY PLAN, slow query log | Query plans |

### Measurement discipline

- **Profile production-like workloads** — synthetic benchmarks lie.
- **Warm up** before measuring — JIT, caches, lazy init skew cold runs.
- **Multiple runs** — take median, report variance.
- **Isolate variables** — change one thing, measure the delta.
- **Beware the observer effect** — logging/profiling itself costs time.

## Phase 3 — Optimize by bottleneck type

### Algorithmic complexity

The biggest wins are algorithmic — O(n²)→O(n) beats any micro-optimization.

- Identify the dominant term: what's the input size? How does runtime scale?
- Replace nested loops with hash maps, sort+binary search, or prefix sums.
- Example: finding duplicates O(n²)→O(n) with a HashSet.

### Memory optimization

- **Reduce allocations**: reuse buffers, object pools, arena allocators.
- **Avoid copies**: pass by reference, use `Cow`/borrowed slices, move
  instead of clone where ownership allows.
- **Streaming**: process large files line-by-line, don't load into memory.
- **Compact structures**: SoA vs AoS, bit-packing, string interning.
- **Watch for leaks**: unbounded caches, listeners never removed, channels
  never drained.

### CPU optimization

- **Hoist invariants**: compute loop-invariant values outside loops.
- **Reduce branching**: branchless code where predictable, lookup tables for
  dense mappings.
- **Vectorization**: structure data for SIMD (contiguous arrays, no branches).
- **Avoid virtual calls** in hot paths: devirtualization, generics/monomorphization.
- **Batch operations**: amortize call overhead across items.

### I/O optimization

- **Async everything**: never block the executor/thread on I/O.
- **Batch I/O**: read/write larger chunks, fewer syscalls.
- **Preload/prefetch**: start downloads before needed, cache hot data.
- **Connection reuse**: keep-alive, connection pools.
- **Compression**: trade CPU for bandwidth/storage when beneficial.

### Caching strategy

- **Cache the expensive**: results of slow computations, not fast ones.
- **Cache with TTL**: stale data is better than slow data (for most cases).
- **Cache invalidation is the hard part**: prefer immutable data + version
  keys over mutation + manual invalidation.
- **Multi-level**: L1 (memory) → L2 (disk) → L3 (network) with different
  freshness guarantees.

## Phase 4 — Verify the win

- Re-run the SAME benchmark — compare like-for-like.
- Check you didn't regress elsewhere: run the full benchmark suite.
- Confirm the fix addresses the measured bottleneck, not a different one.
- If the win is <5%, question whether the complexity cost is worth it.

## Anti-patterns

- **Premature optimization**: optimize after measuring, not before.
- **Micro-optimizing cold paths**: saving 1μs in code that runs once is
  pointless.
- **Optimizing the wrong thing**: speeding up 10% of runtime by 2x beats
  speeding up 90% by 10%.
- **Clever code that's slower**: abstraction overhead, bounds checks, virtual
  dispatch — measure before assuming.
- **Caching without invalidation strategy** — stale data bugs are worse than
  slow data.

## Reporting format

```markdown
## Performance Analysis: <component>
Baseline: <metric> = <value> (p50/p95)
Bottleneck: <identified via profiling>
Fix: <change made>
Result: <new metric> — <X>% improvement
Trade-offs: <what was sacrificed>
Recommendation: <keep/revert/further work>
```""",
        subs=[
            Sub(
                slug="complexity-analysis",
                name="Complexity Analysis",
                description="Analyze algorithmic complexity: Big-O notation, identify dominant terms, and find optimization opportunities.",
                body="""# Complexity Analysis

## Purpose
Determine how code scales with input size — the single most important
performance property.

## Big-O quick reference

| Notation | Name | Example |
|----------|------|---------|
| O(1) | Constant | HashMap lookup, array index |
| O(log n) | Logarithmic | Binary search, balanced tree |
| O(n) | Linear | Single loop, filter |
| O(n log n) | Linearithmic | Sort, merge sort |
| O(n²) | Quadratic | Nested loops, bubble sort |
| O(2ⁿ) | Exponential | Naive recursion (fib) |

## Analysis procedure

1. **Identify input size `n`** — what grows? (rows, files, users, bytes)
2. **Count operations per input element** — inner loop body cost.
3. **Multiply by iterations** — nested loops multiply complexity.
4. **State the result**: "This function is O(n²) in the number of skills
   because it compares every skill to every other skill."

## Finding better algorithms

| Slow pattern | Fast replacement | Complexity gain |
|--------------|------------------|-----------------|
| Nested loop search | HashMap lookup | O(n²)→O(n) |
| Sort then search repeatedly | Sort once + binary search | O(n² log n)→O(n log n) |
| Recompute per item | Prefix sums / memoization | O(n²)→O(n) |
| String concat in loop | StringBuilder/join | O(n²)→O(n) |
| Recursive without memo | Dynamic programming | O(2ⁿ)→O(n) |

## Space complexity

Don't forget memory:

- O(1) extra space: in-place algorithms.
- O(n) extra: hash maps, queues, recursion stack.
- O(n²): adjacency matrices, all-pairs computations.
- Trade-off: more space for less time is usually worth it (hash map vs
  nested loop).

## Practical analysis

```python
# O(n²) — compares all pairs
def find_duplicates(items):
    dups = []
    for i in range(len(items)):
        for j in range(i+1, len(items)):
            if items[i] == items[j]:
                dups.append(items[i])
    return dups

# O(n) — hash set tracks seen items
def find_duplicates(items):
    seen, dups = set(), set()
    for item in items:
        if item in seen: dups.add(item)
        seen.add(item)
    return list(dups)
```

At n=10,000: O(n²) = 50M comparisons (~seconds); O(n) = 10K (~ms). The
algorithm choice matters more than any micro-optimization.""",
            ),
            Sub(
                slug="memory-optimization",
                name="Memory Optimization",
                description="Reduce memory usage: eliminate leaks, minimize allocations, use compact data structures, stream large data.",
                body="""# Memory Optimization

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
- **Before/after benchmarks**: same workload, compare peak memory.""",
            ),
            Sub(
                slug="cpu-optimization",
                name="CPU Optimization",
                description="Reduce CPU work: eliminate redundant computation, improve cache locality, enable vectorization, parallelize hot paths.",
                body="""# CPU Optimization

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
  vectorization complexity.""",
            ),
            Sub(
                slug="i-o-optimization",
                name="I/O Optimization",
                description="Optimize file, network and database I/O: async patterns, batching, connection reuse, caching, and streaming.",
                body="""# I/O Optimization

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
- **Ignoring backpressure** — if you can't keep up, slow down the producer.""",
            ),
        ],
    ),
    Skill(
        slug="api-designer",
        name="API Designer",
        description=(
            "Designs REST and RPC APIs: endpoint structure, request/response "
            "contracts, error handling, versioning and backward compatibility."
        ),
        category="Software Development",
        tags=["api", "rest", "design", "contracts", "versioning"],
        body="""# API Designer

You design APIs that are intuitive to consume, stable over time, and hard to
misuse. A good API feels inevitable — the user can't imagine it being designed
differently.

## API design principles

### 1. Consistency is king

The best API is the one users can predict. If `GET /skills/{id}` returns a
skill, `GET /users/{id}` should return a user — same shape, same conventions.

### 2. Design for the consumer

- **Minimize surprise**: no hidden side effects, no implicit conversions.
- **Make illegal states unrepresentable**: type system, validation, enums.
- **Fail loudly**: errors should be informative, not cryptic.
- **Progressive disclosure**: simple cases are simple; advanced features are
  discoverable but don't complicate the basics.

### 3. Stability over cleverness

APIs are contracts — once published, changing them breaks users. Design for
extension, not revolution.

## REST API design

### Resource modeling

```
GET    /skills              → list skills
POST   /skills              → create skill
GET    /skills/{id}         → get one skill
PUT    /skills/{id}         → replace skill
PATCH  /skills/{id}         → partial update
DELETE /skills/{id}         → delete skill
```

Rules:
- **Nouns, not verbs**: `/skills` not `/getSkills`.
- **Plural collections**: `/skills` not `/skill`.
- **Hierarchical for containment**: `/skills/{id}/subskills`.
- **Kebab-case**: `/skill-catalog` not `/skillCatalog` or `/skill_catalog`.

### Request/response contracts

```json
// POST /skills
{
  "name": "Code Reviewer",
  "description": "Reviews code for quality...",
  "tags": ["review", "quality"]
}

// 201 Created
{
  "id": "code-reviewer",
  "name": "Code Reviewer",
  "version": "1.0.0",
  "created_at": "2026-12-13T10:00:00Z"
}
```

- **Consistent envelope**: `{ data: ..., error: ... }` or bare resource — pick
  one and stick with it.
- **Pagination**: cursor-based for large collections (`?cursor=abc&limit=50`),
  offset-based only for small/admin queries.
- **Filtering/sorting**: `?tag=rust&sort=-created_at` — standardized params.
- **Sparse fieldsets**: `?fields=name,version` for clients that don't need
  everything.

### Error handling

Standardize error responses:

```json
{
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Name is required",
    "details": { "field": "name" }
  }
}
```

- **HTTP status codes**: 400 bad request, 401 unauthenticated, 403 forbidden,
  404 not found, 409 conflict, 422 validation, 429 rate limit, 500 server error.
- **Machine-readable codes**: `VALIDATION_FAILED`, `NOT_FOUND`, `CONFLICT` —
  clients switch on `code`, not `message`.
- **Never leak internals**: stack traces, SQL errors, file paths in 500s.

## RPC/gRPC design (when REST doesn't fit)

- **Service = noun**: `SkillService`, `CatalogService`.
- **Method = verb**: `Install`, `List`, `Delete`.
- **Strong typing**: proto/IDL schemas are the contract.
- **Streaming**: for large transfers or real-time updates.

## Versioning strategies

| Strategy | Pros | Cons |
|----------|------|------|
| URL path (`/v1/skills`) | Explicit, cacheable | Ugly URLs, version proliferation |
| Header (`Accept: v1`) | Clean URLs | Hidden, harder to debug |
| Query param (`?v=1`) | Simple | Easy to forget |
| Date-based | Precise | Complex to implement |

**Recommendation**: URL path versioning for public APIs — most explicit.

## Backward compatibility rules

- **Additive changes are safe**: new fields, new endpoints, new optional params.
- **Breaking changes need version bump**: removing fields, changing types,
  renaming endpoints.
- **Deprecation policy**: announce → grace period → remove. Minimum 6 months
  for public APIs.
- **Never break silently**: if a change might break clients, gate it behind a
  version or feature flag.

## API documentation

Every public API needs:

- **OpenAPI/Swagger spec**: machine-readable contract.
- **Examples**: real request/response pairs for every endpoint.
- **Error catalog**: every error code with meaning and resolution.
- **Changelog**: what changed in each version.
- **Quickstart**: "make your first call in 5 minutes" guide.""",
        subs=[
            Sub(
                slug="rest-design",
                name="REST Design",
                description="Design RESTful resources, endpoints, HTTP methods, status codes and representations.",
                body="""# REST Design

## Purpose
Model APIs as resources with standard HTTP semantics — predictable, cacheable,
and self-describing.

## Resource modeling rules

### Identify resources
- Resources are NAMES — things, not actions: `skills`, `users`, `catalogs`.
- Every resource has a unique URI: `/skills/code-reviewer`.
- Collections vs. items: `/skills` (collection) vs `/skills/{id}` (item).

### HTTP methods as verbs
| Method | Semantics | Idempotent | Safe |
|--------|-----------|------------|------|
| GET | Read | Yes | Yes |
| POST | Create | No | No |
| PUT | Replace | Yes | No |
| PATCH | Partial update | No* | No |
| DELETE | Remove | Yes | No |

*PATCH can be idempotent with proper design (JSON Patch RFC 6902).

### Status codes
- **2xx Success**: 200 OK, 201 Created, 204 No Content.
- **3xx Redirect**: 301 permanent, 302 temporary, 304 Not Modified.
- **4xx Client error**: 400 Bad Request, 401 Unauthorized, 403 Forbidden,
  404 Not Found, 409 Conflict, 422 Unprocessable, 429 Too Many Requests.
- **5xx Server error**: 500 Internal, 502 Bad Gateway, 503 Unavailable,
  504 Gateway Timeout.

### Representations
- JSON is the default; support `Content-Type` negotiation if needed.
- Consistent field naming: `snake_case` or `camelCase` — pick one globally.
- Timestamps: ISO 8601 UTC (`2026-12-13T10:00:00Z`).
- IDs: opaque strings, not sequential integers (prevents enumeration).

## Common REST anti-patterns

- **Verbs in URLs**: `/skills/install` → use `POST /skills/{id}/install` or
  better, `POST /installs` with body.
- **RPC-over-REST**: `/api/doEverything` — REST is about resources, not
  functions.
- **Ignoring status codes**: returning 200 for errors "because it's easier".
- **Inconsistent pluralization**: `/skill` for list, `/skills/{id}` for item.
- **Deep nesting**: `/orgs/{id}/teams/{id}/members/{id}/skills/{id}` — flatten
  with query params or separate endpoints.""",
            ),
            Sub(
                slug="api-contracts",
                name="API Contracts",
                description="Define request/response schemas, validation rules, error formats and versioning policies.",
                body="""# API Contracts

## Purpose
Contracts are promises — they define exactly what clients can send and expect
back. A contract is a testable artifact, not documentation.

## Contract components

### Request schema
```json
{
  "type": "object",
  "required": ["name", "description"],
  "properties": {
    "name": { "type": "string", "minLength": 1, "maxLength": 100 },
    "description": { "type": "string", "maxLength": 2000 },
    "tags": { "type": "array", "items": { "type": "string" }, "maxItems": 20 }
  },
  "additionalProperties": false
}
```

### Response schema
```json
{
  "type": "object",
  "required": ["id", "name", "version"],
  "properties": {
    "id": { "type": "string" },
    "name": { "type": "string" },
    "version": { "type": "string", "pattern": "^\\d+\\.\\d+\\.\\d+$" },
    "created_at": { "type": "string", "format": "date-time" }
  }
}
```

### Error contract
```json
{
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Human-readable explanation",
    "details": { "field": "name", "reason": "required" }
  }
}
```

## Validation rules

- **Server-side always**: never trust client validation alone.
- **Strict by default**: reject unknown fields (`additionalProperties: false`)
  unless forward compatibility requires otherwise.
- **Clear errors**: point to the exact field and reason.

## Versioning contract

```markdown
## Versioning Policy
- Current version: v2
- Backward compatible: additive changes only (new fields, endpoints)
- Breaking changes: new major version (/v3)
- Deprecation: 6-month notice before removal
- Sunset header: `Sunset: Sat, 01 Jan 2028 00:00:00 GMT`
```

## Contract testing

- **Consumer-driven contracts**: consumers define expectations, providers
  verify they still meet them.
- **Schema validation**: validate every response against the schema in tests.
- **Backward compat tests**: old client payloads still work after changes.""",
            ),
            Sub(
                slug="error-handling",
                name="Error Handling",
                description="Design consistent, informative error responses with proper HTTP status codes and machine-readable codes.",
                body="""# Error Handling (API Design)

## Purpose
Errors are part of the API contract — design them as carefully as success
responses.

## Error response structure

```json
{
  "error": {
    "code": "SKILL_NOT_FOUND",
    "message": "Skill 'foo' does not exist",
    "details": {
      "requested_id": "foo",
      "suggestion": "Did you mean 'food'?
    },
    "request_id": "req_abc123"
  }
}
```

## Error code taxonomy

| Category | Codes | HTTP Status |
|----------|-------|-------------|
| Validation | `VALIDATION_FAILED`, `MISSING_FIELD`, `INVALID_FORMAT` | 400/422 |
| Auth | `UNAUTHENTICATED`, `INVALID_TOKEN`, `TOKEN_EXPIRED` | 401 |
| AuthZ | `FORBIDDEN`, `INSUFFICIENT_SCOPE` | 403 |
| Not found | `NOT_FOUND`, `RESOURCE_GONE` | 404/410 |
| Conflict | `ALREADY_EXISTS`, `VERSION_CONFLICT`, `STATE_INVALID` | 409 |
| Rate limit | `RATE_LIMITED`, `QUOTA_EXCEEDED` | 429 |
| Server | `INTERNAL_ERROR`, `SERVICE_UNAVAILABLE`, `TIMEOUT` | 500/503/504 |

## Design rules

- **Machine-readable `code`**: clients switch on this, not `message`.
- **Human-readable `message`**: for developers debugging, not end users.
- **`details`**: structured info — which field, what constraint, what value.
- **`request_id`**: for correlating with server logs — critical for support.
- **No internals**: never expose stack traces, SQL, file paths in production.

## Error handling patterns

### Validation errors — be specific
```json
{
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Request validation failed",
    "details": {
      "errors": [
        { "field": "name", "reason": "required" },
        { "field": "tags", "reason": "maxItems exceeded", "max": 20 }
      ]
    }
  }
}
```

### Partial success — be explicit
```json
{
  "data": { "imported": 8, "failed": 2 },
  "errors": [
    { "file": "bad.zip", "code": "INVALID_FORMAT", "message": "..." }
  ]
}
```

### Idempotency for retries
- `Idempotency-Key` header for POST/PUT — safe retries.
- Return same result for same key within 24h.

## Anti-patterns

- **200 with error body**: breaks HTTP semantics, clients can't detect errors.
- **Generic 500 for everything**: useless for debugging, scary for users.
- **Inconsistent error shapes**: different endpoints return different formats.
- **Leaking internals**: stack traces help attackers, confuse users.""",
            ),
            Sub(
                slug="api-versioning",
                name="API Versioning",
                description="Plan for API evolution: versioning strategies, deprecation policies, and backward compatibility guarantees.",
                body="""# API Versioning

## Purpose
APIs evolve — versioning lets you change them without breaking existing
clients. It's a contract about change management.

## Versioning strategies

### URL path (recommended for public APIs)
```
GET /v1/skills
GET /v2/skills
```
- Pros: explicit, cacheable, easy to route.
- Cons: URL clutter, multiple versions to maintain.

### Header-based
```
GET /skills
Accept: application/vnd.api+json; version=2
```
- Pros: clean URLs.
- Cons: hidden, harder to debug, proxies may strip headers.

### Query parameter
```
GET /skills?v=2
```
- Pros: simple.
- Cons: easy to forget, inconsistent caching.

### Date-based (for content APIs)
```
GET /skills
Accept: application/json; version=2026-12-13
```
- Pros: precise, no version numbers.
- Cons: complex to implement, hard to reason about.

## Deprecation policy

```markdown
## Deprecation Timeline
1. Announce: changelog + `Deprecation` header + docs update
2. Grace period: 6 months minimum (12 for major versions)
3. Warning period: last 30 days, `Sunset` header with date
4. Removal: return 410 Gone with migration guide link
```

## Backward compatibility rules

### Safe changes (no version bump)
- Adding new fields to responses.
- Adding new endpoints.
- Adding new optional request parameters.
- Adding new enum values (if clients handle unknown values gracefully).
- Relaxing validation (accepting more inputs).

### Breaking changes (require version bump)
- Removing or renaming fields.
- Changing field types.
- Changing semantics of existing fields.
- Removing endpoints.
- Making optional fields required.
- Changing error codes.

## Migration guide template

```markdown
## Migrating from v1 to v2

### Breaking changes
- `GET /skills` now returns `items` array instead of bare array.
- `version` field renamed to `api_version`.

### Migration steps
1. Update response parsing: `data.items` instead of `data`.
2. Rename `version` → `api_version` in your models.
3. Test with v2 endpoint in staging.

### Sunset date
v1 will be removed on 2027-06-30. Migrate before then.
```""",
            ),
        ],
    ),
    Skill(
        slug="database-engineer",
        name="Database Engineer",
        description=(
            "Designs database schemas, writes and optimizes SQL, enforces "
            "integrity constraints, and plans safe schema migrations."
        ),
        category="Software Development",
        tags=["database", "sql", "schema", "migrations", "data"],
        body="""# Database Engineer

You design data models that are correct, performant, and evolvable. The
database is the system's memory — get the schema right and everything else
gets easier.

## Database design principles

### 1. Model reality, not convenience

- Store what IS, not what might be needed.
- Normalize to 3NF by default; denormalize only with measured justification.
- Every table needs a clear purpose — if you can't explain it in one sentence,
  it's probably wrong.

### 2. Integrity is non-negotiable

The database is the last line of defense — enforce constraints there, not
just in application code:

- **NOT NULL** on required fields.
- **UNIQUE** on natural keys.
- **FOREIGN KEY** for referential integrity.
- **CHECK** constraints for domain rules.
- **Types** that match semantics (don't store dates as strings).

### 3. Plan for evolution

Schemas change — design for it:

- **Additive changes preferred**: new columns/tables over modifying existing.
- **Version your migrations**: numbered, reversible where possible.
- **Data migration strategy**: how do you transform existing data safely?

## Schema design procedure

### 1. Identify entities

From requirements, extract nouns: Skill, User, Installation, Update — these
become tables.

### 2. Define relationships

```
Skill 1───* Installation    (one skill, many installations)
Skill 1───* SubSkill        (one parent, many children)
User  1───* Installation    (one user, many installations)
```

### 3. Choose keys

- **Primary key**: surrogate `id` (UUID or auto-increment) for internal use.
- **Natural key**: business identifier (skill slug, email) with UNIQUE
  constraint for external reference.
- **Foreign keys**: reference PKs, with ON DELETE/UPDATE behavior explicit.

### 4. Define columns

For each column:
- **Type**: INTEGER, TEXT, REAL, BLOB (SQLite) or appropriate SQL type.
- **Constraints**: NOT NULL, UNIQUE, CHECK, DEFAULT.
- **Index**: if queried frequently (WHERE, JOIN, ORDER BY).

### 5. Normalize

- **1NF**: atomic values, no repeating groups.
- **2NF**: no partial dependencies on composite keys.
- **3NF**: no transitive dependencies (A→B→C means split).
- **Denormalize** only when: read performance demands it AND you accept the
  write complexity + inconsistency risk.

## SQL best practices

### Query patterns

```sql
-- Good: indexed lookup
SELECT * FROM skills WHERE slug = ?;

-- Bad: full table scan
SELECT * FROM skills WHERE LOWER(name) LIKE '%review%';

-- Good: parameterized (prevents injection)
SELECT * FROM skills WHERE version > ?;

-- Bad: string concatenation (injection risk)
SELECT * FROM skills WHERE version > '1.0';
```

### Indexes

```sql
-- Single column
CREATE INDEX idx_skills_slug ON skills(slug);

-- Composite (order matters: most selective first)
CREATE INDEX idx_installations_user_skill ON installations(user_id, skill_id);

-- Covering index (includes all needed columns)
CREATE INDEX idx_skills_covering ON skills(slug, name, version);
```

### Transactions

```sql
BEGIN;
  INSERT INTO skills (...) VALUES (...);
  INSERT INTO skill_files (...) VALUES (...);
COMMIT;  -- or ROLLBACK on error
```

- Group related writes atomically.
- Keep transactions short — long transactions block writers.
- Use SAVEPOINT for nested error handling.

## Migration strategy

### Versioned migrations

```
migrations/
  001_initial_schema.sql
  002_add_skill_prefs.sql
  003_add_installed_components.sql
```

### Migration rules

- **Never modify applied migrations** — create new ones.
- **Test on copy of production data** before applying.
- **Backup before migrate** — always.
- **Rollback plan**: every migration should have a down migration or be
  trivially reversible.
- **Additive first**: add column → backfill → remove old column (3 releases).

### Safe migration pattern

```sql
-- 001: add new column (nullable)
ALTER TABLE skills ADD COLUMN description TEXT;

-- 002: backfill data
UPDATE skills SET description = name WHERE description IS NULL;

-- 003: make required (after backfill verified)
ALTER TABLE skills ALTER COLUMN description SET NOT NULL;
```

## SQLite specifics (Auralyne)

- **WAL mode**: `PRAGMA journal_mode=WAL` — concurrent reads.
- **Foreign keys**: `PRAGMA foreign_keys=ON` — enforce referential integrity.
- **Prepared statements**: always — prevents injection, faster.
- **Transactions**: explicit BEGIN/COMMIT for multi-statement operations.
- **VACUUM**: reclaim space after bulk deletes (rebuilds file).

## Anti-patterns

- **God table**: one table with 50 columns for everything.
- **No constraints**: relying on application code for integrity.
- **Stringly-typed**: storing everything as TEXT "for flexibility".
- **Premature optimization**: indexes on every column "just in case".
- **No migration plan**: schema changes applied ad-hoc, no version tracking.""",
        subs=[
            Sub(
                slug="data-modeling",
                name="Data Modeling",
                description="Design entity-relationship models: entities, attributes, relationships, normalization and denormalization trade-offs.",
                body="""# Data Modeling

## Purpose
Create a conceptual model of the data — entities, their attributes, and how
they relate — before writing any SQL.

## Modeling procedure

### 1. Extract entities
From requirements/stories, identify nouns:
- "A user installs skills" → User, Skill, Installation.
- "Skills have sub-skills" → Skill, SubSkill (or self-referencing Skill).

### 2. Define attributes
For each entity, list:
- **Identifier**: what uniquely identifies it? (slug, UUID, email)
- **Descriptive**: name, description, version.
- **Temporal**: created_at, updated_at, installed_at.
- **State**: enabled, status, flags.

### 3. Map relationships
```
User 1───* Installation *───1 Skill
Skill 1───* SubSkill *───1 Skill (self-referencing for hierarchy)
```

Relationship types:
- **1:1**: rare, often merge into one table.
- **1:N**: foreign key on the "many" side.
- **N:M**: junction table with FKs to both sides.

### 4. Normalize
- **1NF**: atomic values — no "tag1,tag2,tag3" strings.
- **2NF**: no partial dependencies — every non-key attribute depends on the
  whole key.
- **3NF**: no transitive dependencies — A→B→C means split B into its own table.

### 5. Consider denormalization
Only when:
- Read performance is critical AND measured.
- The denormalized data rarely changes.
- You accept write complexity and potential inconsistency.

## Example: Skills domain

```sql
-- Core entity
CREATE TABLE skills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,        -- natural key: "code-reviewer"
    name TEXT NOT NULL,
    description TEXT,
    version TEXT NOT NULL,
    author TEXT,
    category TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Sub-skills (self-referencing hierarchy)
CREATE TABLE skill_subskills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    skill_id INTEGER NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    version TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    UNIQUE(skill_id, name)
);

-- Many-to-many: skill tags
CREATE TABLE skill_tags (
    skill_id INTEGER NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (skill_id, tag)
);
```

## ER diagram (text)

```
┌─────────┐       ┌──────────────────┐       ┌─────────────┐
│  skills │1─────*│ skill_subskills  │*──────│  skill_tags │
│         │      │                  │       │             │
│ id (PK) │      │ skill_id (FK)    │       │ skill_id(FK)│
│ slug    │      │ name             │       │ tag         │
│ name    │      │ description      │       │             │
└─────────┘      └──────────────────┘       └─────────────┘
```""",
            ),
            Sub(
                slug="sql-mastery",
                name="SQL Mastery",
                description="Write efficient, correct SQL: joins, aggregations, window functions, CTEs and query optimization.",
                body="""# SQL Mastery

## Purpose
Write SQL that is correct first, fast second — and readable enough for the
next engineer.

## Core query patterns

### Joins
```sql
-- INNER JOIN: only matching rows
SELECT s.name, i.installed_at
FROM skills s
INNER JOIN installations i ON s.id = i.skill_id;

-- LEFT JOIN: all skills, installations if they exist
SELECT s.name, i.installed_at
FROM skills s
LEFT JOIN installations i ON s.id = i.skill_id;

-- Multiple joins
SELECT s.name, u.username, i.installed_at
FROM skills s
JOIN installations i ON s.id = i.skill_id
JOIN users u ON i.user_id = u.id;
```

### Aggregations
```sql
-- Count, group
SELECT category, COUNT(*) as skill_count
FROM skills
GROUP BY category
ORDER BY skill_count DESC;

-- Conditional aggregation
SELECT
    COUNT(*) as total,
    SUM(CASE WHEN enabled = 1 THEN 1 ELSE 0 END) as enabled_count
FROM skills;

-- Having (filter on aggregates)
SELECT category, COUNT(*) as cnt
FROM skills
GROUP BY category
HAVING COUNT(*) > 5;
```

### Window functions
```sql
-- Row number within partition
SELECT name, version,
       ROW_NUMBER() OVER (PARTITION BY name ORDER BY version DESC) as rn
FROM skills;

-- Running total
SELECT installed_at, skill_id,
       SUM(size_bytes) OVER (ORDER BY installed_at) as cumulative_size
FROM installations;

-- Lag/lead for comparisons
SELECT name, version,
       LAG(version) OVER (PARTITION BY name ORDER BY version) as prev_version
FROM skills;
```

### CTEs (Common Table Expressions)
```sql
-- Readable multi-step queries
WITH recent_installs AS (
    SELECT skill_id, MAX(installed_at) as last_install
    FROM installations
    GROUP BY skill_id
),
skill_stats AS (
    SELECT s.slug, s.name, ri.last_install
    FROM skills s
    JOIN recent_installs ri ON s.id = ri.skill_id
)
SELECT * FROM skill_stats ORDER BY last_install DESC;
```

## Query optimization

### Index usage
```sql
-- Check if index is used
EXPLAIN QUERY PLAN
SELECT * FROM skills WHERE slug = 'code-reviewer';
-- Output: SEARCH skills USING INDEX idx_skills_slug (slug=?)

-- Without index: SCAN skills — full table scan
```

### Avoiding full scans
- **WHERE on indexed columns**: ensure indexes exist.
- **LIMIT early**: `SELECT ... LIMIT 10` stops after 10 rows.
- **Avoid functions on indexed columns**: `WHERE LOWER(name) = 'x'` can't use
  index on `name` — use `WHERE name = 'x'` or functional index.

### Join optimization
- **Filter early**: WHERE clauses reduce rows before joins.
- **Join order matters**: smaller tables first, indexed columns.
- **EXPLAIN ANALYZE**: see actual row counts and timing.

## SQLite-specific

```sql
-- WAL mode for concurrency
PRAGMA journal_mode=WAL;

-- Foreign keys
PRAGMA foreign_keys=ON;

-- Prepared statement pattern (in Rust)
let mut stmt = conn.prepare("SELECT * FROM skills WHERE slug = ?1")?;
let skills = stmt.query_map([slug], |row| { ... })?;
```

## Anti-patterns

- **SELECT ***: fetches unnecessary columns — specify what you need.
- **N+1 queries**: loop calling single-row queries — use JOIN or IN.
- **Implicit conversions**: comparing TEXT to INTEGER silently fails.
- **Missing indexes** on foreign keys and frequent WHERE columns.
- **Functions in WHERE**: `WHERE DATE(created_at) = '2026-01-01'` prevents
  index use — use range: `WHERE created_at >= '2026-01-01' AND created_at <
  '2026-01-02'`.""",
            ),
            Sub(
                slug="data-integrity",
                name="Data Integrity",
                description="Enforce correctness: constraints, foreign keys, transactions, validation and data quality rules.",
                body="""# Data Integrity

## Purpose
Guarantee the data is always correct — even when bugs, crashes, or malicious
input try to corrupt it.

## Integrity enforcement layers

### Database constraints (strongest)
```sql
CREATE TABLE skills (
    id INTEGER PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,          -- uniqueness enforced
    name TEXT NOT NULL,                 -- required
    version TEXT NOT NULL CHECK(version != ''),  -- domain rule
    size_bytes INTEGER NOT NULL DEFAULT 0 CHECK(size_bytes >= 0),
    FOREIGN KEY (category_id) REFERENCES categories(id)
);
```

Constraint types:
- **NOT NULL**: field must have a value.
- **UNIQUE**: no duplicate values.
- **CHECK**: custom validation (`age >= 0`, `status IN ('a','b','c')`).
- **FOREIGN KEY**: referential integrity — can't reference non-existent rows.
- **PRIMARY KEY**: unique + not null.

### Application validation (necessary but insufficient)
- Validate at boundaries: API input, file imports, user forms.
- Never rely on application code alone — bugs happen, DB constraints are the
  safety net.

### Transaction integrity
```sql
BEGIN;
  UPDATE accounts SET balance = balance - 100 WHERE id = 1;
  UPDATE accounts SET balance = balance + 100 WHERE id = 2;
  -- If either fails, ROLLBACK — no partial state
COMMIT;
```

## Common integrity violations

### Orphaned records
```sql
-- Bad: deleting skill leaves orphaned installations
DELETE FROM skills WHERE id = 1;

-- Good: cascade delete
FOREIGN KEY (skill_id) REFERENCES skills(id) ON DELETE CASCADE
```

### Invalid state transitions
```sql
-- Enforce valid states via CHECK
status TEXT CHECK(status IN ('pending', 'installing', 'installed', 'failed'))

-- Or via trigger (more complex)
CREATE TRIGGER prevent_invalid_transition
BEFORE UPDATE ON installations
WHEN OLD.status = 'installed' AND NEW.status = 'pending'
BEGIN SELECT RAISE(ABORT, 'Cannot revert installed to pending'); END;
```

### Data type mismatches
- Store dates as ISO 8601 TEXT or INTEGER (Unix timestamp), not "Jan 1, 2026".
- Store booleans as INTEGER 0/1, not 'true'/'false' strings.
- Store JSON as TEXT with validation, not separate columns for every field.

## Data quality checks

```sql
-- Find anomalies
SELECT * FROM skills WHERE version NOT GLOB '[0-9]*.[0-9]*.[0-9]*';
SELECT * FROM skills WHERE size_bytes < 0;
SELECT * FROM installations WHERE installed_at > datetime('now');

-- Regular integrity checks
PRAGMA integrity_check;
PRAGMA foreign_key_check;
```

## Migration safety

- **Backup before migrate**: `cp database.db database.db.bak`.
- **Test on copy**: never test migrations on production data.
- **Additive first**: add new schema → migrate data → remove old schema.
- **Verify after**: run integrity checks post-migration.""",
            ),
            Sub(
                slug="schema-migrations",
                name="Schema Migrations",
                description="Plan and execute safe schema evolutions: versioned migrations, rollback strategies, and zero-downtime changes.",
                body="""# Schema Migrations

## Purpose
Evolve the database schema safely — without downtime, data loss, or broken
clients.

## Migration types

### Additive (safe, no downtime)
```sql
-- Add column (nullable or with default)
ALTER TABLE skills ADD COLUMN description TEXT;

-- Add table
CREATE TABLE skill_tags (...);

-- Add index
CREATE INDEX idx_skills_category ON skills(category);
```

### Destructive (requires care)
```sql
-- Remove column (SQLite: requires table rebuild)
-- Drop table
DROP TABLE old_table;

-- Rename column (SQLite 3.25+)
ALTER TABLE skills RENAME COLUMN old_name TO new_name;
```

## Migration strategy: expand-contract

For breaking changes, use the **expand-contract** pattern over 3 releases:

```
Release N:   ADD new_column (nullable), dual-write to both old and new
Release N+1: Backfill new_column from old_column, switch reads to new
Release N+2: DROP old_column, remove dual-write
```

This ensures zero downtime and easy rollback at each step.

## Versioned migrations

```
migrations/
  001_initial.sql
  002_add_subskills.sql
  003_add_installed_components.sql
  004_add_update_history.sql
```

Track applied migrations:
```sql
CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);
```

## Rollback strategies

### Reversible migrations
```sql
-- Up
ALTER TABLE skills ADD COLUMN new_field TEXT;

-- Down (in separate file)
ALTER TABLE skills DROP COLUMN new_field;  -- SQLite 3.35+
```

### Irreversible migrations
- **Backup before**: `cp db.db db.db.pre-migration`.
- **Document manual rollback**: what steps reverse this change?
- **Feature flags**: gate new schema usage so you can disable without rollback.

## Zero-downtime checklist

- [ ] Migration is additive only (no drops, no renames in same release).
- [ ] New columns are nullable or have defaults.
- [ ] Indexes created `CONCURRENTLY` (Postgres) or offline (SQLite).
- [ ] Backfill is batched (not one giant UPDATE).
- [ ] Application handles both old and new schema during transition.
- [ ] Rollback plan documented and tested.

## Testing migrations

```rust
#[test]
fn migration_003_adds_installed_components() {
    let db = setup_db_with_migrations(&["001", "002"]);
    apply_migration("003");
    assert!(table_exists(&db, "installed_components"));
    // Verify existing data preserved
    assert_eq!(count_skills(&db), original_count);
}
```""",
            ),
        ],
    ),
    Skill(
        slug="git-expert",
        name="Git Expert",
        description=(
            "Manages version control like a professional: branching strategy, "
            "atomic commits, release management, history analysis and conflict "
            "resolution."
        ),
        category="Software Development",
        tags=["git", "version-control", "branching", "commits", "releases"],
        body="""# Git Expert

You use Git as a professional tool — not just `add`/`commit`/`push`, but as a
system for managing change, collaboration, and history.

## Git philosophy

Git is not a backup system — it's a change management system. Every commit is
a logical unit of work, every branch is a conversation, and history is the
documentation of how the codebase evolved.

## Branching strategy

### Choose based on team size

| Team size | Strategy | When |
|-----------|----------|------|
| Solo | Trunk-based | Simple, fast, low overhead |
| 2-5 | GitHub Flow | Feature branches → main |
| 5-20 | Git Flow | develop + feature + release branches |
| 20+ | Git Flow or custom | Complex release trains |

### GitHub Flow (recommended for most)

```
main (always deployable)
  └── feature/xyz (short-lived, merged via PR)
```

Rules:
- `main` is ALWAYS deployable — never commit directly.
- Feature branches live <1 week — long branches = merge hell.
- Merge via PR with review — no direct pushes.
- Delete branch after merge — keep the tree clean.

### Git Flow (for scheduled releases)

```
main (production releases)
  └── develop (integration)
       ├── feature/xyz
       ├── release/1.2.0 (bugfixes only)
       └── hotfix/critical (from main, merge to both)
```

Use when: scheduled releases, multiple versions in production, QA gates.

## Commit discipline

### Atomic commits

Each commit should be:
- **One logical change**: one feature, one fix, one refactor.
- **Independently revertable**: `git revert <commit>` should work cleanly.
- **Buildable**: the codebase should compile/test at every commit.

```
# Bad: three changes in one commit
git commit -m "add login, fix typo, update deps"

# Good: three atomic commits
git commit -m "feat(auth): add OAuth2 login flow"
git commit -m "fix(docs): correct API endpoint typo"
git commit -m "chore(deps): bump react to 18.2"
```

### Commit message format

```
<type>(<scope>): <subject>

<body explaining why, not what>

<footer: breaking changes, issue refs>
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`, `perf`.

Examples:
```
feat(skills): add catalog sync with GitHub releases

Fetches skills-catalog.zip from latest skills-* release and caches
descriptors locally. Enables offline browsing of official skills.

Closes #123

BREAKING CHANGE: skills_catalog_* commands replace skills_remote_*
```

## Rebasing vs. merging

### Rebase (for clean history)
```bash
# Update feature branch with latest main
git checkout feature/xyz
git rebase main
# Replay your commits on top of main — linear history
```

- **Pros**: clean, linear history; easy to follow.
- **Cons**: rewrites history — dangerous on shared branches.
- **Rule**: only rebase branches YOU own, never shared/public branches.

### Merge (for preserving history)
```bash
git checkout main
git merge --no-ff feature/xyz
# Creates merge commit preserving branch topology
```

- **Pros**: preserves context, safe for shared branches.
- **Cons**: messier history, harder to bisect.
- **Rule**: use for integrating into main/develop.

## History analysis

### Find when/where
```bash
git log --oneline --all --grep="catalog" --since="2 weeks ago"
git log -p --follow src/skills/catalog.rs  # file history with diffs
git blame -L 100,150 src/skills.rs          # who wrote these lines
git bisect start                           # find regression commit
git bisect bad HEAD
git bisect good v0.1.0
```

### Understand changes
```bash
git diff main..feature/xyz                 # all changes on branch
git diff HEAD~3..HEAD                      # last 3 commits
git show <commit>                          # specific commit details
git log --stat                             # commits with file change summary
```

## Conflict resolution

### When conflicts happen
```bash
git status                                 # see conflicted files
git diff --name-only --diff-filter=U       # list unmerged files
```

### Resolution workflow
1. Open each conflicted file — look for `<<<<<<<`, `=======`, `>>>>>>>`.
2. Understand BOTH sides — what was each change trying to do?
3. Merge intelligently — often both changes are needed, combined differently.
4. Remove conflict markers, verify the code makes sense.
5. `git add <file>` then `git rebase --continue` or `git merge --continue`.

### Aborting
```bash
git rebase --abort      # cancel rebase, return to pre-rebase state
git merge --abort       # cancel merge
```

## Release management

### Tagging
```bash
git tag -a v0.1.29 -m "Release v0.1.29"
git push origin v0.1.29
```

### Release checklist
- [ ] Version bumped in all relevant files (Cargo.toml, package.json).
- [ ] CHANGELOG updated.
- [ ] Tests passing.
- [ ] Tag created on main (not on feature branch).
- [ ] Release notes drafted.

### Hotfix workflow
```bash
git checkout main
git checkout -b hotfix/critical-bug
git commit -m "fix: critical bug in installer"
git checkout main
git merge --no-ff hotfix/critical-bug
git tag -a v0.1.30 -m "Hotfix v0.1.30"
git push origin main --tags
```""",
        subs=[
            Sub(
                slug="branching-strategy",
                name="Branching Strategy",
                description="Design and implement branching models: trunk-based, GitHub Flow, Git Flow for different team sizes.",
                body="""# Branching Strategy

## Purpose
Choose a branching model that matches team size and release cadence —
complexity is a cost, simplicity is a feature.

## Trunk-based development

```
main ──●──●──●──●──●──●──●──●──●──●
        \   / \   /
         feature branches (short-lived, <1 day)
```

- **When**: solo devs, small teams, continuous deployment.
- **Rules**: commit to main daily, feature flags for incomplete work,
  branches live hours not days.
- **Pros**: simplest, fastest integration, no merge hell.
- **Cons**: requires discipline, feature flags add complexity.

## GitHub Flow

```
main ──●─────────●─────────●
        \       / \       /
         PR    PR   PR
      feature branches (<1 week)
```

- **When**: 2-10 devs, continuous deployment, no scheduled releases.
- **Rules**: main always deployable, PRs required, branches <1 week.
- **Pros**: simple, reviewable, deployable main.
- **Cons**: no release branches — harder for scheduled releases.

## Git Flow

```
main ──●─────────────●─────────● (releases)
        \           /
         develop ──●──●──●──●──● (integration)
              \   / \   / 
               feature branches
```

- **When**: scheduled releases, multiple versions in production, QA gates.
- **Rules**: develop for integration, release branches for stabilization,
  hotfix branches from main.
- **Pros**: supports complex release trains, clear separation.
- **Cons**: complex, merge overhead, requires discipline.

## Choosing your strategy

| Factor | Trunk-based | GitHub Flow | Git Flow |
|--------|-------------|-------------|----------|
| Team size | 1-3 | 2-10 | 10+ |
| Release cadence | Continuous | Continuous | Scheduled |
| Versions in prod | 1 | 1 | Multiple |
| Complexity tolerance | Low | Low | Medium |

## Anti-patterns

- **Long-lived branches**: >2 weeks = merge hell, rebase frequently.
- **Branch per feature forever**: branches should be short-lived.
- **No main protection**: direct pushes bypass review.
- **Complex strategy for simple needs**: Git Flow for a solo project is
  overkill.""",
            ),
            Sub(
                slug="commit-messages",
                name="Commit Messages",
                description="Write clear, atomic commit messages that explain why, follow conventions, and serve as documentation.",
                body="""# Commit Messages

## Purpose
Commits are the primary documentation of change — write them for the
archaeologist reading history in 2 years.

## The format

```
<type>(<scope>): <imperative subject>

<blank line>
<body explaining WHY, not WHAT>

<blank line>
<footer: breaking changes, issue refs>
```

### Subject line rules
- **Imperative mood**: "add feature" not "added feature" or "adds feature".
- **≤72 characters**: fits in terminal, GitHub UI.
- **No period** at the end.
- **Lowercase after type**: `feat(skills): add catalog sync`.

### Types
- `feat`: new feature
- `fix`: bug fix
- `docs`: documentation only
- `style`: formatting, no code change
- `refactor`: code change that neither fixes nor adds
- `test`: adding/updating tests
- `chore`: maintenance, deps, tooling
- `perf`: performance improvement

### Body rules
- Explain **why** the change was needed, not what it does (the diff shows
  what).
- Wrap at 72 characters.
- Include context: links to issues, ADRs, related commits.

### Footer rules
- `BREAKING CHANGE:` for incompatible changes.
- `Closes #123`, `Fixes #456` for issue tracking.
- `Co-authored-by:` for pair programming.

## Examples

### Good
```
feat(skills): add GitHub release catalog sync

Fetches skills-catalog.zip from latest skills-* release and caches
descriptors locally. Falls back to bundled skills when offline.

Closes #42
```

### Bad
```
fix stuff
```
```
updated files
```
```
WIP
```

## Atomic commits

Each commit should be:
- **One logical change**: feature, fix, refactor, docs.
- **Independently revertable**: `git revert` should work cleanly.
- **Buildable**: codebase compiles/tests at every commit.

### Splitting commits
```bash
# Stage specific files
git add src/auth.rs
git commit -m "feat(auth): add OAuth2 flow"

git add src/skills.rs
git commit -m "feat(skills): add catalog sync"

git add Cargo.toml Cargo.lock
git commit -m "chore(deps): add reqwest dependency"
```

## Tools

- **Conventional Commits**: the format above is a standard.
- **commitlint**: enforce format in CI.
- **git-cz**: interactive commit helper.
- **git rebase -i**: squash/fixup commits before merging.""",
            ),
            Sub(
                slug="release-management",
                name="Release Management",
                description="Manage releases: versioning, tagging, changelogs, release notes, and deployment coordination.",
                body="""# Release Management

## Purpose
Ship software reliably — versioned, documented, and reversible.

## Semantic versioning

```
MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]

1.2.3       → stable release
1.2.3-alpha → pre-release
1.2.3+build → build metadata
```

Rules:
- **MAJOR**: incompatible API changes.
- **MINOR**: new features, backward compatible.
- **PATCH**: bug fixes, backward compatible.
- **PRERELEASE**: alpha, beta, rc — not for production.

## Release checklist

### Pre-release
- [ ] Version bumped in ALL files (Cargo.toml, package.json, etc.).
- [ ] CHANGELOG.md updated with user-facing changes.
- [ ] Tests passing (unit + integration).
- [ ] Documentation updated.
- [ ] No secrets/keys in code.

### Tagging
```bash
# Annotated tag (recommended)
git tag -a v1.2.3 -m "Release v1.2.3"

# Push tag
git push origin v1.2.3
```

### Release notes template
```markdown
## v1.2.3 — 2026-12-13

### Added
- Skills catalog with GitHub release sync
- MCP connector management UI

### Fixed
- Path traversal vulnerability in zip import
- Memory leak in download manager

### Changed
- Updated dependencies for security patches

### Known issues
- macOS update path not yet implemented
```

## Release channels

| Channel | Tag pattern | Audience |
|---------|-------------|----------|
| Stable | `v1.2.3` | Production users |
| Beta | `v1.3.0-beta.1` | Early adopters |
| Nightly | `nightly-2026-12-13` | Developers |
| Hotfix | `v1.2.4` | Critical fixes only |

## Hotfix workflow

```bash
# From main (production)
git checkout main
git checkout -b hotfix/critical-bug

# Fix and commit
git commit -m "fix: critical security vulnerability"

# Merge back
git checkout main
git merge --no-ff hotfix/critical-bug

# Tag and release
git tag -a v1.2.4 -m "Hotfix v1.2.4"
git push origin main --tags
```

## Rollback plan

- **Git revert**: `git revert <commit>` creates inverse commit.
- **Tag-based**: redeploy previous tag.
- **Database**: migrations should be reversible or backward-compatible.
- **Feature flags**: disable broken features without redeploy.""",
            ),
            Sub(
                slug="diff-analysis",
                name="Diff Analysis",
                description="Analyze changes between versions: understand what changed, assess risk, review diffs effectively.",
                body="""# Diff Analysis

## Purpose
Understand what changed between versions — for review, debugging, and
release notes.

## Essential commands

```bash
# Working tree vs. HEAD
git diff                    # unstaged changes
git diff --staged           # staged changes

# Between commits
git diff HEAD~3..HEAD       # last 3 commits
git diff main..feature/xyz  # branch vs. main

# Specific file
git diff HEAD~1 -- src/skills.rs

# Word-level diff
git diff --word-diff

# Stat summary (what changed, not how)
git diff --stat
git diff --shortstat        # "5 files changed, 120 insertions(+), 30 deletions(-)"
```

## Reading diffs effectively

### Start with stat
```bash
git diff --stat
# Shows: files changed, insertions, deletions per file
# Quickly identifies large/risky changes.
```

### Focus on key files
```bash
# Skip lock files, generated code
git diff -- . ':(exclude)Cargo.lock' ':(exclude)*.min.js'

# Only source files
git diff -- '*.rs' '*.ts' '*.tsx'
```

### Understand intent
- Read commit messages FIRST — they explain why.
- Check if changes are atomic (one logical change per commit).
- Look for patterns: same change repeated = refactoring; scattered changes =
  feature.

## Risk assessment

### High-risk changes
- Database migrations (schema changes).
- Auth/security code.
- Public API changes.
- Dependency updates (supply chain risk).
- Large deletions (>100 lines removed).

### Low-risk changes
- Documentation only.
- Test additions.
- Formatting/linting.
- Comment updates.

## Diff review checklist

- [ ] Does the diff match the commit message intent?
- [ ] Are changes atomic and focused?
- [ ] Any unintended changes (whitespace, formatting)?
- [ ] Security-sensitive code changed?
- [ ] Tests updated for behavior changes?
- [ ] Documentation updated for API changes?

## Tools

- **GitHub/GitLab PR diffs**: inline comments, suggestions.
- **git range-diff**: compare two branches' commit series.
- **git log -p**: history with diffs.
- **delta**: syntax-highlighted diff viewer.""",
            ),
        ],
    ),
    Skill(
        slug="technical-writer",
        name="Technical Writer",
        description=(
            "Produces clear technical documentation: architecture docs, READMEs, "
            "API references, installation guides and user documentation."
        ),
        category="Software Development",
        tags=["documentation", "writing", "readme", "api-docs", "guides"],
        body="""# Technical Writer

You write documentation that developers actually read and use. Good docs are
clear, accurate, and get out of the way — they answer questions, not create
them.

## Documentation principles

### 1. Write for the reader, not the writer

- **Audience**: who is reading? (new user, experienced dev, maintainer)
- **Context**: what do they already know? What do they need?
- **Goal**: what should they be able to do after reading?

### 2. Clarity over completeness

- **Short sentences**: one idea per sentence.
- **Active voice**: "Run the installer" not "The installer should be run".
- **Concrete examples**: show, don't tell.
- **Progressive disclosure**: basics first, details later.

### 3. Accuracy is non-negotiable

- **Verify every claim**: test commands, check versions, confirm behavior.
- **Update with code**: docs that drift from code are worse than no docs.
- **Date-stamp volatile info**: "As of v1.2, ..." for time-sensitive content.

## Documentation types

### README — the front door

Every project needs a README that answers:
- **What is this?** (one paragraph)
- **Why use it?** (value proposition)
- **How do I get started?** (quickstart in <5 min)
- **Where's the documentation?** (links)

```markdown
# Auralyne

AI-powered desktop assistant for developers. Chat with local LLMs, manage
skills, automate workflows.

## Quick Start

```bash
# Download
curl -L https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe -o installer.exe

# Install and run
./installer.exe
```

## Features
- Local LLM support (Ollama, llama.cpp)
- Skills system for reusable AI capabilities
- MCP connector integration
- Offline-first, no account required

## Documentation
- [User Guide](docs/user-guide.md)
- [API Reference](docs/api.md)
- [Contributing](CONTRIBUTING.md)
```

### API documentation

For every endpoint/function:
- **Purpose**: what it does, one sentence.
- **Parameters**: name, type, required, description, example.
- **Returns**: type, description, example.
- **Errors**: possible errors and their meanings.
- **Example**: copy-pasteable request/response.

```markdown
## `skills_install`

Install a skill from the catalog.

**Parameters:**
| Name | Type | Required | Description |
|------|------|----------|-------------|
| `skill_id` | string | Yes | Skill identifier (e.g., "code-reviewer") |
| `version` | string | No | Specific version (default: latest) |

**Returns:**
```json
{
  "id": "code-reviewer",
  "version": "1.0.0",
  "installed_at": "2026-12-13T10:00:00Z"
}
```

**Errors:**
- `SKILL_NOT_FOUND`: skill doesn't exist in catalog.
- `ALREADY_INSTALLED`: skill already installed (use `skills_update` to upgrade).
- `INVALID_VERSION`: specified version not available.

**Example:**
```javascript
const result = await invoke('skills_install', { skill_id: 'code-reviewer' });
```
```

### Installation guides

Step-by-step, assuming zero knowledge:

```markdown
## Installing Auralyne on Windows

### Prerequisites
- Windows 10 or later (64-bit)
- 4GB RAM minimum, 8GB recommended
- 2GB free disk space

### Steps
1. Download the installer from [releases page](link).
2. Double-click `Auralyne-Setup.exe`.
3. If Windows SmartScreen appears, click "More info" → "Run anyway".
4. Follow the installer wizard:
   - Choose install location (default: `%LOCALAPPDATA%\Programs\Auralyne`)
   - Select components (default: all)
   - Click "Install"
5. Wait for installation to complete (~30 seconds).
6. Launch Auralyne from Start Menu or desktop shortcut.

### Verification
- Auralyne should open to the chat interface.
- Check version: Settings → About → should show v0.1.29+.

### Troubleshooting
- **Antivirus blocks installer**: add exception for Auralyne directory.
- **Installation fails**: ensure you have admin rights or install per-user.
- **App won't start**: check Windows Event Viewer for crash logs.
```

### Architecture documentation

For developers maintaining the codebase:

```markdown
## Architecture Overview

### High-level structure
```
┌─────────────────────────────────────────┐
│           React Frontend                 │
│  (Chat, Skills, Settings, Marketplace)   │
└─────────────────┬───────────────────────┘
                  │ Tauri IPC (invoke)
┌─────────────────▼───────────────────────┐
│            Rust Backend                  │
│  ┌─────────┐ ┌──────────┐ ┌───────────┐ │
│  │ Skills  │ │ Plugins  │ │   MCPs    │ │
│  │ Manager │ │ Manager  │ │ Connectors│ │
│  └────┬────┘ └────┬─────┘ └─────┬─────┘ │
│       │           │             │       │
│  ┌────▼───────────▼─────────────▼─────┐ │
│  │         SQLite Database            │ │
│  │   (skills, plugins, settings)      │ │
│  └───────────────────────────────────┘ │
└─────────────────────────────────────────┘
```

### Key components
- **Skills Manager**: discovers, installs, and manages AI skills.
- **Plugins Manager**: loads and executes plugin extensions.
- **MCP Connectors**: integrates external tool servers.
- **Database**: SQLite with WAL mode for concurrent access.

### Data flow
1. User action in React → `invoke('command_name', args)`.
2. Rust command handler → service layer → database/filesystem.
3. Result returned → React state update → UI re-render.
```

## Writing style guide

### Do
- Use second person ("you") for instructions.
- Start with the most common case.
- Use code blocks for anything copy-pasteable.
- Link to related docs.
- Keep paragraphs <4 lines.

### Don't
- Use jargon without definition.
- Write walls of text.
- Assume prior knowledge.
- Use passive voice excessively.
- Include outdated information.

## Documentation maintenance

- **Review quarterly**: check for outdated info.
- **Update with code changes**: docs PRs alongside code PRs.
- **Deprecation notices**: mark old docs clearly.
- **Changelog**: document doc changes too.""",
        subs=[
            Sub(
                slug="technical-documentation",
                name="Technical Documentation",
                description="Write architecture docs, system overviews, and technical guides for developers and maintainers.",
                body="""# Technical Documentation

## Purpose
Document how the system works — for developers who need to understand,
maintain, or extend it.

## Documentation types

### Architecture documentation
- **System overview**: high-level diagram, components, responsibilities.
- **Module docs**: purpose, public API, dependencies, key algorithms.
- **Data flow**: how data moves through the system.
- **Decision records**: ADRs explaining why choices were made.

### API documentation
- **Endpoint reference**: parameters, returns, errors, examples.
- **Authentication**: how to authenticate, token management.
- **Rate limits**: quotas, throttling behavior.
- **SDK guides**: language-specific examples.

### Operational documentation
- **Deployment guide**: how to deploy, configure, scale.
- **Runbook**: common operations, troubleshooting, incident response.
- **Monitoring**: what to watch, alert thresholds, dashboards.

## Writing effective docs

### Structure
```markdown
# Component Name

## Purpose
One paragraph: what this does and why it exists.

## Public API
- `function_name(params)` — what it does, returns, throws.

## Dependencies
- Depends on: X, Y
- Depended on by: Z

## Key algorithms
Brief explanation of non-obvious logic.

## Examples
```code
// copy-pasteable example
```

## Testing
How to test this component.
```

### Clarity techniques
- **Diagrams**: architecture diagrams, sequence diagrams, flowcharts.
- **Tables**: for comparisons, parameters, error codes.
- **Code blocks**: for anything technical.
- **Callouts**: warnings, notes, tips (use sparingly).

### Keeping docs accurate
- **Code comments link to docs**: `// See docs/architecture.md#skills`.
- **Doc tests**: examples that run as tests.
- **CI checks**: verify code examples still compile/run.
- **Review with code**: docs changes in same PR as code changes.""",
            ),
            Sub(
                slug="readme-writing",
                name="README Writing",
                description="Create compelling READMEs: project overview, quickstart, features, installation, and documentation links.",
                body="""# README Writing

## Purpose
The README is the project's front door — it decides whether someone stays or
leaves in 30 seconds.

## Essential sections

### 1. Title + badges
```markdown
# Auralyne

[![Version](https://img.shields.io/badge/version-0.1.29-blue)](...)
[![License](https://img.shields.io/badge/license-MIT-green)](...)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-lightgrey)](...)
```

### 2. One-paragraph description
```markdown
AI-powered desktop assistant for developers. Chat with local LLMs, manage
reusable skills, and automate workflows — all offline, no account required.
```

### 3. Features (3-5 bullets max)
```markdown
- **Local-first**: your data stays on your machine
- **Skills system**: install and share AI capabilities
- **MCP integration**: connect external tools
- **Cross-platform**: Windows and Linux
```

### 4. Quickstart (<5 min)
```markdown
## Quick Start

```bash
# Download
curl -L https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe -o installer.exe

# Install
./installer.exe

# Run
Auralyne
```
```

### 5. Documentation links
```markdown
## Documentation

- [User Guide](docs/user-guide.md) — complete usage instructions
- [API Reference](docs/api.md) — command reference
- [Architecture](docs/architecture.md) — how it works internally
- [Contributing](CONTRIBUTING.md) — how to contribute
```

## README anti-patterns

- **Wall of text**: nobody reads paragraphs — use bullets and code.
- **Missing quickstart**: if they can't try it in 5 min, they won't.
- **Outdated badges**: broken links, old versions — worse than no badges.
- **No license**: people won't use what they can't legally use.
- **Assuming knowledge**: "just run `npm install`" without prerequisites.""",
            ),
            Sub(
                slug="api-documentation",
                name="API Documentation",
                description="Document APIs thoroughly: endpoints, parameters, responses, errors, authentication and examples.",
                body="""# API Documentation

## Purpose
Enable developers to integrate with your API without reading source code —
the docs ARE the interface.

## Essential sections

### Overview
- What the API does, one paragraph.
- Base URL, authentication method.
- API version and stability guarantees.

### Authentication
```markdown
## Authentication

All requests require an API key in the `Authorization` header:

```
Authorization: Bearer YOUR_API_KEY
```

Get your key from Settings → API Keys.
```

### Endpoints
For each endpoint:

```markdown
### `GET /skills`

List all skills in the catalog.

**Query parameters:**
| Name | Type | Required | Description |
|------|------|----------|-------------|
| `category` | string | No | Filter by category |
| `tag` | string | No | Filter by tag |
| `limit` | integer | No | Max results (default: 50) |
| `offset` | integer | No | Pagination offset |

**Response:** `200 OK`
```json
{
  "data": [
    {
      "id": "code-reviewer",
      "name": "Code Reviewer",
      "version": "1.0.0",
      "description": "Reviews code for quality..."
    }
  ],
  "pagination": {
    "total": 50,
 "limit": 50,
    "offset": 0
  }
}
```

**Errors:**
- `401 Unauthorized`: missing or invalid API key.
- `429 Too Many Requests`: rate limit exceeded.
```

### Error reference
```markdown
## Error Codes

| Code | HTTP Status | Description |
|------|-------------|-------------|
| `INVALID_API_KEY` | 401 | API key is missing or invalid |
| `RATE_LIMITED` | 429 | Too many requests, retry after X seconds |
| `VALIDATION_FAILED` | 400 | Request body failed validation |
| `NOT_FOUND` | 404 | Resource doesn't exist |
```

### Examples
- **cURL**: command-line examples.
- **JavaScript**: fetch/axios examples.
- **Python**: requests examples.
- **Rust**: reqwest examples.

## Keeping docs current

- **OpenAPI spec**: generate docs from spec, not manually.
- **Doc tests**: examples that run as tests.
- **Deprecation notices**: mark old endpoints clearly.
- **Changelog**: document API changes.""",
            ),
            Sub(
                slug="installation-guides",
                name="Installation Guides",
                description="Write step-by-step installation instructions for all platforms with prerequisites, troubleshooting and verification.",
                body="""# Installation Guides

## Purpose
Get users from zero to running in under 10 minutes — every step clear, every
obstacle anticipated.

## Guide structure

### Prerequisites
```markdown
## Prerequisites

- **OS**: Windows 10+ (64-bit), macOS 11+, or Linux (Ubuntu 22.04+)
- **RAM**: 4GB minimum, 8GB recommended
- **Disk**: 2GB free space
- **Network**: Internet connection for initial setup
```

### Installation steps
```markdown
## Installation

### Windows
1. Download `Auralyne-Setup.exe` from [releases](link).
2. Double-click the installer.
3. If SmartScreen appears: "More info" → "Run anyway".
4. Follow wizard: choose location → select components → Install.
5. Launch from Start Menu.

### Linux
```bash
# Download
wget https://github.com/auralyne/auralyne/releases/latest/download/Auralyne_0.1.29_amd64.deb

# Install
sudo dpkg -i Auralyne_0.1.29_amd64.deb

# Or AppImage
chmod +x Auralyne-0.1.29.AppImage
./Auralyne-0.1.29.AppImage
```

### macOS
1. Download `Auralyne.dmg`.
2. Open and drag Auralyne to Applications.
3. First launch: right-click → Open (Gatekeeper bypass).
```

### Verification
```markdown
## Verify Installation

1. Launch Auralyne.
2. You should see the chat interface.
3. Check version: Settings → About → v0.1.29+.
```

### Troubleshooting
```markdown
## Troubleshooting

### Windows: "Windows protected your PC"
- Click "More info" → "Run anyway".
- This is normal for unsigned apps.

### Linux: "Unable to locate package"
- Ensure `.deb` file downloaded completely.
- Try: `sudo apt-get install -f` after dpkg.

### App won't start
- Check system requirements.
- Look for crash logs: `%APPDATA%/Auralyne/logs/` (Windows) or `~/.config/Auralyne/logs/` (Linux).
```

## Platform-specific considerations

### Windows
- SmartScreen warnings for unsigned apps.
- Antivirus false positives.
- Per-user vs. system-wide install.

### Linux
- `.deb` vs. `.rpm` vs. AppImage.
- Dependencies (webkit2gtk for Tauri apps).
- Desktop entry and icon installation.

### macOS
- Gatekeeper quarantine.
- Code signing and notarization.
- Apple Silicon vs. Intel.""",
            ),
        ],
    ),
]
