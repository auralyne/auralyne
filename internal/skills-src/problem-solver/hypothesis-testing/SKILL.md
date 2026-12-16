---
name: Hypothesis Testing
description: Test hypotheses systematically: formulation, experiment design, evidence evaluation, and conclusion drawing.
version: 1.0.0
author: Auralyne
tags: []
---

# Hypothesis Testing

## Purpose
Move from guessing to knowing — structured experiments that distinguish
between competing explanations.

## Hypothesis formulation

Weak: "The cache might be the problem."
Strong: "If the cache returns stale descriptors, disabling it will make
sync reflect updates immediately."

Strong hypotheses have:
- **Prediction**: what will we observe if true?
- **Test**: what experiment distinguishes it?
- **Falsification**: what result would disprove it?

## Experiment design principles

### One variable at a time
Change one thing, observe result. Multiple changes = can't attribute effect.

### Control where possible
Compare treated vs. untreated, before vs. after, expected vs. actual.

### Cheap tests first
Rank experiments by information-gain ÷ cost:

```markdown
| Hypothesis | Test | Cost | Info gain |
|------------|------|------|-----------|
| Cache stale | Disable cache, sync, check | 5min | High |
| Network slow | time curl download | 2min | Medium |
| Parse slow | profile with perf | 30min | High |
```

### Record everything
- What was tested, how, what observed.
- Eliminated hypotheses are valuable — prevents re-testing.

## Evidence evaluation

- **Corroboration**: multiple independent tests support hypothesis.
- **Disconfirmation**: one solid counter-test kills it.
- **Confidence levels**: "verified" > "likely" > "possible" > "speculation" —
  label honestly.

## Common traps

- **Confirmation bias**: seeking evidence FOR preferred hypothesis.
- **Texas sharpshooter**: fitting explanation to random data.
- **Overfitting explanation**: complex theory explaining everything explains
  nothing.
- **Stopping at first plausible answer**: keep testing until confident or
  out of cheap options.
