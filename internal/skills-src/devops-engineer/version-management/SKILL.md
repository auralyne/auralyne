---
name: Version Management
description: Manage versions and releases: semantic versioning, release trains, rollback strategies, and version compatibility.
version: 1.0.0
author: Auralyne
tags: []
---

# Version Management

## Purpose
Manage software versions systematically — releases, compatibility,
rollback.

## Semantic versioning

```
MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]

1.2.3       → stable release
1.2.3-alpha → pre-release
1.2.3-beta  → beta release
1.2.3-rc.1  → release candidate
1.2.3+build → build metadata
```

### Version bump rules
- **MAJOR**: incompatible API changes (breaking).
- **MINOR**: new features, backward compatible.
- **PATCH**: bug fixes, backward compatible.
- **PRERELEASE**: alpha, beta, rc — not for production.

### Examples
```
0.1.0 → 0.1.1  # Bug fix
0.1.1 → 0.2.0  # New feature
0.2.0 → 1.0.0  # Stable release
1.0.0 → 1.1.0  # New feature (backward compatible)
1.1.0 → 2.0.0  # Breaking change
```

## Release strategies

### Release trains
```
Release 1.0: Jan 2026
Release 1.1: Mar 2026
Release 1.2: May 2026
```

- **Fixed schedule**: predictable releases.
- **Feature freeze**: stop new features before release.
- **Release branch**: stable branch for bug fixes.

### Continuous deployment
```
Every commit to main → automatic deployment to production
```

- **Feature flags**: deploy incomplete features safely.
- **Canary releases**: gradual rollout.
- **Automatic rollback**: revert on error rate spike.

## Rollback strategies

### Application rollback
```bash
# Git revert
git revert HEAD

# Redeploy previous version
deploy.sh --version=1.2.2

# Database rollback (if needed)
migrate down  # Reverse migration
```

### Database rollback
```sql
-- Migration down
ALTER TABLE skills DROP COLUMN new_column;

-- Or restore from backup
pg_restore -d mydb backup.sql
```

## Version compatibility

### API versioning
```python
# URL versioning
@app.route('/api/v1/skills')
def skills_v1():
    pass

@app.route('/api/v2/skills')
def skills_v2():
    pass

# Header versioning
@app.route('/api/skills')
def skills():
    version = request.headers.get('API-Version', 'v1')
    if version == 'v2':
        return skills_v2()
    return skills_v1()
```

### Deprecation policy
```markdown
## Deprecation Timeline
1. Announce: changelog + docs + `Deprecation` header
2. Grace period: 6 months minimum
3. Warning period: last 30 days, `Sunset` header
4. Removal: return 410 Gone with migration guide
```
