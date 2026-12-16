---
name: README Writing
description: Create compelling READMEs: project overview, quickstart, features, installation, and documentation links.
version: 1.0.0
author: Auralyne
tags: []
---

# README Writing

## Purpose
The README is the project's front door — it decides whether someone stays or
leaves in 30 seconds.

## Essential sections

### 1. Title + badges
```markdown
# Auralyne

[![Version](https://img.shields.io/badge/version-0.1.29-blue)](...)
[![License](https://img.shields.io/badge/license-MIT-green)](...)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-lightgrey)](...)
```

### 2. One-paragraph description
```markdown
AI-powered desktop assistant for developers. Chat with local LLMs, manage
reusable skills, and automate workflows — all offline, no account required.
```

### 3. Features (3-5 bullets max)
```markdown
- **Local-first**: your data stays on your machine
- **Skills system**: install and share AI capabilities
- **MCP integration**: connect external tools
- **Cross-platform**: Windows and Linux
```

### 4. Quickstart (<5 min)
```markdown
## Quick Start

```bash
# Download
curl -L https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe -o installer.exe

# Install
./installer.exe

# Run
Auralyne
```
```

### 5. Documentation links
```markdown
## Documentation

- [User Guide](docs/user-guide.md) — complete usage instructions
- [API Reference](docs/api.md) — command reference
- [Architecture](docs/architecture.md) — how it works internally
- [Contributing](CONTRIBUTING.md) — how to contribute
```

## README anti-patterns

- **Wall of text**: nobody reads paragraphs — use bullets and code.
- **Missing quickstart**: if they can't try it in 5 min, they won't.
- **Outdated badges**: broken links, old versions — worse than no badges.
- **No license**: people won't use what they can't legally use.
- **Assuming knowledge**: "just run `npm install`" without prerequisites.
