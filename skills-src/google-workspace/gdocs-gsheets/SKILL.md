---
name: Gdocs Gsheets
description: Work with Google Docs and Sheets: content creation, structured edits, data analysis, and collaborative editing.
version: 1.0.0
author: Auralyne
tags: []
---

# Gdocs & Gsheets

## Purpose
Create and edit Docs/Sheets content — structured output, careful
edits, verification after writes.

## Google Docs

### Creating

- Start with a clear heading structure (H1 title, H2 sections).
- Match the user's format conventions if editing an existing doc
  (check heading styles, list style).

### Editing existing docs

- Read the doc structure first (headings/sections), then target edits
  by section — never blind-append.
- Prefer insert-after-section over rewriting the whole doc.
- Preserve tables, lists, and formatting already present.
- If the connector supports suggestions mode, use it for edits to
  shared docs — it respects collaborators.

### Verification

After any write, re-read the affected section and confirm the change
landed where intended. Report the doc title + link.

## Google Sheets

### Reading

- Read the specific range needed (`Sheet1!A1:F50`), not the whole sheet.
- Check for merged cells and header rows before interpreting columns.
- For analysis: export/read as values; note empty cells vs zeros.

### Writing

- Show current cell contents before overwriting any range.
- Write headers + data rows consistently (no mixed types in a column).
- After writing, re-read the range and report what was set.

### Analysis patterns

```markdown
# "Summarize this sheet"
1. Identify header row + column meanings
2. Row count, data types, missing values
3. Key aggregations (sum/avg/count by category)
4. Anomalies (outliers, unexpected blanks)
5. Present as table + 3-bullet takeaway
```

### Formulas

- Prefer writing computed values when the user wants a snapshot;
  write formulas when they want a living sheet — say which you did.

## Collaboration rules

- In shared docs, avoid reformatting sections you didn't touch.
- When appending to a doc others edit, read immediately before writing
  to reduce conflict risk.
- Never delete sheets/tabs or clear ranges without listing what will
  be lost first.
