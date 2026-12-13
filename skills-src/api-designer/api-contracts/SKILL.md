---
name: API Contracts
description: Define request/response schemas, validation rules, error formats and versioning policies.
version: 1.0.0
author: Auralyne
tags: []
---

# API Contracts

## Purpose
Contracts are promises — they define exactly what clients can send and expect
back. A contract is a testable artifact, not documentation.

## Contract components

### Request schema
```json
{
  "type": "object",
  "required": ["name", "description"],
  "properties": {
    "name": { "type": "string", "minLength": 1, "maxLength": 100 },
    "description": { "type": "string", "maxLength": 2000 },
    "tags": { "type": "array", "items": { "type": "string" }, "maxItems": 20 }
  },
  "additionalProperties": false
}
```

### Response schema
```json
{
  "type": "object",
  "required": ["id", "name", "version"],
  "properties": {
    "id": { "type": "string" },
    "name": { "type": "string" },
    "version": { "type": "string", "pattern": "^\d+\.\d+\.\d+$" },
    "created_at": { "type": "string", "format": "date-time" }
  }
}
```

### Error contract
```json
{
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Human-readable explanation",
    "details": { "field": "name", "reason": "required" }
  }
}
```

## Validation rules

- **Server-side always**: never trust client validation alone.
- **Strict by default**: reject unknown fields (`additionalProperties: false`)
  unless forward compatibility requires otherwise.
- **Clear errors**: point to the exact field and reason.

## Versioning contract

```markdown
## Versioning Policy
- Current version: v2
- Backward compatible: additive changes only (new fields, endpoints)
- Breaking changes: new major version (/v3)
- Deprecation: 6-month notice before removal
- Sunset header: `Sunset: Sat, 01 Jan 2028 00:00:00 GMT`
```

## Contract testing

- **Consumer-driven contracts**: consumers define expectations, providers
  verify they still meet them.
- **Schema validation**: validate every response against the schema in tests.
- **Backward compat tests**: old client payloads still work after changes.
