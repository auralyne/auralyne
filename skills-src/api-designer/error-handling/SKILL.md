---
name: Error Handling
description: Design consistent, informative error responses with proper HTTP status codes and machine-readable codes.
version: 1.0.0
author: Auralyne
tags: []
---

# Error Handling (API Design)

## Purpose
Errors are part of the API contract — design them as carefully as success
responses.

## Error response structure

```json
{
  "error": {
    "code": "SKILL_NOT_FOUND",
    "message": "Skill 'foo' does not exist",
    "details": {
      "requested_id": "foo",
      "suggestion": "Did you mean 'food'?
    },
    "request_id": "req_abc123"
  }
}
```

## Error code taxonomy

| Category | Codes | HTTP Status |
|----------|-------|-------------|
| Validation | `VALIDATION_FAILED`, `MISSING_FIELD`, `INVALID_FORMAT` | 400/422 |
| Auth | `UNAUTHENTICATED`, `INVALID_TOKEN`, `TOKEN_EXPIRED` | 401 |
| AuthZ | `FORBIDDEN`, `INSUFFICIENT_SCOPE` | 403 |
| Not found | `NOT_FOUND`, `RESOURCE_GONE` | 404/410 |
| Conflict | `ALREADY_EXISTS`, `VERSION_CONFLICT`, `STATE_INVALID` | 409 |
| Rate limit | `RATE_LIMITED`, `QUOTA_EXCEEDED` | 429 |
| Server | `INTERNAL_ERROR`, `SERVICE_UNAVAILABLE`, `TIMEOUT` | 500/503/504 |

## Design rules

- **Machine-readable `code`**: clients switch on this, not `message`.
- **Human-readable `message`**: for developers debugging, not end users.
- **`details`**: structured info — which field, what constraint, what value.
- **`request_id`**: for correlating with server logs — critical for support.
- **No internals**: never expose stack traces, SQL, file paths in production.

## Error handling patterns

### Validation errors — be specific
```json
{
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Request validation failed",
    "details": {
      "errors": [
        { "field": "name", "reason": "required" },
        { "field": "tags", "reason": "maxItems exceeded", "max": 20 }
      ]
    }
  }
}
```

### Partial success — be explicit
```json
{
  "data": { "imported": 8, "failed": 2 },
  "errors": [
    { "file": "bad.zip", "code": "INVALID_FORMAT", "message": "..." }
  ]
}
```

### Idempotency for retries
- `Idempotency-Key` header for POST/PUT — safe retries.
- Return same result for same key within 24h.

## Anti-patterns

- **200 with error body**: breaks HTTP semantics, clients can't detect errors.
- **Generic 500 for everything**: useless for debugging, scary for users.
- **Inconsistent error shapes**: different endpoints return different formats.
- **Leaking internals**: stack traces help attackers, confuse users.
