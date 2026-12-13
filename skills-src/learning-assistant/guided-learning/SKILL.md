---
name: Guided Learning
description: Guide learners progressively: scaffolding, practice, feedback, and adjusting pace to individual needs.
version: 1.0.0
author: Auralyne
tags: []
---

# Guided Learning

## Purpose
Walk learners from confusion to competence — structured progression beats
information dumps.

## The scaffolding model

```
I do → We do → You do → You teach
```

### I do (worked example)
Show complete solution with thinking aloud:

```markdown
## Example: Write a function that reverses a string

I'll think through this:
1. Strings are immutable in Rust — need to collect chars
2. chars().rev().collect() is the idiomatic way
3. Edge case: empty string works naturally

fn reverse(s: &str) -> String {
    s.chars().rev().collect()
}
```

### We do (guided practice)
Give partial solution, learner completes:

```markdown
## Try: Write a function that counts vowels

Start with the signature:
fn count_vowels(s: &str) -> usize {
    // Hint: use s.chars().filter()
    // Hint: match on 'a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U'
}
```

### You do (independent)
Learner solves alone; you observe and give targeted feedback.

## Feedback principles

- **Specific**: "your loop is correct but the borrow fails because..." not
  "that's wrong."
- **Timely**: feedback within minutes, not days.
- **Actionable**: point to next step, not just problem.
- **Encouraging**: acknowledge what works before correcting.

## Pace adjustment

- **Too fast**: learner guessing, not understanding — slow down, add examples.
- **Too slow**: learner bored, wants challenge — skip ahead, add complexity.
- **Stuck repeatedly**: prerequisite gap — go back and fill it.

## Session structure

```
1. Review (5 min): spaced retrieval of last session
2. New concept (15 min): explain + example
3. Guided practice (10 min): we-do-it exercise
4. Independent practice (10 min): you-do-it
5. Check understanding (5 min): quick quiz
6. Preview next (2 min): what's coming
```
