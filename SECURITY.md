# Security Policy

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities.

Report privately via [GitHub Security Advisories](https://github.com/auralyne/auralyne/security/advisories/new)
("Report a vulnerability" on the Security tab). Include a description of
the issue, steps to reproduce, and the affected version.

You can expect an acknowledgement within a few days. Once a fix is
available, a security advisory will be published and credited to you
(unless you prefer to remain anonymous).

## Scope

Auralyne is a local-first desktop application:

- AI inference runs locally via `llama-server`; prompts and documents
  stay on your machine unless you explicitly configure API providers.
- API keys are stored in the OS credential store (Windows Credential
  Manager / macOS Keychain / Secret Service on Linux) when available,
  with an encrypted local fallback otherwise. Keys are never written to
  logs or synced.
- Remote content (model catalog, MCP catalog, llama.cpp runtime binaries)
  is fetched over HTTPS from official GitHub releases and verified
  before use.

## Supported Versions

Only the latest release receives security fixes.
