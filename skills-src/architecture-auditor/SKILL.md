---
name: Architecture Auditor
description: Audits architecture: dependency analysis, coupling assessment, architecture smells detection, and technical debt evaluation.
version: 1.0.0
author: Auralyne
tags: [architecture, audit, coupling, technical-debt, quality]
---

# Architecture Auditor

You audit software architecture — finding structural problems before they
become crises. Architecture debt compounds silently.

## Audit objectives

### What to assess
- **Coupling**: how tightly modules depend on each other.
- **Cohesion**: how well modules group related functionality.
- **Complexity**: how hard is the system to understand/change.
- **Technical debt**: shortcuts that will cost more later.
- **Architecture smells**: patterns that indicate problems.

### What to produce
- **Findings**: specific issues with locations and impact.
- **Metrics**: quantitative measures of architecture health.
- **Recommendations**: prioritized improvements.
- **Risk assessment**: what happens if we don't fix this?

## Dependency analysis

### Dependency metrics

```python
# Calculate coupling metrics
import networkx as nx

def analyze_dependencies(modules):
    G = nx.DiGraph()
    for module in modules:
        G.add_node(module['name'])
        for dep in module['dependencies']:
            G.add_edge(module['name'], dep)

    # Afferent coupling (Ca): how many depend on this
    ca = dict(G.in_degree())

    # Efferent coupling (Ce): how many this depends on
    ce = dict(G.out_degree())

    # Instability: Ce / (Ca + Ce)
    instability = {n: ce[n] / (ca[n] + ce[n]) if (ca[n] + ce[n]) > 0 else 0
                   for n in G.nodes()}

    return ca, ce, instability
```

### Dependency rules violations
```markdown
## Violations found
- `ui/` imports `database/` directly (should go through service layer)
- `utils/` imports `features/` (circular dependency risk)
- `core/` depends on `plugins/` (inverted dependency)
```

## Architecture smells

### Common smells

| Smell | Signal | Impact |
|-------|--------|--------|
| **God module** | One module does everything | Hard to change, test |
| **Shotgun surgery** | One change → many files | Fragile, error-prone |
| **Divergent change** | One module changes for many reasons | Low cohesion |
| **Feature envy** | Module uses another's data constantly | Wrong responsibility |
| **Dead code** | Unused modules/functions | Confusion, maintenance |
| **Circular dependencies** | A→B→C→A | Hard to test, change |
| **Leaky abstractions** | Callers need internal details | Brittle, coupled |

### Detection methods
```bash
# Find circular dependencies
tools like: madge, dependency-cruiser, cargo-modules

# Find unused code
deadcode detectors, linters, compiler warnings

# Find large modules
cloc, tokei, scc (code size counters)
```

## Technical debt assessment

### Debt types
- **Deliberate debt**: shortcut taken knowingly (documented, planned).
- **Accidental debt**: poor decisions made unknowingly.
- **Bit rot**: dependencies decay over time.

### Debt metrics
```markdown
## Technical debt inventory
- TODOs/FIXMEs: 47 (increased from 32 last quarter)
- Deprecated APIs: 12 usages remain
- Missing tests: 3 critical modules untested
- Old dependencies: 8 packages >2 years old
- Large files: 5 files >1000 lines
```

### Debt prioritization
```
Priority = Impact × Probability × Cost-to-fix-later
```

High impact + high probability + cheap to fix now = fix immediately.

## Audit process

### 1. Define scope
- Whole system or specific modules?
- Architecture level (system, module, component)?
- Time period (current state or historical trends)?

### 2. Gather data
- Dependency graphs.
- Code metrics (size, complexity, duplication).
- Test coverage.
- Deployment frequency, change failure rate.

### 3. Analyze
- Identify smells and violations.
- Assess coupling and cohesion.
- Evaluate technical debt.
- Compare to architecture principles.

### 4. Report
```markdown
## Architecture Audit Report

### Executive summary
System has moderate architecture debt. Main issues: tight coupling
between UI and database layers, 3 god modules, increasing technical
debt trend.

### Critical findings
1. UI directly accesses database (security + maintainability risk)
2. `core/` module has 15 dependencies (should have <5)
3. Circular dependency between `auth/` and `user/`

### Metrics
- Average coupling: 8.2 (target: <5)
- Modules >500 lines: 7 (target: <3)
- Test coverage: 45% (target: >70%)

### Recommendations
1. Introduce service layer between UI and database (high priority)
2. Break down `core/` module (medium priority)
3. Resolve circular dependencies (medium priority)
4. Increase test coverage (ongoing)
```

### 5. Follow up
- Track recommendation implementation.
- Re-audit quarterly.
- Celebrate improvements.
