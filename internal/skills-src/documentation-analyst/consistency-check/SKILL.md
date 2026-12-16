---
name: Consistency Check
description: Check documentation consistency: terminology, formatting, structure, and cross-references across all docs.
version: 1.0.0
author: Auralyne
tags: []
---

# Consistency Check

## Purpose
Ensure documentation is uniform — inconsistent docs confuse users and
reduce trust.

## Consistency dimensions

### Terminology
```markdown
## Inconsistent terminology found:
- "skill" vs "ability" vs "capability" (pick one: "skill")
- "install" vs "setup" vs "configure" (pick one: "install")
- "catalog" vs "marketplace" vs "store" (pick one: "catalog")
```

### Formatting
```markdown
## Formatting inconsistencies:
- Some code blocks use ```rust, others ```
- Some headers use ##, others ###
- Some lists use -, others *
- Inconsistent indentation
```

### Structure
```markdown
## Structural inconsistencies:
- README has Quick Start, others don't
- Some docs have TOC, others don't
- Section order varies across similar docs
```

### Cross-references
```markdown
## Broken references:
- docs/api.md links to ../old-api.md (doesn't exist)
- README references v1.0, but current is v2.0
- Internal links use different path formats
```

## Consistency tools

### Markdown linters
```bash
# markdownlint
npm install -g markdownlint-cli
markdownlint docs/

# prettier for formatting
npx prettier --check docs/**/*.md
```

### Custom checks
```python
# Check terminology consistency
import re
from pathlib import Path

terms = {
    'skill': ['ability', 'capability'],
    'install': ['setup', 'configure'],
}

for doc in Path('docs').rglob('*.md'):
    content = doc.read_text()
    for preferred, alternatives in terms.items():
        for alt in alternatives:
            if re.search(rf'{alt}', content, re.I):
                print(f"{doc}: found '{alt}' (prefer '{preferred}')")
```

## Consistency maintenance

- **Style guide**: document preferred terms, formatting rules.
- **Automated checks**: CI linting for docs.
- **Review process**: docs PRs checked for consistency.
- **Regular audits**: quarterly consistency reviews.
