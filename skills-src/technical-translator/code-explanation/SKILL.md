---
name: Code Explanation
description: Explain code clearly: what it does, how it works, why it's written that way, and common patterns.
version: 1.0.0
author: Auralyne
tags: []
---

# Code Explanation

## Purpose
Explain code so others understand it — clarity is the goal.

## Explanation structure

### 1. High-level purpose
```markdown
## What this code does
This function filters enabled skills, extracts their names,
and returns them as a sorted list.
```

### 2. Step-by-step walkthrough
```rust
let result = skills.iter()           // 1. Iterate over skills
    .filter(|s| s.enabled)          // 2. Keep only enabled ones
    .map(|s| s.name.clone())         // 3. Extract names (clone to own)
    .collect::<Vec<_>>()            // 4. Collect into Vec
    .sort();                         // 5. Sort alphabetically
```

### 3. Why this approach
```markdown
## Why written this way
- Using iterators instead of loops: more idiomatic Rust
- clone() needed because we can't return references to temporary data
- sort() ensures consistent ordering for display
```

### 4. Common variations
```markdown
## Alternative approaches

// Using for loop (more verbose)
let mut result = Vec::new();
for skill in skills {
    if skill.enabled {
        result.push(skill.name.clone());
    }
}
result.sort();

// Using filter_map (combines filter and map)
let result: Vec<_> = skills.iter()
    .filter_map(|s| if s.enabled { Some(s.name.clone()) } else { None })
    .collect();
```

## Explanation techniques

### Analogy
```markdown
## Iterator chain as assembly line
Think of iterator methods as stations on an assembly line:
- iter() = raw materials enter
- filter() = quality control (remove defects)
- map() = processing (transform)
- collect() = packaging (output)
```

### Visual diagrams
```markdown
## Data flow
skills: [Skill1, Skill2, Skill3, Skill4]
    ↓ iter()
[&Skill1, &Skill2, &Skill3, &Skill4]
    ↓ filter(enabled)
[&Skill1, &Skill3]  (Skill2, Skill4 disabled)
    ↓ map(name)
["Skill1", "Skill3"]
    ↓ collect()
Vec<String> ["Skill1", "Skill3"]
```

### Common patterns
```markdown
## Pattern: Builder
Constructs complex objects step by step:
let request = Request::builder()
    .method("GET")
    .url("/api/skills")
    .timeout(Duration::from_secs(30))
    .build()?;
```

## Explanation anti-patterns

- Too technical for audience.
- Missing the "why".
- Assuming prior knowledge.
- No examples.
