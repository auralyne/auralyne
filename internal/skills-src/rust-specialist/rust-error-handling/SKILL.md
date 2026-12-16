---
name: Rust Error Handling
description: Idiomatic Rust error handling: Result, Option, custom errors, anyhow/thiserror, and error propagation.
version: 1.0.0
author: Auralyne
tags: []
---

# Rust Error Handling

## Purpose
Handle errors explicitly and idiomatically — Rust makes error handling a
first-class concern.

## Result<T, E>

```rust
// Fallible function
fn parse_version(s: &str) -> Result<Version, ParseError> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return Err(ParseError::InvalidFormat(s.to_string()));
    }
    Ok(Version {
        major: parts[0].parse()?,
        minor: parts[1].parse()?,
        patch: parts[2].parse()?,
    })
}
```

## Option<T>

```rust
// May or may not exist
fn find_skill(id: &str) -> Option<Skill> {
    SKILLS.iter().find(|s| s.id == id).cloned()
}

// Usage
match find_skill("code-reviewer") {
    Some(skill) => println!("Found: {}", skill.name),
    None => println!("Not found"),
}

// Or with ?
fn process_skill(id: &str) -> Option<()> {
    let skill = find_skill(id)?;  // early return None
    // ...
    Some(())
}
```

## The `?` operator

```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // Option -> Result via From
    validate_skill(&skill)?;          // Result -> early return
    download_skill(&skill).await?;    // Result -> early return
    Ok(())
}
```

## Custom error types (thiserror)

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SkillError {
    #[error("Skill '{0}' not found")]
    NotFound(String),

    #[error("Invalid version format: {0}")]
    InvalidVersion(String),

    #[error("Network error: {0}")]
    NetworkError(#[from] reqwest::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Database error: {0}")]
    DatabaseError(#[from] rusqlite::Error),
}
```

## anyhow for application errors

```rust
use anyhow::{Result, Context};

fn install_skill(id: &str) -> Result<()> {
    let skill = find_skill(id)
        .context(format!("Skill '{}' not found", id))?;

    download_skill(&skill)
        .await
        .context("Failed to download skill")?;

    Ok(())
}
```

## Error handling patterns

### Early returns
```rust
// Good: fail fast
fn process(data: &Data) -> Result<()> {
    validate(data)?;
    transform(data)?;
    save(data)?;
    Ok(())
}

// Bad: nested error handling
fn process(data: &Data) -> Result<()> {
    if let Err(e) = validate(data) {
        return Err(e);
    }
    if let Err(e) = transform(data) {
        return Err(e);
    }
    // ...
}
```

### Error conversion
```rust
// Implement From for automatic conversion
impl From<ParseError> for SkillError {
    fn from(e: ParseError) -> Self {
        SkillError::InvalidVersion(e.to_string())
    }
}

// Now ? works automatically
fn parse_and_install(s: &str) -> Result<()> {
    let version = parse_version(s)?;  // ParseError -> SkillError
    install(version)?;
    Ok(())
}
```

## Anti-patterns

- **`.unwrap()` everywhere**: panics on error — use `?` or handle explicitly.
- **Ignoring errors**: `let _ = fallible();` hides bugs.
- **Box<dyn Error>**: loses type information — use custom error enums.
- **Panic for expected errors**: panics are for bugs, not user errors.
