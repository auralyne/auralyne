---
name: Code Quality Analysis
description: Detect bad practices: duplication, god functions, leaky abstractions, dead code and inconsistent conventions.
version: 1.0.0
author: Auralyne
tags: []
---

# Code Quality Analysis

## Purpose
Find structural problems that make code hard to change safely.

## Detection checklist

### Duplication
- Near-identical blocks differing only in literals → extract function/template.
- Same validation logic in 3+ places → single source of truth.
- Copy-paste with drift: two versions that *should* match but subtly differ —
  highest-risk duplication.

### Complexity
- Functions >50 lines, nesting >4 levels, boolean expressions >3 terms.
- Cyclomatic complexity proxies: count `if`/`match`/`&&`/`||`/early returns.
- Long parameter lists (>4 params) → introduce a struct/options object.

### Abstraction smells
- **Leaky abstraction**: callers must know internal details to use the API.
- **Premature abstraction**: generic framework built for one call site.
- **Wrong abstraction**: two similar-looking things forced into one interface.
- **Feature envy**: a function manipulates another object's data more than its
  own → move it.

### Dead and speculative code
- Unused functions, unreachable branches, commented-out code.
- "Just in case" parameters and flags never exercised.
- Abstractions with a single implementation and no planned second one.

### Consistency
- Mixed naming conventions in the same module.
- Inconsistent error handling (panic in one path, Result in another).
- Style drift within a file — follow the file's dominant convention.

## Method

1. Skim the whole file/module first — quality is a whole-system property.
2. For each smell, cite `file:line` and name the smell precisely.
3. Suggest the minimal fix, not a rewrite.
4. Rank by maintenance cost: which issue will hurt most in 6 months?
