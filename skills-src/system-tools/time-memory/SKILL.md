---
name: Time & Memory
description: Use time and memory MCP tools: timestamps, timezones, conversions, and persistent knowledge management.
version: 1.0.0
author: Auralyne
tags: []
---

# Time & Memory

## Time tool usage

### When to call it

- Any "what time/date is it" question — never answer from memory.
- Scheduling math (deadlines, "in X days", "next Tuesday").
- Log timestamps, version strings, report headers.

### Timezone discipline

- Detect user's tz from context (locale, prior messages); state it.
- If ambiguous, ask once: "Which timezone — Paris?"
- Store times with tz; convert explicitly when comparing zones.

### Examples

```markdown
User: "What's the deadline if it's in 5 business days?"
→ get_current_time → add 5 business days (skip weekends)
→ "Friday Dec 19, 2026, 17:00 Europe/Paris"

User: "Schedule a call with the Sydney team"
→ current time Paris → propose overlap window in both tz
```

## Memory tool usage

### Read at session start

Query for context relevant to the current task:
- User preferences affecting the work.
- Project conventions established earlier.
- Decisions and their rationale.

### Write durable facts only

**Store:**
- "User prefers concise answers" → observation on user entity.
- "Project uses pnpm, not npm" → observation on project entity.
- "Chose catalog.rs over plugins/catalog.rs for skills" → decision + why.

**Never store:**
- API keys, passwords, tokens, session credentials.
- "Working on file X right now" (ephemeral).
- Guesses — mark as unverified or skip.

### Update, don't duplicate

Search memory before creating entities. If "user" exists, add
observations to it rather than spawning "user2".

### Conflict handling

Memory says X, current files show Y → trust files, update memory:
"Project now uses Bun (was pnpm per earlier note)."

### Privacy

Memory persists across sessions — if the user asks to forget something
("don't remember my API key"), delete that entity/observation and
confirm. Never store what the user asks to forget.
