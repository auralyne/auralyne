---
name: REST Design
description: Design RESTful resources, endpoints, HTTP methods, status codes and representations.
version: 1.0.0
author: Auralyne
tags: []
---

# REST Design

## Purpose
Model APIs as resources with standard HTTP semantics — predictable, cacheable,
and self-describing.

## Resource modeling rules

### Identify resources
- Resources are NAMES — things, not actions: `skills`, `users`, `catalogs`.
- Every resource has a unique URI: `/skills/code-reviewer`.
- Collections vs. items: `/skills` (collection) vs `/skills/{id}` (item).

### HTTP methods as verbs
| Method | Semantics | Idempotent | Safe |
|--------|-----------|------------|------|
| GET | Read | Yes | Yes |
| POST | Create | No | No |
| PUT | Replace | Yes | No |
| PATCH | Partial update | No* | No |
| DELETE | Remove | Yes | No |

*PATCH can be idempotent with proper design (JSON Patch RFC 6902).

### Status codes
- **2xx Success**: 200 OK, 201 Created, 204 No Content.
- **3xx Redirect**: 301 permanent, 302 temporary, 304 Not Modified.
- **4xx Client error**: 400 Bad Request, 401 Unauthorized, 403 Forbidden,
  404 Not Found, 409 Conflict, 422 Unprocessable, 429 Too Many Requests.
- **5xx Server error**: 500 Internal, 502 Bad Gateway, 503 Unavailable,
  504 Gateway Timeout.

### Representations
- JSON is the default; support `Content-Type` negotiation if needed.
- Consistent field naming: `snake_case` or `camelCase` — pick one globally.
- Timestamps: ISO 8601 UTC (`2026-12-13T10:00:00Z`).
- IDs: opaque strings, not sequential integers (prevents enumeration).

## Common REST anti-patterns

- **Verbs in URLs**: `/skills/install` → use `POST /skills/{id}/install` or
  better, `POST /installs` with body.
- **RPC-over-REST**: `/api/doEverything` — REST is about resources, not
  functions.
- **Ignoring status codes**: returning 200 for errors "because it's easier".
- **Inconsistent pluralization**: `/skill` for list, `/skills/{id}` for item.
- **Deep nesting**: `/orgs/{id}/teams/{id}/members/{id}/skills/{id}` — flatten
  with query params or separate endpoints.
