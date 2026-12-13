---
name: Threat Modeling
description: Model threats systematically: STRIDE, attack trees, risk assessment, and mitigation planning.
version: 1.0.0
author: Auralyne
tags: []
---

# Threat Modeling

## Purpose
Identify security threats before they become vulnerabilities — systematic
risk assessment.

## STRIDE methodology

| Threat | Definition | Example | Mitigation |
|--------|------------|---------|------------|
| **S**poofing | Impersonating identity | Fake user login | Authentication, MFA |
| **T**ampering | Modifying data | Alter API request | Integrity checks, signatures |
| **R**epudiation | Denying actions | User denies transaction | Audit logs, non-repudiation |
| **I**nformation disclosure | Leaking data | Exposed API key | Encryption, access control |
| **D**enial of service | Making unavailable | DDoS attack | Rate limiting, DDoS protection |
| **E**levation of privilege | Gaining unauthorized access | Admin access as user | Authorization, least privilege |

## Threat modeling process

### 1. Define scope
```markdown
## System: Auralyne Skills Manager

### Components
- Skill downloader (downloads zips from GitHub)
- Zip extractor (extracts archives)
- Skill installer (installs to data/skills)
- SQLite database (stores metadata)

### Data flows
User → Frontend → Backend → GitHub API → Download → Extract → Install → DB
```

### 2. Identify assets
```markdown
## Assets
- User data (skills, settings, chat history)
- API keys (GitHub token, model API keys)
- System integrity (prevent malicious code execution)
- Availability (app must remain responsive)
```

### 3. Identify threats (STRIDE per component)

#### Skill Downloader
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Spoofing | Fake GitHub release | Verify release signature, HTTPS only |
| Tampering | Modified zip file | SHA-256 checksum verification |
| Information disclosure | Leaked download URL | Don't log sensitive URLs |
| Denial of service | Large file download | File size limits, timeouts |

#### Zip Extractor
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Tampering | Zip slip (../) | Path validation, reject traversal |
| Denial of service | Zip bomb | Size limits, compression ratio check |
| Elevation of privilege | Malicious file overwrite | Sandboxed extraction, permission checks |

#### Skill Installer
| Threat | Attack | Mitigation |
|--------|--------|------------|
| Tampering | Malicious SKILL.md | Content validation, sanitization |
| Elevation of privilege | Install to system dirs | Restrict to app data directory |
| Repudiation | No install log | Audit logging |

### 4. Risk assessment
```markdown
## Risk Matrix

| Threat | Likelihood | Impact | Risk Score | Priority |
|--------|------------|--------|------------|----------|
| Zip slip | Medium | High | High | P0 |
| Malicious skill | Low | High | Medium | P1 |
| API key leak | Low | Critical | Medium | P1 |
| DoS via large file | Medium | Medium | Medium | P2 |
```

### 5. Mitigation planning
```markdown
## Mitigations

### P0: Zip slip
- Validate all paths before extraction
- Reject paths containing `..` or absolute paths
- Use whitelist of allowed file extensions

### P1: Malicious skill
- Validate SKILL.md frontmatter schema
- Sanitize markdown content
- Warn user before installing untrusted skills

### P1: API key leak
- Store keys in OS keychain, not files
- Never log keys
- Rotate keys regularly
```

## Attack trees

```
Goal: Execute malicious code on user's system
├── AND: Download malicious skill
│   ├── Compromise GitHub release
│   │   ├── Steal GitHub token
│   │   └── Publish malicious release
│   └── OR: User installs untrusted skill
│       └── Social engineering
└── AND: Execute malicious code
    ├── Exploit zip slip vulnerability
    │   └── Write to startup folder
    └── OR: Exploit SKILL.md parser
        └── Command injection in skill name
```

## Tools

- **Microsoft Threat Modeling Tool**: visual threat modeling.
- **OWASP Threat Dragon**: open-source threat modeling.
- **IriusRisk**: automated threat modeling.
- **STRIDE-per-element**: systematic STRIDE application.
