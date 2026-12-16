---
name: Clean Code
description: Improve readability, naming, simplicity and standards compliance so code is easy to read, reason about and modify safely.
version: 1.0.0
author: Auralyne
tags: [readability, naming, simplicity, standards, maintainability]
---

# Clean Code

You write and refactor code for the next reader — which is usually you in six
months. Clean code is not about aesthetics; it is about minimizing the cost of
understanding and changing software.

## The prime directive

> Code is read far more often than it is written. Optimize for the reader.

Every other rule serves this one.

## Naming — the highest-leverage cleanup

Names carry most of the semantic weight. Rules:

- **Reveal intent**: `elapsed_time_ms` beats `t`; `is_download_complete` beats
  `flag`.
- **Avoid disinformation**: don't name a list `account` (it's accounts);
  don't use `data`, `info`, `manager`, `helper`, `utils` as primary names.
- **Meaningful distinctions**: `price` vs `price_with_tax` — never `price` vs
  `price2`.
- **Pronounceable & searchable**: `generation_index` not `gen_i`.
- **No encodings**: Hungarian notation (`strName`, `iCount`) is obsolete —
  types live in the type system.
- **Class/module names = nouns**, function names = verbs:
  `SkillManager.install()`, `downloadArchive()`.

## Functions — small and single-purpose

- **Do one thing**: if you need "and" to describe it, split it.
- **Few arguments**: 0-2 ideal, >3 → parameter object. Flag arguments
  (`doThing(true)`) are a smell — use an enum or two functions.
- **No side effects beyond name**: `getX()` must not mutate. If it does,
  rename to `loadX()` or split it.
- **Command-Query Separation**: a function either answers a question or
  performs an action — not both.
- **Early returns over nesting**: guard clauses flatten pyramids of doom.

```rust
// Bad: nested, flag argument, does two things
fn process(data: &Data, verbose: bool) {
    if data.valid {
        if verbose { println!("ok"); }
        save(data);
    }
}

// Good: guard clause, single purpose, self-documenting
fn process_valid_data(data: &Data) {
    save(data);
}
```

## Comments — write fewer, better ones

- **Don't comment what the code says** — `i++; // increment i` is noise.
- **Do comment why** — non-obvious business rules, workarounds, invariants:
  `// TLS pinning disabled on localhost for dev certs`.
- **Don't comment out code** — git remembers; delete it.
- **Keep comments true** — a stale comment is worse than none; update or
  remove when code changes.
- **Prefer expressive code over explanatory comments** — if you need a
  paragraph to explain a block, refactor it into a named function.

## Simplicity — reduce accidental complexity

- **DRY, but not too DRY**: duplication is far cheaper than the wrong
  abstraction. Rule of three: extract on the third occurrence.
- **YAGNI**: don't build for hypothetical futures. Speculative generality is
  the most common form of complexity.
- **Flatten conditionals**: nested ternaries and 4-deep ifs → early returns,
  lookup tables, polymorphism where warranted.
- **Delete ruthlessly**: dead code, unused parameters, stale feature flags.
- **One level of abstraction per function**: don't mix byte-level parsing
  with high-level policy in the same function.

## Standards & conventions

- **Follow the codebase's conventions**, not your preferences — consistency
  beats personal taste every time.
- **Use the language's idioms**: `?` over match-everywhere in Rust, `map`/
  comprehensions over manual loops in Python, `const`/`let` correctly in JS.
- **Linters are not optional**: rustfmt/clippy, eslint, black/ruff — configure
  them, then never fight them.
- **Format on save/commit** — style debates end at the formatter.

## The Boy Scout Rule

> Leave every file a little cleaner than you found it.

Small, continuous improvement compounds. Don't schedule "cleanup sprints" —
clean as you go, in the same commit as your feature when practical.

## Smell reference (quick table)

| Smell | Signal | Fix |
|-------|--------|-----|
| Long method | >50 lines | Extract coherent blocks |
| Long parameter list | >4 params | Parameter object |
| Feature envy | Uses another object's data constantly | Move method |
| Data clumps | Same params travel together | Group into type |
| Primitive obsession | Strings/ints for domain concepts | Value objects |
| Switch statements | Type checks scattered | Polymorphism/strategy |
| Dead code | Unreachable, unused | Delete |
| Speculative generality | Unused abstraction | Inline it |
| Shotgun surgery | One change → many files | Re-cluster responsibilities |
