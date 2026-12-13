---
name: API Versioning
description: Plan for API evolution: versioning strategies, deprecation policies, and backward compatibility guarantees.
version: 1.0.0
author: Auralyne
tags: []
---

# API Versioning

## Purpose
APIs evolve — versioning lets you change them without breaking existing
clients. It's a contract about change management.

## Versioning strategies

### URL path (recommended for public APIs)
```
GET /v1/skills
GET /v2/skills
```
- Pros: explicit, cacheable, easy to route.
- Cons: URL clutter, multiple versions to maintain.

### Header-based
```
GET /skills
Accept: application/vnd.api+json; version=2
```
- Pros: clean URLs.
- Cons: hidden, harder to debug, proxies may strip headers.

### Query parameter
```
GET /skills?v=2
```
- Pros: simple.
- Cons: easy to forget, inconsistent caching.

### Date-based (for content APIs)
```
GET /skills
Accept: application/json; version=2026-12-13
```
- Pros: precise, no version numbers.
- Cons: complex to implement, hard to reason about.

## Deprecation policy

```markdown
## Deprecation Timeline
1. Announce: changelog + `Deprecation` header + docs update
2. Grace period: 6 months minimum (12 for major versions)
3. Warning period: last 30 days, `Sunset` header with date
4. Removal: return 410 Gone with migration guide link
```

## Backward compatibility rules

### Safe changes (no version bump)
- Adding new fields to responses.
- Adding new endpoints.
- Adding new optional request parameters.
- Adding new enum values (if clients handle unknown values gracefully).
- Relaxing validation (accepting more inputs).

### Breaking changes (require version bump)
- Removing or renaming fields.
- Changing field types.
- Changing semantics of existing fields.
- Removing endpoints.
- Making optional fields required.
- Changing error codes.

## Migration guide template

```markdown
## Migrating from v1 to v2

### Breaking changes
- `GET /skills` now returns `items` array instead of bare array.
- `version` field renamed to `api_version`.

### Migration steps
1. Update response parsing: `data.items` instead of `data`.
2. Rename `version` → `api_version` in your models.
3. Test with v2 endpoint in staging.

### Sunset date
v1 will be removed on 2027-06-30. Migrate before then.
```
