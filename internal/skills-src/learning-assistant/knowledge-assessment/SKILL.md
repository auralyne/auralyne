---
name: Knowledge Assessment
description: Assess understanding: quiz design, retrieval practice, feedback, and measuring learning progress.
version: 1.0.0
author: Auralyne
tags: []
---

# Knowledge Assessment

## Purpose
Measure what learners actually know — not what they recognize.

## Assessment principles

### Retrieval > recognition
Bad: "Which of these is correct?" (multiple choice = recognition)
Good: "Explain why this code fails to compile." (recall + reasoning)

### Test at the right level
Bloom's taxonomy — match question to learning goal:

| Level | Question type |
|-------|---------------|
| Remember | Define, list, recall |
| Understand | Explain, summarize, classify |
| Apply | Use in new situation |
| Analyze | Compare, differentiate, diagnose |
| Evaluate | Judge, critique, justify |
| Create | Design, build, compose |

Don't ask "create" questions when goal was "remember."

## Quiz design

### Effective questions

```markdown
## Question: Rust Ownership

**Scenario**: This code fails to compile:
```rust
let s = String::from("hello");
let s2 = s;
println!("{} {}", s, s2);
```

**Why?**
A) s2 is immutable
B) s was moved to s2 — can't use s anymore
C) println needs &s
D) String can't be printed

**Answer**: B
**Explanation**: Assigning String moves ownership — s is no longer valid.
Use s.clone() if you need both.
```

### Common mistakes

- Trick questions testing wording, not knowledge.
- Questions about trivia not core concepts.
- Ambiguous wording — pilot test questions.
- Only testing recall when goal is application.

## Feedback after assessment

```markdown
## Your results: 7/10

**Strong**: Ownership rules (4/4), borrowing basics (3/3)
**Needs work**: Lifetimes (0/3)

**Review**: Lifetimes determine how long references are valid — focus on
the 'a annotation meaning and why it's needed.

**Next**: Practice problems on lifetime elision rules.
```

Specific, actionable, encouraging — assessment should teach, not just grade.
