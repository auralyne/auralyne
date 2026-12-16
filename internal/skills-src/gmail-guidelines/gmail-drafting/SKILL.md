---
name: Gmail Drafting
description: Draft emails: tone matching, threading rules, reply etiquette, attachments, and pre-send review.
version: 1.0.0
author: Auralyne
tags: []
---

# Gmail Drafting

## Purpose
Write emails the user would send themselves — match their voice,
respect thread conventions, never send unreviewed.

## Tone matching

Before drafting, sample the user's `sent` folder:

- **Greeting**: "Hi team," vs "Hey," vs "Hello," — match what they use.
- **Sign-off**: "Best," / "Thanks," / "Cheers," — copy their habit.
- **Length**: terse sender → terse draft; verbose → fuller.
- **Language**: draft in the language of the thread (or the user's
  stated preference).
- **Signature**: check whether the connector auto-appends a signature —
  don't duplicate it.

## Thread rules

- Replies keep `Re:` subject and thread references.
- Reply-all only when the user asked or context clearly warrants it.
- Quote sparingly: reply inline or summarize the point instead of
  pasting the whole parent message.
- If the thread already contains the answer, say so instead of drafting.

## Content rules

- **Answer the actual question** first line; context after.
- No filler ("I hope this email finds you well") unless that's the
  user's style.
- Numbers/dates/names copied exactly from source material — never
  paraphrase facts.
- If information is missing to complete the request, list what's needed
  instead of inventing it.

## Attachments

- Confirm the file path exists and is readable before referencing.
- State attachment names in the draft summary so the user can verify.
- Large files (>25MB Gmail limit): warn and suggest Drive link instead.

## Pre-send checklist (show to user)

```markdown
**To**: alice@example.com
**Cc**: (none)
**Subject**: Re: Q4 budget approval

<body text>

Attachments: budget-q4.xlsx
```

Then: "Send this as-is, or want changes?" — never skip the review step
for `send`/`reply` tools.
