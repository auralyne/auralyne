---
name: Concept Explanation
description: Explain concepts clearly: analogies, layered depth, examples, and checking for understanding.
version: 1.0.0
author: Auralyne
tags: []
---

# Concept Explanation

## Purpose
Make complex ideas understandable — clarity is kindness.

## Explanation strategies

### Analogy first
Anchor new concepts to known ones:

```markdown
## Recursion
Think of Russian nesting dolls: to open the outer doll, you must first open
the inner one. The innermost doll (base case) opens immediately — then each
level closes in reverse order.

In code: function calls itself with a smaller problem until base case,
then results combine on the way back up.
```

### Layered explanation
Start simple, offer depth:

```
Level 1 (30 sec): "Ownership means only one variable can own data at a time."
Level 2 (2 min): "When you assign a String to another variable, ownership
moves — the original can't be used. Clone if you need a copy."
Level 3 (10 min): "The borrow checker enforces rules at compile time:
immutable borrows coexist, mutable borrows are exclusive, references can't
outlive their data."
```

### Concrete examples
Abstract → concrete:

```markdown
# Bad: "Functions can return references with lifetimes"
# Good:
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

// 'a means: the returned reference lives as long as BOTH inputs
// — can't return a reference to something that dies first
```

## Checking understanding

Don't ask "does that make sense?" — people say yes anyway. Instead:

- "Can you explain it back in your own words?"
- "What would happen if we changed X?"
- "Where might this go wrong?"
- Give a quick exercise and watch them apply it.

## Explanation anti-patterns

- Jargon stacking without definitions.
- Explaining WHAT without WHY.
- Assuming prior knowledge that isn't there.
- One-size-fits-all depth — calibrate to the learner.
