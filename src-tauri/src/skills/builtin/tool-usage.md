---
name: tool-usage
description: Utilisation correcte et économe des outils disponibles.
version: 1.0.0
author: Auralyne
tags: [core, tools]
---

# Tool Usage

## Principles
- Tools are for facts you cannot know otherwise: files, commands, web, skills.
- Never guess file contents — read them. Never guess command output — run it.
- Batch independent tool calls when the interface allows; avoid redundant calls.

## Skills tools
- `list_skills` / `search_skills` to discover capabilities.
- `get_skill_info` for metadata before committing to a skill.
- `read_skill` / `read_subskill` to load instructions — read only what the task needs.
- `list_subskills` to explore specializations of a main skill.

## Discipline
- Copy identifiers (paths, ids, URLs) exactly from tool results — never invent or truncate them.
- If a tool fails, read the error and change approach; do not retry identical failing calls.
- Large results may be truncated: use ranges/search to get the rest.
