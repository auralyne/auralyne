---
name: Acceptance Criteria
description: Define acceptance criteria: testable conditions, edge cases, and verification methods for requirements.
version: 1.0.0
author: Auralyne
tags: []
---

# Acceptance Criteria

## Purpose
Define how to verify requirements are met — testable conditions for
"done."

## Acceptance criteria format

### Given-When-Then (Gherkin)
```markdown
## AC for FR-1: Skill installation

**Scenario**: Successful installation
Given a valid skill archive in the catalog
When the user clicks "Install"
Then the skill is downloaded, verified, and installed
And the skill appears in the skills list
And a success message is displayed

**Scenario**: Installation failure
Given a corrupted skill archive
When the user clicks "Install"
Then an error message is displayed
And no partial installation occurs
And the user can retry
```

### Checklist format
```markdown
## AC for FR-1: Skill installation

- [ ] Given valid archive, when installed, skill appears in list
- [ ] Given corrupted archive, when install attempted, error shown
- [ ] Given archive with path traversal, when install attempted, rejected
- [ ] Given valid archive, when installed, checksum verified first
- [ ] Given network failure, when install attempted, retry option available
- [ ] Given skill already installed, when install attempted, update prompt shown
```

## Writing good acceptance criteria

### Characteristics
- **Testable**: can verify if met.
- **Unambiguous**: clear expected outcome.
- **Complete**: covers happy path and edge cases.
- **Independent**: each criterion can be tested separately.

### Cover edge cases
```markdown
## Edge cases for skill installation
- Empty archive
- Archive with only directories
- Archive with duplicate files
- Archive exceeding size limit
- Archive with unsupported file types
- Concurrent installations
- Installation during app shutdown
```

### Include non-functional criteria
```markdown
## Performance criteria
- Installation completes in <30 seconds for skills <10MB
- UI remains responsive during installation
- Memory usage stays under 100MB during installation
```

## Verification methods

### Manual testing
- Follow acceptance criteria steps.
- Verify expected outcomes.
- Document results.

### Automated testing
```rust
#[test]
fn test_skill_installation() {
    // Given
    let catalog = setup_test_catalog();
    let skill = catalog.get_skill("test-skill");

    // When
    let result = install_skill(skill);

    // Then
    assert!(result.is_ok());
    assert!(skill_exists("test-skill"));
}
```

### User acceptance testing (UAT)
- Real users test against criteria.
- Feedback incorporated.
- Sign-off obtained.

## Anti-patterns

- Vague criteria ("works correctly").
- Missing edge cases.
- Criteria that can't be tested.
- No verification method specified.
- Criteria written after implementation.
