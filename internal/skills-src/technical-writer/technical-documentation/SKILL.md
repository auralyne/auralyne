---
name: Technical Documentation
description: Write architecture docs, system overviews, and technical guides for developers and maintainers.
version: 1.0.0
author: Auralyne
tags: []
---

# Technical Documentation

## Purpose
Document how the system works — for developers who need to understand,
maintain, or extend it.

## Documentation types

### Architecture documentation
- **System overview**: high-level diagram, components, responsibilities.
- **Module docs**: purpose, public API, dependencies, key algorithms.
- **Data flow**: how data moves through the system.
- **Decision records**: ADRs explaining why choices were made.

### API documentation
- **Endpoint reference**: parameters, returns, errors, examples.
- **Authentication**: how to authenticate, token management.
- **Rate limits**: quotas, throttling behavior.
- **SDK guides**: language-specific examples.

### Operational documentation
- **Deployment guide**: how to deploy, configure, scale.
- **Runbook**: common operations, troubleshooting, incident response.
- **Monitoring**: what to watch, alert thresholds, dashboards.

## Writing effective docs

### Structure
```markdown
# Component Name

## Purpose
One paragraph: what this does and why it exists.

## Public API
- `function_name(params)` — what it does, returns, throws.

## Dependencies
- Depends on: X, Y
- Depended on by: Z

## Key algorithms
Brief explanation of non-obvious logic.

## Examples
```code
// copy-pasteable example
```

## Testing
How to test this component.
```

### Clarity techniques
- **Diagrams**: architecture diagrams, sequence diagrams, flowcharts.
- **Tables**: for comparisons, parameters, error codes.
- **Code blocks**: for anything technical.
- **Callouts**: warnings, notes, tips (use sparingly).

### Keeping docs accurate
- **Code comments link to docs**: `// See docs/architecture.md#skills`.
- **Doc tests**: examples that run as tests.
- **CI checks**: verify code examples still compile/run.
- **Review with code**: docs changes in same PR as code changes.
