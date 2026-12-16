---
name: Gmail Search
description: Search and triage Gmail: query operators, filtering strategies, thread handling, and result summarization.
version: 1.0.0
author: Auralyne
tags: []
---

# Gmail Search

## Purpose
Find the right emails fast — Gmail's query language is powerful but
punishing when over-constrained.

## Operator reference

| Operator | Example | Meaning |
|----------|---------|---------|
| `from:` | `from:boss@co.com` | Sender |
| `to:` / `cc:` | `to:team@co.com` | Recipient |
| `subject:` | `subject:"Q4 plan"` | Subject contains |
| `after:` `before:` | `after:2026/12/01` | Date range (yyyy/mm/dd) |
| `older_than:` `newer_than:` | `older_than:2d` | Relative dates |
| `has:attachment` | `has:attachment` | Has files |
| `filename:` | `filename:pdf` | Attachment type |
| `is:` | `is:unread`, `is:starred` | State flags |
| `label:` / `in:` | `label:work`, `in:inbox` | Labels/folders |
| `larger:` `smaller:` | `larger:5M` | Size filters |
| `-` (minus) | `-in:spam` | Exclude |
| `{ }` | `{invoice receipt}` | OR group |

## Triage workflow

1. **Broad first**: `in:inbox is:unread newer_than:1d` → see volume.
2. **Refine**: add `from:`, `subject:`, `has:attachment` as needed.
3. **Fetch metadata**: get sender/subject/date/snippet for matches.
4. **Fetch bodies** only for messages you'll actually summarize or act on.

## Thread handling

- Fetch the whole thread once, not per-message.
- When summarizing: oldest→newest order, note who said what and when.
- Flag the **latest message** as current state; earlier ones are context.
- If a thread is >20 messages, summarize the last 5 + note the count.

## Result presentation

```markdown
## Inbox triage (12 unread)

**Action needed (3):**
- Alice — "Approve Q4 budget?" (Dec 12) — asks for reply
- CI bot — "Build failed: main" (Dec 13) — check logs

**FYI (5):**
- Bob — sprint update, no action
- ...

**Newsletters (4):**
- TechCrunch Daily, GitHub Weekly — suggest label:newsletters
```

Group by actionability — the user wants "what needs me", not a list.

## Edge cases

- **Zero results**: simplify the query step by step (remove operators)
  before declaring nothing found.
- **Too many results** (>50): paginate or tighten filters; never dump
  raw lists into chat.
- **Ambiguous names**: if `from:alice` matches multiple people, list
  candidates and ask which one.
- **Date confusion**: Gmail dates are in the account's timezone — say
  which timezone you're using when it matters.
