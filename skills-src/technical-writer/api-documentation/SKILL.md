---
name: API Documentation
description: Document APIs thoroughly: endpoints, parameters, responses, errors, authentication and examples.
version: 1.0.0
author: Auralyne
tags: []
---

# API Documentation

## Purpose
Enable developers to integrate with your API without reading source code —
the docs ARE the interface.

## Essential sections

### Overview
- What the API does, one paragraph.
- Base URL, authentication method.
- API version and stability guarantees.

### Authentication
```markdown
## Authentication

All requests require an API key in the `Authorization` header:

```
Authorization: Bearer YOUR_API_KEY
```

Get your key from Settings → API Keys.
```

### Endpoints
For each endpoint:

```markdown
### `GET /skills`

List all skills in the catalog.

**Query parameters:**
| Name | Type | Required | Description |
|------|------|----------|-------------|
| `category` | string | No | Filter by category |
| `tag` | string | No | Filter by tag |
| `limit` | integer | No | Max results (default: 50) |
| `offset` | integer | No | Pagination offset |

**Response:** `200 OK`
```json
{
  "data": [
    {
      "id": "code-reviewer",
      "name": "Code Reviewer",
      "version": "1.0.0",
      "description": "Reviews code for quality..."
    }
  ],
  "pagination": {
    "total": 50,
 "limit": 50,
    "offset": 0
  }
}
```

**Errors:**
- `401 Unauthorized`: missing or invalid API key.
- `429 Too Many Requests`: rate limit exceeded.
```

### Error reference
```markdown
## Error Codes

| Code | HTTP Status | Description |
|------|-------------|-------------|
| `INVALID_API_KEY` | 401 | API key is missing or invalid |
| `RATE_LIMITED` | 429 | Too many requests, retry after X seconds |
| `VALIDATION_FAILED` | 400 | Request body failed validation |
| `NOT_FOUND` | 404 | Resource doesn't exist |
```

### Examples
- **cURL**: command-line examples.
- **JavaScript**: fetch/axios examples.
- **Python**: requests examples.
- **Rust**: reqwest examples.

## Keeping docs current

- **OpenAPI spec**: generate docs from spec, not manually.
- **Doc tests**: examples that run as tests.
- **Deprecation notices**: mark old endpoints clearly.
- **Changelog**: document API changes.
