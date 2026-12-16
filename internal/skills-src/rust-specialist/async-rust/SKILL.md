---
name: Async Rust
description: Async programming in Rust: futures, async/await, Tokio runtime, channels, and common pitfalls.
version: 1.0.0
author: Auralyne
tags: []
---

# Async Rust

## Purpose
Write concurrent, non-blocking Rust code using async/await and Tokio.

## Async fundamentals

### What is a Future?
A Future is a value that may complete later — like a Promise in JS.

```rust
// async fn returns impl Future
async fn fetch_data() -> Result<Data> {
    // This doesn't run yet — returns a Future
    let response = client.get(url).send().await?;
    Ok(response.json().await?)
}

// To execute, you need an executor (runtime)
#[tokio::main]
async fn main() {
    let data = fetch_data().await?;  // Now it runs
}
```

### async/await syntax

```rust
async fn example() {
    // Sequential
    let a = fetch_a().await?;
    let b = fetch_b().await?;

    // Concurrent
    let (a, b) = tokio::join!(
        fetch_a(),
        fetch_b()
    );

    // Spawned (runs in background)
    let handle = tokio::spawn(async {
        expensive_computation().await
    });
    let result = handle.await??;
}
```

## Tokio runtime

### Basic setup

```rust
#[tokio::main]
async fn main() {
    // Multi-threaded runtime (default)
    run().await;
}

// Or explicit
fn main() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        run().await;
    });
}
```

### Task spawning

```rust
// Spawn on current runtime
let handle = tokio::spawn(async move {
    process_data(data).await
});

// Spawn blocking (for CPU-bound work)
let result = tokio::task::spawn_blocking(|| {
    cpu_intensive_function()
}).await?;
```

## Channels

### mpsc (multi-producer, single-consumer)

```rust
// Bounded — backpressure
let (tx, mut rx) = tokio::sync::mpsc::channel::<WorkItem>(100);

// Producer
tx.send(item).await?;

// Consumer
while let Some(item) = rx.recv().await {
    process(item).await;
}
```

### oneshot (single value)

```rust
let (tx, rx) = tokio::sync::oneshot::channel();
tokio::spawn(async move {
    let result = compute().await;
    tx.send(result).ok();
});
let result = rx.await?;
```

## Common pitfalls

### Blocking in async context

```rust
// BAD: blocks the executor
async fn bad() {
    std::thread::sleep(Duration::from_secs(1));  // Blocks ALL tasks
    let data = fetch().await;
}

// GOOD: async sleep
async fn good() {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let data = fetch().await;
}

// For CPU-bound work, use spawn_blocking
let result = tokio::task::spawn_blocking(|| {
    cpu_intensive_work()
}).await?;
```

### Forgetting to await

```rust
// BAD: floating future
async fn bad() {
    fetch_data();  // Returns Future, never executed!
}

// GOOD: await it
async fn good() {
    fetch_data().await;
}
```

### Holding locks across await

```rust
// BAD: lock held across await
async fn bad(mutex: &Mutex<Data>) {
    let guard = mutex.lock().unwrap();
    fetch().await;  // Other tasks can't access mutex!
    drop(guard);
}

// GOOD: drop lock before await
async fn good(mutex: &Mutex<Data>) {
    let data = {
        let guard = mutex.lock().unwrap();
        guard.clone()  // Extract needed data
    };  // Lock released here
    fetch().await;
    // Re-acquire if needed
}
```
