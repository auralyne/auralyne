---
name: Coupling Analysis
description: Analyze coupling: afferent/efferent coupling, instability metrics, and identifying problematic dependencies.
version: 1.0.0
author: Auralyne
tags: []
---

# Coupling Analysis

## Purpose
Measure how tightly modules depend on each other — high coupling makes
changes risky and expensive.

## Coupling metrics

### Afferent coupling (Ca)
Number of modules that depend on this module.
- High Ca = many dependents = stable interface needed.
- Changes affect many modules.

### Efferent coupling (Ce)
Number of modules this module depends on.
- High Ce = depends on many = fragile, hard to test.

### Instability (I)
```
I = Ce / (Ca + Ce)
```
- I=0: maximally stable (many depend on it, depends on nothing).
- I=1: maximally unstable (depends on many, nothing depends on it).
- Abstract modules should be stable (low I).
- Concrete modules can be unstable (high I).

## Dependency matrix

```python
# Calculate coupling metrics
def calculate_coupling(modules):
    ca = {}  # Afferent coupling
    ce = {}  # Efferent coupling

    for module in modules:
        ca[module] = 0
        ce[module] = 0

    for module in modules:
        for dep in module.dependencies:
            ce[module] += 1
            ca[dep] += 1

    instability = {
        m: ce[m] / (ca[m] + ce[m]) if (ca[m] + ce[m]) > 0 else 0
        for m in modules
    }

    return ca, ce, instability
```

## Interpreting results

### High afferent coupling (Ca)
- Module is widely used.
- Changes have large impact.
- Needs stable, well-documented interface.
- Consider: is it doing too much?

### High efferent coupling (Ce)
- Module depends on many others.
- Hard to test in isolation.
- Consider: does it need all these dependencies?
- Consider: can dependencies be inverted?

### High instability (I)
- Module is concrete and depends on abstracts.
- This is OK for implementation details.
- Abstract modules should have low instability.

## Reducing coupling

### Dependency inversion
```python
# Bad: high-level depends on low-level
class UserService:
    def __init__(self):
        self.db = MySQLDatabase()  # Direct dependency

# Good: depend on abstraction
class UserService:
    def __init__(self, db: Database):  # Interface dependency
        self.db = db
```

### Interface segregation
```python
# Bad: one interface with many methods
class Repository:
    def find_user(self): ...
    def find_product(self): ...
    def find_order(self): ...

# Good: segregated interfaces
class UserRepository:
    def find_user(self): ...

class ProductRepository:
    def find_product(self): ...
```

### Event-driven communication
```python
# Instead of direct calls, publish events
publisher.publish(UserCreatedEvent(user_id))
# Subscribers handle independently
```

## Coupling anti-patterns

- **Shotgun surgery**: one change → many files.
- **Divergent change**: one module changes for many reasons.
- **Circular dependencies**: A→B→C→A.
- **Pass-through modules**: just forwarding calls.
