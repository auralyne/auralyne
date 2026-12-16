---
name: Technical Debt
description: Evaluate technical debt: types of debt, measurement, prioritization, and repayment strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Technical Debt

## Purpose
Understand and manage technical debt — it's a liability that compounds.

## Types of technical debt

### Deliberate debt
Shortcut taken knowingly, documented, planned for repayment.
```python
# TODO: Replace with proper auth in v2.0
# Temporary: using simple password check
if password == "admin123":  # TECH DEBT
    return True
```

### Accidental debt
Poor decisions made unknowingly.
```python
# Bad: copied code without understanding
# Didn't know better pattern existed
```

### Bit rot
Dependencies decay over time.
```python
# Using library from 2015, no longer maintained
import old_library  # Security vulnerabilities, no updates
```

## Debt metrics

### Quantitative
```markdown
## Technical debt metrics
- TODOs/FIXMEs: 47
- Deprecated APIs: 12 usages
- Missing tests: 3 critical modules
- Old dependencies: 8 packages >2 years
- Large files: 5 files >1000 lines
- Cyclomatic complexity >10: 23 functions
```

### Qualitative
- Developer complaints about code.
- Slow feature development.
- Frequent bugs in certain areas.
- High onboarding time for new devs.

## Debt prioritization

```
Priority = Impact × Probability × Cost-to-fix-later
```

### High priority (fix now)
- Security vulnerabilities.
- Data loss risks.
- Blocking other work.
- Cheap to fix now, expensive later.

### Medium priority (plan)
- Performance issues.
- Missing tests for critical paths.
- Outdated dependencies.

### Low priority (backlog)
- Style inconsistencies.
- Minor refactoring.
- Documentation gaps.

## Repayment strategies

### Boy Scout Rule
Leave code better than you found it — small improvements always.

### Dedicated sprints
Allocate time specifically for debt repayment.

### Refactoring during features
Improve code you're already touching.

### Debt tracking
```markdown
## Debt backlog
| ID | Description | Impact | Effort | Priority |
|----|-------------|--------|--------|----------|
| D1 | Replace auth system | High | 2 weeks | P1 |
| D2 | Add tests for payments | High | 1 week | P1 |
| D3 | Update dependencies | Medium | 3 days | P2 |
```

## Anti-patterns

- Ignoring debt until crisis.
- Rewriting everything (big bang) instead of incremental.
- No debt tracking — invisible debt grows.
- Punishing developers for documenting debt.
