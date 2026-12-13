---
name: Security Review
description: Identify vulnerabilities: injection, path traversal, secret leakage, unsafe deserialization, auth bypass.
version: 1.0.0
author: Auralyne
tags: []
---

# Security Review

## Purpose
Find exploitable weaknesses, prioritized by real-world impact.

## Threat checklist by category

### Injection
- SQL: string-concatenated queries → parameterized statements only.
- Command: `exec`/`system`/shell with user input → argument arrays, allowlists.
- Path traversal: user-controlled filenames → canonicalize + prefix check.
- Template/XSS: user data rendered into HTML/JS contexts.
- Log injection: user input written raw into logs → sanitize newlines.

### Secrets & credentials
- Hardcoded keys in source, tests, docs, error messages.
- Secrets in URLs (logged by proxies), in `localStorage` unencrypted.
- Tokens with excessive scope or no expiry.
- Secrets in git history — check `git log -p` for the file.

### Memory & unsafe code
- `unsafe` blocks: is every invariant documented and enforced?
- Buffer overflows in FFI, C interop, manual parsing.
- Use-after-free patterns in manual memory management (C/C++ contexts).

### Deserialization & parsing
- `pickle`, `yaml.load`, `eval`, `Function()` on untrusted data.
- Missing size limits on parsed input → memory exhaustion.
- Zip/tar extraction without path validation → zip-slip.

### AuthN/AuthZ
- IDOR: object IDs in requests without ownership checks.
- Missing auth on new endpoints — check the router/middleware chain.
- Privilege escalation via role fields client-side only.
- Timing-unsafe secret comparison → use constant-time compare.

### Crypto mistakes
- MD5/SHA1 for security purposes; ECB mode; hardcoded IVs.
- `Math.random()` for tokens → use CSPRNG.
- TLS verification disabled (`rejectUnauthorized: false`).

## Severity calibration

- **Critical**: remotely exploitable without auth, RCE, auth bypass.
- **High**: exploitable with user interaction or low privileges.
- **Medium**: requires specific conditions or only leaks info.
- **Low**: defense-in-depth issues, hardening recommendations.

Report each finding with: location, attack scenario (concrete steps), impact,
and fix. Never report theoretical issues without a plausible exploit path.
