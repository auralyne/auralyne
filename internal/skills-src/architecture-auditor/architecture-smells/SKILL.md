---
name: Architecture Smells
description: Detect architecture smells: god objects, shotgun surgery, divergent change, feature envy, and dead code.
version: 1.0.0
author: Auralyne
tags: []
---

# Architecture Smells

## Purpose
Identify structural problems — smells indicate deeper issues.

## Common architecture smells

### God object/module
**Signal**: One module does everything.
```python
# Bad: god module
class AppManager:
    def handle_user_auth(self): ...
    def process_payment(self): ...
    def send_email(self): ...
    def generate_report(self): ...
    def manage_files(self): ...
    # ... 50 more methods
```

**Fix**: Split by responsibility.

### Shotgun surgery
**Signal**: One change requires editing many files.
```markdown
## Adding a new skill type requires:
- Update skills.py
- Update catalog.py
- Update database.py
- Update api.py
- Update ui.py
- Update tests.py
(6 files for one change — bad cohesion)
```

**Fix**: Cluster related functionality.

### Divergent change
**Signal**: One module changes for many unrelated reasons.
```python
# Bad: module changes for auth AND payments AND reports
class Utils:
    def validate_email(self): ...  # Auth concern
    def calculate_tax(self): ...   # Payment concern
    def format_date(self): ...     # Report concern
```

**Fix**: Split by reason to change.

### Feature envy
**Signal**: Module uses another module's data more than its own.
```python
# Bad: OrderProcessor envies Order data
class OrderProcessor:
    def process(self, order):
        # Accesses order.customer.name, order.items, order.total
        # Should be method on Order or Customer
        return order.total * order.customer.discount
```

**Fix**: Move method to the envied class.

### Dead code
**Signal**: Unused modules, functions, files.
```bash
# Find unused code
vulture *.py          # Python
deadcode *.js         # JavaScript
cargo-udeps           # Rust
```

**Fix**: Delete dead code (git remembers).

### Circular dependencies
**Signal**: A→B→C→A.
```python
# auth.py imports user.py
# user.py imports auth.py
# Circular dependency!
```

**Fix**: Introduce interface or event.

## Detection tools

- **Dependency analysis**: madge, dependency-cruiser.
- **Code metrics**: cloc, scc, lizard.
- **Dead code**: vulture, knip, cargo-udeps.
- **Complexity**: radon, eslint complexity.
