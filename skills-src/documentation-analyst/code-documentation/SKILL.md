---
name: Code Documentation
description: Document code effectively: docstrings, comments, README files, and inline documentation.
version: 1.0.0
author: Auralyne
tags: []
---

# Code Documentation

## Purpose
Document code so others (and future you) can understand it.

## Documentation levels

### Module-level documentation
```python
'''
Skills Catalog Module

This module handles fetching and caching the skills catalog from
GitHub releases. It provides functions for syncing, listing, and
installing skills.

Key components:
- SkillsCatalog: main catalog manager
- CatalogSkillEntry: skill metadata
- sync(): fetch latest catalog
'''
```

### Function documentation
```python
'''
Fetch the skills catalog from GitHub releases.

Args:
    repo: GitHub repository (owner/name)
    prefix: Release tag prefix (e.g., "skills-")
    cache_dir: Directory for caching catalog data

Returns:
    CatalogStatus with version, count, and last sync time

Raises:
    NetworkError: if GitHub API is unreachable
    ParseError: if catalog format is invalid

Example:
    >>> status = await skills_catalog_sync("auralyne/auralyne", "skills-")
    >>> print(status.version)
'''
async def skills_catalog_sync(repo: str, prefix: str) -> CatalogStatus:
    # Implementation
```

### Inline comments
```python
# Good: explains WHY
def calculate_checksum(data: bytes) -> str:
    # SHA-256 required by catalog spec for security verification
    return hashlib.sha256(data).hexdigest()

# Bad: explains WHAT (redundant)
def add(a, b):
    # Add a and b
    return a + b
```

## Documentation principles

- **Write for the reader**: what do they need to know?
- **Be concise**: don't repeat what code says.
- **Be accurate**: update docs when code changes.
- **Be consistent**: follow project style guide.

## Common documentation formats

### Google style (Python)
```python
def function(param1: str, param2: int = 0) -> bool:
    '''Short description.

    Args:
        param1: Description of param1.
        param2: Description of param2 (default: 0).

    Returns:
        Description of return value.

    Raises:
        ValueError: If param1 is invalid.
    '''
```

### Rust doc comments
```rust
/// Short description.
///
/// # Arguments
/// * `param` - Description
///
/// # Returns
/// Result with description
///
/// # Examples
/// ```
/// let result = function(param);
/// ```
pub fn function(param: &str) -> Result<()> {
    // Implementation
}
```

### JSDoc (JavaScript/TypeScript)
```javascript
/**
 * Short description.
 * @param {string} param1 - Description
 * @param {number} [param2=0] - Description (optional)
 * @returns {boolean} Description
 * @throws {Error} When error occurs
 */
function function(param1, param2 = 0) {
    // Implementation
}
```
