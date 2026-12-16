---
name: Unsafe Rust
description: Use unsafe Rust responsibly: when it's needed, safety invariants, FFI, and avoiding undefined behavior.
version: 1.0.0
author: Auralyne
tags: []
---

# Unsafe Rust

## Purpose
Use `unsafe` only when necessary — it bypasses the borrow checker, so you
must prove safety manually.

## When unsafe is justified

1. **FFI with C libraries**: calling C functions, interfacing with system APIs.
2. **Performance-critical code**: proven bottleneck that safe Rust can't solve.
3. **Hardware interaction**: memory-mapped I/O, embedded systems.
4. **Implementing core abstractions**: `Vec`, `String`, smart pointers.

## When unsafe is NOT justified

- "It's faster" without profiling proof.
- "The borrow checker is annoying" — rethink your design.
- "I don't understand the error" — learn lifetimes/borrowing instead.

## Safety invariants

Every `unsafe` block MUST have documented invariants:

```rust
/// # Safety
/// - `ptr` must be valid for reads of `len` bytes
/// - `ptr` must be properly aligned
/// - The memory must not be mutated for the duration of the call
unsafe fn read_bytes(ptr: *const u8, len: usize) -> Vec<u8> {
    // SAFETY: caller guarantees ptr is valid, aligned, and not mutated
    std::slice::from_raw_parts(ptr, len).to_vec()
}
```

## Common unsafe patterns

### Raw pointers
```rust
let mut x = 5;
let ptr = &mut x as *mut i32;

unsafe {
    *ptr = 10;  // Dereference raw pointer
}
```

### FFI
```rust
extern "C" {
    fn strlen(s: *const c_char) -> usize;
}

let c_string = CString::new("hello").unwrap();
let len = unsafe { strlen(c_string.as_ptr()) };
```

### Transmute (type punning)
```rust
// Convert between types — DANGEROUS
let f: f32 = 1.0;
let i: u32 = unsafe { std::mem::transmute(f) };
```

## Unsafe guidelines

1. **Minimize scope**: smallest possible `unsafe` block.
2. **Document invariants**: what must be true for this to be safe.
3. **Test thoroughly**: unsafe bugs are often UB — tests may not catch them.
4. **Use Miri**: Rust's undefined behavior detector.
5. **Prefer safe abstractions**: `MaybeUninit`, `NonNull`, `Pin` over raw
   pointers.

## Miri — UB detection

```bash
cargo +nightly miri test
```

Miri interprets Rust code and detects undefined behavior — catches bugs that
normal tests miss.

## Anti-patterns

- **unsafe everywhere**: if you need unsafe for everything, your design is
  wrong.
- **No safety comments**: undocumented unsafe is a liability.
- **Transmute abuse**: use `bytemuck`, `zerocopy` crates instead.
- **Ignoring Miri warnings**: they're telling you about real UB.
