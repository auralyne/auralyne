---
name: Documentation Maintenance
description: Plan documentation maintenance: update schedules, ownership, versioning, and deprecation strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Documentation Maintenance

## Purpose
Keep documentation current — stale docs are worse than no docs.

## Maintenance challenges

### Why docs become stale
- Code changes without doc updates.
- Features deprecated but docs remain.
- Examples break as dependencies update.
- No clear ownership.

### Maintenance strategies

#### 1. Update with code
```markdown
## PR checklist
- [ ] Code changes complete
- [ ] Tests passing
- [ ] Documentation updated (if applicable)
- [ ] Changelog entry added
```

Docs updated in same PR as code — can't forget.

#### 2. Regular reviews
```markdown
## Documentation review schedule
- Monthly: check for broken links, outdated versions
- Quarterly: full audit, update priorities
- Annually: major revision, archive old docs
```

#### 3. Ownership
```markdown
## Documentation ownership
- README.md: @tech-lead
- docs/api.md: @backend-team
- docs/guide.md: @docs-team
- CONTRIBUTING.md: @community-team
```

Each doc has owner responsible for updates.

#### 4. Versioning
```markdown
## Documentation versioning
- Versioned docs for major releases (docs/v1/, docs/v2/)
- "latest" always points to current version
- Deprecated docs marked clearly with warnings
- Migration guides for version upgrades
```

## Deprecation process

```markdown
## Deprecating documentation

1. **Announce**: add deprecation notice to doc
2. **Redirect**: update links to point to new doc
3. **Grace period**: keep old doc for 3-6 months
4. **Remove**: archive or delete old doc
```

## Maintenance metrics

- **Freshness**: % of docs updated in last 90 days.
- **Accuracy**: % of code examples that work.
- **Coverage**: % of features documented.
- **Usage**: which docs are actually read (analytics).

## Automation

- **Link checking**: CI checks for broken links.
- **Code example testing**: run examples in CI.
- **API doc generation**: auto-generate from code comments.
- **Changelog generation**: auto-generate from commits.
