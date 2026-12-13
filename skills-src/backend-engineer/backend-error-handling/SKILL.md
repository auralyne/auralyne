---
name: Backend Error Handling
description: Design robust error handling: error types, propagation, logging, retries, and graceful degradation.
version: 1.0.0
author: Auralyne
tags: []
---

# Backend Error Handling

## Purpose
Handle failures gracefully — errors are normal, panics are bugs.

## Error taxonomy

### Expected errors (domain)
```rust
pub enum SkillError {
    NotFound(String),           // User asked for non-existent skill
    AlreadyInstalled(String),   // Skill already installed
    InvalidVersion(String),     // Bad version format
    ValidationFailed(String),   // Input validation failed
}
```

### Unexpected errors (infrastructure)
```rust
pub enum InfraError {
    DatabaseError(#[from] rusqlite::Error),
    NetworkError(#[from] reqwest::Error),
    IoError(#[from] std::io::Error),
    Timeout,
}
```

### Fatal errors (bugs)
```rust
// Panics — should NEVER happen in production
panic!("Invariant violated: skill_id is empty");
```

## Error propagation

### Rust `?` operator
```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // propagates NotFound
    validate_skill(&skill)?;          // propagates ValidationFailed
    download_skill(&skill)?;          // propagates NetworkError
    save_skill(&skill)?;              // propagates IoError
    Ok(())
}
```

### Error context
```rust
// Add context to errors
fn install_skill(id: &str) -> Result<(), SkillError> {
    download_skill(id)
        .await
        .context(format!("Failed to download skill {}", id))?;
    Ok(())
}
```

## Logging strategy

### Log levels
- **ERROR**: something failed, needs attention.
- **WARN**: unusual but handled (retry succeeded, deprecated API used).
- **INFO**: normal operations (request received, skill installed).
- **DEBUG**: detailed debugging info (variables, intermediate states).
- **TRACE**: very verbose, function-level tracing.

### Structured logging
```rust
// Bad: unstructured
println!("User {} installed skill {}", user_id, skill_id);

// Good: structured JSON
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    version = %version,
    "skill installed"
);
// Output: {"user_id":"123","skill_id":"code-reviewer","version":"1.0.0","message":"skill installed"}
```

### Correlation IDs
```rust
// Every request gets unique ID
let request_id = Uuid::new_v4();
tracing::span!(Level::INFO, "request", request_id = %request_id);
// All logs in this request include request_id
```

## Retry strategies

```rust
// Exponential backoff with jitter
async fn retry_with_backoff<F, Fut, T>(
    mut f: F,
    max_retries: u32,
) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    let mut delay = Duration::from_millis(100);
    for attempt in 0..max_retries {
        match f().await {
            Ok(result) => return Ok(result),
            Err(e) if attempt == max_retries - 1 => return Err(e),
            Err(_) => {
                tokio::time::sleep(delay + jitter()).await;
                delay *= 2;
            }
        }
    }
    unreachable!()
}
```

## Graceful degradation

```rust
// Try primary, fallback to cache
async fn get_skill(id: &str) -> Result<Skill> {
    match fetch_from_api(id).await {
        Ok(skill) => Ok(skill),
        Err(e) => {
            warn!("API failed, trying cache: {}", e);
            get_from_cache(id).await
                .ok_or_else(|| Error::SkillNotFound(id.to_string()))
        }
    }
}
```
