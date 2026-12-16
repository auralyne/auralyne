---
name: Concurrency
description: Design concurrent systems: async programming, thread pools, locks, channels, and race condition prevention.
version: 1.0.0
author: Auralyne
tags: []
---

# Concurrency

## Purpose
Handle multiple tasks simultaneously without bugs — races, deadlocks,
starvation.

## Concurrency models

### Async/await (cooperative)
```rust
// Tasks yield at await points
async fn process() {
    let data = fetch().await;  // yields here
    compute(data);             // CPU work (blocks)
    save().await;              // yields here
}
```

- **Pros**: efficient, low overhead, many concurrent tasks.
- **Cons**: must not block, complexity in reasoning.

### Threads (preemptive)
```rust
std::thread::spawn(|| {
    // Runs independently, can be preempted
});
```

- **Pros**: true parallelism for CPU-bound work.
- **Cons**: higher overhead, context switching.

### Actor model
```rust
// Each actor has own state, communicates via messages
actor.on_message(|msg| {
    // Process message, update state
});
```

- **Pros**: no shared state, natural isolation.
- **Cons**: message passing overhead, distributed complexity.

## Synchronization primitives

### Mutex
```rust
let counter = Mutex::new(0);
let mut lock = counter.lock().unwrap();
*lock += 1;
drop(lock); // release
```

- **Use for**: short critical sections, exclusive access.
- **Avoid**: holding across await points, long operations.

### RwLock
```rust
let data = RwLock::new(HashMap::new());
// Multiple readers OK
let read = data.read().unwrap();
// One writer at a time
let mut write = data.write().unwrap();
```

- **Use for**: read-heavy workloads.

### Channels
```rust
// Bounded — backpressure
let (tx, rx) = mpsc::channel(100);

// Unbounded — risk of memory exhaustion
let (tx, rx) = mpsc::unbounded_channel();
```

- **Use for**: producer-consumer, work distribution.

### Atomics
```rust
let counter = AtomicU64::new(0);
counter.fetch_add(1, Ordering::SeqCst);
```

- **Use for**: simple counters, flags — lock-free.

## Race condition prevention

### Common races
- **Read-modify-write**: check-then-act without lock.
- **TOCTOU**: time-of-check to time-of-use.
- **Lost updates**: two writers overwrite each other.
- **Deadlock**: circular lock dependencies.

### Prevention strategies
- **Minimize shared state**: prefer message passing.
- **Lock ordering**: always acquire locks in same order.
- **Immutable data**: share read-only data freely.
- **Atomic operations**: CAS for lock-free updates.
- **Testing**: stress tests, model checking (loom for Rust).
