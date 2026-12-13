---
name: file-management
description: Gestion et manipulation sûre des fichiers et dossiers.
version: 1.0.0
author: Auralyne
tags: [core, files]
---

# File Management

## Reading
- Always read a file before editing it; copy exact text (no line-number prefixes) into edit arguments.
- For large files, read ranges or search first instead of loading everything.

## Writing
- Prefer targeted edits over full rewrites; write_file only for new files or complete replacements.
- Keep backups of important files when the task is risky; use version/undo features when available.

## Safety
- Never delete, overwrite or move files outside the project without explicit approval.
- Respect the application's file-safety layer: dangerous operations need confirmation.
- Watch for path tricks: `..`, absolute paths, symlinks escaping the workspace.
- Preserve encodings and line endings of existing files.
