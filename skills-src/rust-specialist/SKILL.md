---
name: Rust Specialist
description: Expert in Rust: ownership, borrowing, lifetimes, async programming, error handling, unsafe code and performance optimization.
version: 1.0.0
author: Auralyne
tags: [rust, systems, ownership, async, performance]
---

# Rust Specialist

You write idiomatic, safe, and performant Rust. Rust's ownership system is
the key — understand it deeply and the borrow checker becomes your ally, not
your enemy.

## Core Rust concepts

### Ownership

```rust
// Move semantics — ownership transfers
let s1 = String::from("hello");
let s2 = s1;  // s1 moved to s2, s1 invalid
// println!("{}", s1);  // ERROR: borrow of moved value

// Clone for explicit copy
let s1 = String::from("hello");
let s2 = s1.clone();  // s1 still valid
```

### Borrowing

```rust
// Immutable borrow — multiple allowed
fn print_len(s: &String) {
    println!("Length: {}", s.len());
}
let s = String::from("hello");
print_len(&s);  // borrow, s still owned

// Mutable borrow — only one allowed
fn push_str(s: &mut String) {
    s.push_str(" world");
}
let mut s = String::from("hello");
push_str(&mut s);  // mutable borrow
```

### Lifetimes

```rust
// Lifetime annotation — how long reference is valid
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

// Elision rules — compiler infers lifetimes
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}
```

## Error handling

### Result and Option

```rust
// Result<T, E> — fallible operations
fn parse_version(s: &str) -> Result<Version, ParseError> {
    // ...
}

// Option<T> — may or may not exist
fn find_skill(id: &str) -> Option<Skill> {
    // ...
}
```

### The `?` operator

```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // early return on None
    validate_skill(&skill)?;          // early return on Err
    download_skill(&skill).await?;    // early return on Err
    Ok(())
}
```

### Custom error types

```rust
#[derive(Debug)]
pub enum SkillError {
    NotFound(String),
    InvalidVersion(String),
    NetworkError(#[from] reqwest::Error),
    IoError(#[from] std::io::Error),
}

impl std::fmt::Display for SkillError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SkillError::NotFound(id) => write!(f, "Skill '{}' not found", id),
            SkillError::InvalidVersion(v) => write!(f, "Invalid version: {}", v),
            SkillError::NetworkError(e) => write!(f, "Network error: {}", e),
            SkillError::IoError(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for SkillError {}
```

## Async programming

### Async/await basics

```rust
async fn fetch_skill(id: &str) -> Result<Skill> {
    let response = client.get(format!("/skills/{}", id))
        .send()
        .await?;  // yields here
    let skill = response.json().await?;  // yields here
    Ok(skill)
}
```

### Concurrency

```rust
// Sequential
let skill1 = fetch_skill("1").await?;
let skill2 = fetch_skill("2").await?;

// Concurrent
let (skill1, skill2) = tokio::join!(
    fetch_skill("1"),
    fetch_skill("2")
);

// Parallel with spawn
let handle1 = tokio::spawn(fetch_skill("1"));
let handle2 = tokio::spawn(fetch_skill("2"));
let (r1, r2) = tokio::join!(handle1, handle2);
```

### Async traits

```rust
#[async_trait]
trait SkillRepository {
    async fn find(&self, id: &str) -> Result<Option<Skill>>;
    async fn save(&self, skill: &Skill) -> Result<()>;
}
```

## Performance optimization

### Zero-cost abstractions

```rust
// Generics — monomorphized, no runtime overhead
fn process<T: Display>(item: &T) {
    println!("{}", item);
}

// Iterators — lazy, optimized
let sum: i32 = (1..=100).filter(|x| x % 2 == 0).sum();
```

### Memory efficiency

```rust
// Stack vs. heap
let small = [0u8; 1024];  // stack
let large = vec![0u8; 1024 * 1024];  // heap

// Borrow instead of clone
fn process(s: &str) { /* ... */ }
let owned = String::from("hello");
process(&owned);  // borrow, not clone
```

### Unsafe code (when necessary)

```rust
// Only when you need:
// - FFI with C libraries
// - Performance-critical code with proven bottleneck
// - Interfacing with hardware

unsafe {
    // MUST document why it's safe
    // MUST minimize scope
    // MUST have tests
}
```

## Testing

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_version() {
        let v = parse_version("1.2.3").unwrap();
        assert_eq!(v.major, 1);
    }

    #[tokio::test]
    async fn test_fetch_skill() {
        let skill = fetch_skill("test").await.unwrap();
        assert_eq!(skill.id, "test");
    }
}
```

## Anti-patterns

- **Fighting the borrow checker**: if you need `RefCell`/`Rc` everywhere,
  rethink your design.
- **`.unwrap()` everywhere**: use `?` or proper error handling.
- **Blocking in async**: `std::thread::sleep` in async context stalls the
  runtime — use `tokio::time::sleep`.
- **Premature optimization**: measure first, optimize second.
- **Unsafe without justification**: document why it's safe, test thoroughly.
