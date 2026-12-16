---
name: Terminology Adaptation
description: Adapt technical terminology: audience-appropriate terms, consistent usage, and glossary management.
version: 1.0.0
author: Auralyne
tags: []
---

# Terminology Adaptation

## Purpose
Use the right terms for the audience — jargon excludes, clarity includes.

## Terminology levels

### Technical (expert audience)
```markdown
"The system uses a distributed hash table for consistent hashing
with virtual nodes to minimize remapping on topology changes."
```

### Intermediate
```markdown
"The system distributes data across servers using consistent hashing,
so adding/removing servers only moves a small portion of data."
```

### Beginner
```markdown
"The system spreads data across multiple servers. When you add or remove
a server, only some data needs to move — not everything."
```

## Terminology adaptation table

| Technical term | Intermediate | Beginner |
|----------------|--------------|----------|
| API | Application Programming Interface | Way for programs to talk |
| Database | Structured data storage | Organized data storage |
| Algorithm | Step-by-step procedure | Recipe for solving problems |
| Framework | Pre-built structure | Foundation to build on |
| Deployment | Release to production | Putting live for users |
| Refactoring | Improving code structure | Cleaning up code |
| Latency | Response delay | Time to respond |
| Throughput | Processing rate | How much it can handle |

## Glossary management

```markdown
## Project glossary
- **Skill**: A reusable AI capability packaged as Markdown + resources.
- **Sub-skill**: A specialized capability within a parent skill.
- **Catalog**: The official collection of available skills.
- **MCP**: Model Context Protocol — standard for AI tool integration.
```

### Consistency rules
- Use defined terms consistently.
- Don't introduce synonyms.
- Update glossary when terms change.

## Adaptation techniques

### Define on first use
```markdown
First mention: "We use a CDN (Content Delivery Network) to serve files
faster."
Later mentions: "The CDN caches files..."
```

### Provide examples
```markdown
## Term: Idempotent
**Definition**: An operation that can be applied multiple times without
changing the result.

**Example**: Setting a user's name to "Alice" is idempotent — doing it
once or ten times gives the same result.
```

### Use analogies
```markdown
## Term: Database index
**Analogy**: Like a book's index — instead of reading every page to find
a topic, you look up the page number in the index.
```

## Anti-patterns

- Using jargon without definition.
- Inconsistent terminology.
- Over-simplifying to the point of inaccuracy.
- Not adapting to audience level.
