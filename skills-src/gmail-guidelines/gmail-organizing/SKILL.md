---
name: Gmail Organizing
description: Organize Gmail: labels, filters, archiving strategy, bulk cleanup, and inbox-zero workflows.
version: 1.0.0
author: Auralyne
tags: []
---

# Gmail Organizing

## Purpose
Keep the inbox manageable — labels over folders, reversible over
permanent.

## Gmail model

- **Labels** = tags (a message can have many). Archiving = removing
  `INBOX` label only — nothing is deleted.
- **Filters** = auto-label/archive/skip-inbox rules.
- Prefer labels + archive over delete for anything ambiguous.

## Safe organization operations

### Labeling
- Creating labels: low risk, do it.
- Applying labels to many messages: list a sample first if >10.

### Archiving
- Archive newsletters/promotions older than N days — propose the rule,
  show counts, then apply.
- Never archive starred, important, or recent (<7d) mail without asking.

### Filters (suggest, don't silently create)
```
from:news@techcrunch.com → label:newsletters, skip inbox
subject:"invoice" → label:finance
from:github.com → label:notifications
```

Present suggested filters and ask before creating them.

## Cleanup workflows

**Newsletter triage** (safe, reversible):
1. `has:attachment` excluded, `in:inbox older_than:14d`,
   sender in known-newsletter list.
2. Report count + top senders.
3. On confirm: apply `label:newsletters` + archive.

**Promotions**: same pattern with `category:promotions`.

**Unsubscribe suggestions**: identify senders with high volume and zero
opens (from `is:unread` patterns) — suggest unsubscribing rather than
deleting repeatedly.

## What NOT to do

- Never empty Trash or Spam without explicit instruction.
- Never delete messages containing attachments unless user confirms.
- Never create filters that skip-inbox for personal contacts.
- Don't reorganize the user's existing label system wholesale — extend
  it, don't replace it.
