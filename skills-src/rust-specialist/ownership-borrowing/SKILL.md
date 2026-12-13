---
name: Ownership & Borrowing
description: Master Rust's ownership system: moves, borrows, lifetimes, and the borrow checker's rules.
version: 1.0.0
author: Auralyne
tags: []
---

# Ownership & Borrowing

## Purpose
Understand Rust's core memory safety guarantee — the borrow checker enforces
rules at compile time, eliminating entire classes of bugs.

## Ownership rules

1. Each value has exactly ONE owner.
2. When owner goes out of scope, value is dropped.
3. Ownership can be MOVED or BORROWED, never copied implicitly.

```rust
// Move — ownership transfers
let s1 = String::from("hello");
let s2 = s1;  // s1 moved, can't use anymore
// println!("{}", s1);  // ERROR

// Clone — explicit copy
let s1 = String::from("hello");
let s2 = s1.clone();  // both valid
```

## Borrowing rules

### Immutable borrows (`&T`)
- Multiple immutable borrows allowed simultaneously.
- No mutable borrows while immutable borrows exist.
- Original owner can't mutate while borrowed.

```rust
fn print_len(s: &String) {
    println!("Length: {}", s.len());
}

let s = String::from("hello");
print_len(&s);  // OK — immutable borrow
print_len(&s);  // OK — another immutable borrow
println!("{}", s);  // OK — borrow ended
```

### Mutable borrows (`&mut T`)
- Only ONE mutable borrow at a time.
- No other borrows (mutable or immutable) while mutable borrow exists.

```rust
fn push_str(s: &mut String) {
    s.push_str(" world");
}

let mut s = String::from("hello");
push_str(&mut s);  // OK — mutable borrow
// println!("{}", s);  // ERROR — s still borrowed? No, borrow ended.
println!("{}", s);  // OK — borrow ended after function returns
```

## Lifetimes

### Why lifetimes exist
Prevent dangling references — references must not outlive their data.

```rust
// ERROR: returns reference to local variable
fn dangling() -> &String {
    let s = String::from("hello");
    &s  // s dropped at end of function
}

// OK: lifetime annotation
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}
```

### Lifetime elision rules
Compiler infers lifetimes in common cases:
1. Each input reference gets its own lifetime.
2. If exactly one input lifetime, it's assigned to output.
3. If multiple input lifetimes but one is `&self`/`&mut self`, it's assigned
   to output.

```rust
// Elided — compiler infers
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}

// Explicit — multiple inputs, ambiguous output
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { ... }
```

## Common borrow checker errors

### Cannot borrow as mutable because also borrowed as immutable
```rust
let mut s = String::from("hello");
let r1 = &s;      // immutable borrow
let r2 = &mut s;  // ERROR: can't mutably borrow while r1 exists
println!("{}", r1);
```

Fix: end r1's borrow before r2:
```rust
let r1 = &s;
println!("{}", r1);  // r1 borrow ends here
let r2 = &mut s;      // OK now
```

### Cannot move out of borrowed content
```rust
fn process(s: &String) {
    let owned = s;  // ERROR: can't move out of borrow
}
```

Fix: clone or restructure:
```rust
fn process(s: &String) {
    let owned = s.clone();  // explicit copy
}
```

## Smart pointers

```rust
// Box<T> — heap allocation, single owner
let b = Box::new(5);

// Rc<T> — reference counting, shared ownership (single-threaded)
let rc = Rc::new(5);
let rc2 = Rc::clone(&rc);  // both valid

// Arc<T> — atomic reference counting, thread-safe
let arc = Arc::new(5);
let arc2 = Arc::clone(&arc);

// RefCell<T> — interior mutability (runtime borrow checking)
let cell = RefCell::new(5);
*cell.borrow_mut() += 1;

// Mutex<T> — thread-safe interior mutability
let mutex = Mutex::new(5);
*mutex.lock().unwrap() += 1;
```
