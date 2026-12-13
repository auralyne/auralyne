---
name: Documentation Audit
description: Audit documentation quality: completeness, accuracy, consistency, and identifying missing or outdated content.
version: 1.0.0
author: Auralyne
tags: []
---

# Documentation Audit

## Purpose
Systematically evaluate documentation quality — find problems before
users do.

## Audit checklist

### Completeness
- [ ] All public APIs documented?
- [ ] All features have user guides?
- [ ] Installation instructions complete?
- [ ] Troubleshooting section exists?
- [ ] Examples for common use cases?

### Accuracy
- [ ] Code examples still work?
- [ ] API references match implementation?
- [ ] Version numbers current?
- [ ] Screenshots up to date?
- [ ] Links working?

### Clarity
- [ ] Language understandable?
- [ ] Jargon defined?
- [ ] Steps sequential and clear?
- [ ] Prerequisites stated?
- [ ] Expected outcomes shown?

### Consistency
- [ ] Terminology consistent?
- [ ] Formatting consistent?
- [ ] Structure consistent?
- [ ] Tone consistent?

### Currency
- [ ] Last updated recently?
- [ ] Matches current version?
- [ ] No deprecated content?
- [ ] Changelog maintained?

## Audit process

### 1. Inventory
List all documentation:
```markdown
## Documentation inventory
- README.md (updated 2026-01)
- docs/api.md (updated 2025-12)
- docs/guide.md (updated 2025-10) ⚠️ outdated
- docs/architecture.md (updated 2026-01)
```

### 2. Sample and test
Pick representative samples:
- Test 5 code examples — do they run?
- Check 10 API endpoints — documented correctly?
- Follow 3 installation guides — work as written?

### 3. Categorize issues
```markdown
## Issues found
- **Critical**: API docs show wrong endpoint (users will fail)
- **High**: Installation guide missing prerequisite
- **Medium**: Terminology inconsistent ("skill" vs "ability")
- **Low**: Typo in README
```

### 4. Prioritize fixes
- Critical/high: fix immediately.
- Medium: schedule for next sprint.
- Low: batch fix during cleanup.

### 5. Track improvements
- Audit score over time.
- Issue resolution rate.
- User feedback on docs.
