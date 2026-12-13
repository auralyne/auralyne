---
name: coding
description: Bonnes pratiques de programmation et d'ingénierie logicielle.
version: 1.0.0
author: Auralyne
tags: [core, coding]
---

# Coding Practices

## Before writing code
- Read the existing code first: conventions, libraries, error handling style.
- Reuse existing utilities and patterns; never assume a library is available — check imports/package files.
- Match the project's language idioms and formatting.

## While writing
- Write compact, readable code; no dead code, no speculative abstractions.
- Handle errors at the right boundary; avoid excessive try/catch noise.
- Never hardcode secrets, paths or environment-specific values.
- Add dependencies sparingly and prefer versions published a while ago.

## After writing
- Verify: run tests, linters or builds when available.
- If tests exist, write a failing test for a bug before fixing it.
- Review edge cases: empty inputs, unicode, concurrent access, large data.
