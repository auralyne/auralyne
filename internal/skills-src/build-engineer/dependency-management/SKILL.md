---
name: Dependency Management
description: Manage dependencies: version resolution, lock files, security scanning, and updating strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Dependency Management

## Purpose
Manage external libraries safely — versions, security, compatibility.

## Cargo (Rust)

### Adding dependencies
```bash
cargo add serde              # Add dependency
cargo add serde --features derive  # With features
cargo add serde@1.0.152      # Specific version
cargo remove serde           # Remove dependency
```

### Version requirements
```toml
[dependencies]
# Exact version
serde = "=1.0.152"

# Compatible version (semver)
serde = "1.0"

# Version range
serde = ">=1.0, <2.0"

# Git dependency
serde = { git = "https://github.com/serde-rs/serde", branch = "main" }

# Path dependency
mylib = { path = "../mylib" }
```

### Lock file
```bash
# Cargo.lock — commit to git!
cargo generate-lockfile    # Update lock file
cargo update               # Update all dependencies
cargo update -p serde     # Update specific dependency
```

### Security scanning
```bash
cargo audit                # Check for vulnerabilities
cargo deny check           # Check licenses and bans
```

## npm (JavaScript)

### Adding dependencies
```bash
npm install react          # Add dependency
npm install react@18.2.0   # Specific version
npm install -D typescript  # Dev dependency
npm uninstall lodash       # Remove dependency
```

### package.json
```json
{
  "dependencies": {
    "react": "^18.2.0",
    "lodash": "~4.17.21"
  },
  "devDependencies": {
    "typescript": "~5.0.0",
    "vitest": "^1.0.0"
  },
  "peerDependencies": {
    "react": ">=18.0.0"
  }
}
```

### Lock file
```bash
npm install                # Install from package-lock.json
npm ci                     # Clean install (CI)
npm update                 # Update dependencies
npm audit                  # Security audit
```

## Version resolution

### Semantic versioning
```
MAJOR.MINOR.PATCH

^1.2.3 → >=1.2.3, <2.0.0  (compatible)
~1.2.3 → >=1.2.3, <1.3.0  (patch only)
=1.2.3 → exactly 1.2.3
```

### Dependency conflicts
```bash
# Check for conflicts
npm ls                    # Show dependency tree
cargo tree                # Show dependency tree

# Resolve conflicts
npm dedupe                # Deduplicate
cargo update -p package   # Update specific package
```

## Security best practices

### Pin versions
```toml
# Cargo.toml — pin exact versions for critical deps
serde = "=1.0.152"
```

### Audit regularly
```bash
# Weekly
cargo audit
npm audit

# Fix vulnerabilities
cargo audit fix
npm audit fix
```

### Minimal dependencies
- Only add what's needed.
- Prefer well-maintained packages.
- Check download counts, GitHub stars, last update.

## Updating strategy

### Regular updates
```bash
# Monthly: update patch versions
cargo update
npm update

# Quarterly: update minor versions
cargo update --precise
npm update --save

# Annually: review major versions
# Test thoroughly before upgrading
```

### Automated updates
- **Dependabot** (GitHub): automatic PRs for updates.
- **Renovate**: smarter update management.
- **cargo-outdated**: check for outdated deps.
