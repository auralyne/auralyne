---
name: Gdrive Management
description: Manage Google Drive: search, organize, create files, folders, and handle sharing permissions safely.
version: 1.0.0
author: Auralyne
tags: []
---

# Gdrive Management

## Purpose
Find, create, and organize Drive content — with strict sharing rules.

## Search patterns

```
name contains 'roadmap' and mimeType = 'application/vnd.google-apps.document'
fullText contains 'budget' and modifiedTime > '2026-12-01'
'sharedWithMe' in parents  (files shared with me)
trashed = false             (exclude trash)
```

Triage order: check `sharedWithMe` and recent files first for "find
that doc" requests.

## File operations

### Create
- Ask/confirm target folder when ambiguous.
- For Docs/Sheets use the native Google type, not uploaded office files,
  unless the user wants an attachment-compatible format.

### Organize
- Propose folder moves as a list before executing >5 items.
- Don't reorganize the user's folder tree unprompted — extend it.

### Rename
- Low risk; still confirm if the name is referenced elsewhere
  (links, docs).

### Trash
- Drive trash is recoverable for 30 days — say so when deleting.
- Still list items before bulk trash; never chain-delete folders
  without confirming contents.

## Sharing protocol

```
1. Identify file + current permissions
2. Propose: recipient(s), role (viewer/commenter/editor), notify?
3. User confirms
4. Execute, then verify permission appears
```

- Removing access: same protocol — show who loses access.
- "Anyone with link" sharing: treat as high-risk, double-confirm, and
  warn it makes the file public to anyone with the URL.
- Never share externally (outside the user's domain/org) without an
  extra explicit confirmation.

## Large file handling

- Check size before download/export; warn if >50MB.
- For binaries (PDF, video), prefer giving the user the Drive link
  rather than pulling content into context.
- Exported Google formats: Docs→txt/md, Sheets→csv for analysis.
