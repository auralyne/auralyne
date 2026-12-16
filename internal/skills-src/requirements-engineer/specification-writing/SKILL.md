---
name: Specification Writing
description: Write technical specifications: structure, clarity, completeness, and maintaining consistency across spec documents.
version: 1.0.0
author: Auralyne
tags: []
---

# Specification Writing

## Purpose
Write clear, complete specifications — the blueprint for implementation.

## Specification structure

```markdown
# System Specification: Skills Catalog

## 1. Overview
Brief description of what this system does and why.

## 2. Scope
What is included and excluded.

## 3. Definitions
Key terms and acronyms used in this spec.

## 4. Requirements
### 4.1 Functional Requirements
- FR-1: ...
- FR-2: ...

### 4.2 Non-Functional Requirements
- NFR-1: Performance
- NFR-2: Reliability
- NFR-3: Security

## 5. Constraints
Technical, business, and regulatory constraints.

## 6. Acceptance Criteria
How to verify requirements are met.

## 7. Dependencies
External systems, libraries, services required.

## 8. Assumptions
What we're assuming to be true.
```

## Writing principles

### Clarity
- Use simple, unambiguous language.
- Define technical terms.
- Use consistent terminology.
- Avoid jargon without definition.

### Completeness
- Cover all aspects (functional, non-functional, constraints).
- Include edge cases.
- Specify error handling.
- Define success criteria.

### Testability
- Each requirement should be verifiable.
- Acceptance criteria should be measurable.
- Avoid vague terms ("fast", "user-friendly").

### Consistency
- Same format for all requirements.
- Consistent terminology throughout.
- Clear cross-references.

## Specification example

```markdown
## FR-3: Skill installation

**Statement**: The system shall install skills from the catalog with
SHA-256 verification before extraction.

**Priority**: Must
**Source**: Security requirement

**Acceptance criteria**:
- [ ] Given valid skill archive, when installed, skill appears in list
- [ ] Given corrupted archive, when install attempted, error shown and
      no partial installation
- [ ] Given archive with path traversal, when install attempted, rejected
- [ ] Given valid archive, when installed, checksum verified first
```

## Specification maintenance

- Version specifications (v1.0, v1.1, v2.0).
- Track changes (what changed, why, when).
- Maintain traceability (requirement → design → code → test).
- Review regularly for accuracy.

## Anti-patterns

- Vague, untestable requirements.
- Missing non-functional requirements.
- Inconsistent terminology.
- No acceptance criteria.
- Specifications written once, never updated.
