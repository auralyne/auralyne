---
name: Release Management
description: Manage releases: versioning, tagging, changelogs, release notes, and deployment coordination.
version: 1.0.0
author: Auralyne
tags: []
---

# Release Management

## Purpose
Ship software reliably — versioned, documented, and reversible.

## Semantic versioning

```
MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]

1.2.3       → stable release
1.2.3-alpha → pre-release
1.2.3+build → build metadata
```

Rules:
- **MAJOR**: incompatible API changes.
- **MINOR**: new features, backward compatible.
- **PATCH**: bug fixes, backward compatible.
- **PRERELEASE**: alpha, beta, rc — not for production.

## Release checklist

### Pre-release
- [ ] Version bumped in ALL files (Cargo.toml, package.json, etc.).
- [ ] CHANGELOG.md updated with user-facing changes.
- [ ] Tests passing (unit + integration).
- [ ] Documentation updated.
- [ ] No secrets/keys in code.

### Tagging
```bash
# Annotated tag (recommended)
git tag -a v1.2.3 -m "Release v1.2.3"

# Push tag
git push origin v1.2.3
```

### Release notes template
```markdown
## v1.2.3 — 2026-12-13

### Added
- Skills catalog with GitHub release sync
- MCP connector management UI

### Fixed
- Path traversal vulnerability in zip import
- Memory leak in download manager

### Changed
- Updated dependencies for security patches

### Known issues
- macOS update path not yet implemented
```

## Release channels

| Channel | Tag pattern | Audience |
|---------|-------------|----------|
| Stable | `v1.2.3` | Production users |
| Beta | `v1.3.0-beta.1` | Early adopters |
| Nightly | `nightly-2026-12-13` | Developers |
| Hotfix | `v1.2.4` | Critical fixes only |

## Hotfix workflow

```bash
# From main (production)
git checkout main
git checkout -b hotfix/critical-bug

# Fix and commit
git commit -m "fix: critical security vulnerability"

# Merge back
git checkout main
git merge --no-ff hotfix/critical-bug

# Tag and release
git tag -a v1.2.4 -m "Hotfix v1.2.4"
git push origin main --tags
```

## Rollback plan

- **Git revert**: `git revert <commit>` creates inverse commit.
- **Tag-based**: redeploy previous tag.
- **Database**: migrations should be reversible or backward-compatible.
- **Feature flags**: disable broken features without redeploy.
