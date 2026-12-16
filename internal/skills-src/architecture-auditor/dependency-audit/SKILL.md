---
name: Dependency Audit
description: Audit dependencies: external packages, internal modules, version compatibility, and security vulnerabilities.
version: 1.0.0
author: Auralyne
tags: []
---

# Dependency Audit

## Purpose
Understand and manage dependencies — they're both assets and liabilities.

## Dependency types

### External dependencies
- Third-party libraries (npm, cargo, pip).
- Frameworks and tools.
- APIs and services.

### Internal dependencies
- Modules within codebase.
- Services in microservices.
- Shared libraries.

## External dependency audit

### Inventory
```bash
# List all dependencies
npm list --depth=0          # JavaScript
cargo tree                  # Rust
pip list                    # Python
```

### Analysis
For each dependency:
- **Purpose**: why is it needed?
- **Maturity**: actively maintained? Community size?
- **Security**: known vulnerabilities?
- **License**: compatible with project?
- **Alternatives**: lighter/better options?

### Security scanning
```bash
# npm	npm audit

# Rust
cargo audit

# Python
pip-audit
safety check

# General
snyk test
```

### Update strategy
```markdown
## Dependency update policy
- Patch updates: automatic (weekly)
- Minor updates: monthly review
- Major updates: quarterly evaluation
- Security updates: immediate
```

## Internal dependency audit

### Dependency graph
```python
# Build dependency graph
import networkx as nx

G = nx.DiGraph()
for module in modules:
    G.add_node(module['name'])
    for dep in module['dependencies']:
        G.add_edge(module['name'], dep)

# Find cycles
cycles = list(nx.simple_cycles(G))
print(f"Circular dependencies: {len(cycles)}")

# Find highly coupled modules
coupling = dict(G.degree())
sorted_coupling = sorted(coupling.items(), key=lambda x: -x[1])
print("Most coupled modules:", sorted_coupling[:10])
```

### Dependency rules
```markdown
## Dependency rules
- `ui/` may depend on `services/` but NOT `database/`
- `core/` may depend on nothing (pure logic)
- `plugins/` may depend on `core/` but NOT `ui/`
- No circular dependencies allowed
```

## Common issues

- **Unused dependencies**: installed but never imported.
- **Outdated dependencies**: security vulnerabilities, missing features.
- **Version conflicts**: multiple versions of same package.
- **Circular dependencies**: A→B→C→A.
- **Over-dependence**: too many dependencies for simple tasks.

## Recommendations

- Remove unused dependencies.
- Update security-vulnerable packages.
- Consolidate duplicate functionality.
- Document dependency choices (why this package?).
- Set up automated dependency scanning.
