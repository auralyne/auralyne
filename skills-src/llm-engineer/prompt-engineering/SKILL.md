---
name: Prompt Engineering
description: Engineer prompts systematically: structure, few-shot examples, chain-of-thought, and prompt testing.
version: 1.0.0
author: Auralyne
tags: []
---

# Prompt Engineering

## Purpose
Extract reliable behavior from LLMs through prompt design — prompts are
programs, treat them as such.

## Anatomy of an effective prompt

```
[SYSTEM] You are a code review assistant for a Rust codebase.
         Review for correctness, security, and idiomatic style.
         Output findings as JSON: {"severity": "...", "file": "...", "issue": "...", "fix": "..."}

[CONTEXT] Repository conventions: <style guide excerpt>
          Relevant files: <file contents or summaries>

[USER] Review this diff:
<diff>
```

## Techniques ranked by reliability

### 1. Structured output (most reliable)
Function calling / JSON schema — eliminates parsing failures entirely.

### 2. Few-shot examples
2-5 input→output pairs. More important than instructions for format tasks.
Cover edge cases IN the examples.

### 3. Explicit constraints
"Respond in exactly 3 bullet points" beats "be concise".
Negative constraints: "Do NOT include explanations" works better than
"only the answer" sometimes — test both.

### 4. Chain-of-thought
For multi-step reasoning. Ask for reasoning THEN answer, or use structured
scratchpad. Measure — CoT can hurt simple tasks and wastes tokens.

### 5. Role/persona
Helps tone and domain framing; weak alone for accuracy.

## Iteration workflow

1. Write v1 prompt + eval set (20-50 cases).
2. Run eval, categorize failures: format? knowledge? reasoning? instruction-following?
3. Fix ONE thing per iteration (isolate variables).
4. Track prompt version ↔ eval score in version control.
5. Ship only improvements that beat baseline on eval.

## Anti-patterns

- Prompting by vibes — no eval set, no measurement.
- Mega-prompts: one prompt doing five jobs → split into pipeline stages.
- Over-constraining: 20 rules → model drops half; keep <10 key rules.
- Ignoring temperature: reasoning tasks → low temp (0-0.3); creative → higher.
