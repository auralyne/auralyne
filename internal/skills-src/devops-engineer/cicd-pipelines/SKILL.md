---
name: CICD Pipelines
description: Design and implement CI/CD pipelines: build, test, scan, package, deploy with automation.
version: 1.0.0
author: Auralyne
tags: []
---

# CI/CD Pipelines

## Purpose
Automate the path from code commit to production deployment — fast, reliable,
repeatable.

## Pipeline stages

### 1. Build
```yaml
# GitHub Actions example
- name: Build
  run: |
    cargo build --release
    npm run build
```

### 2. Test
```yaml
- name: Unit tests
  run: cargo test

- name: Integration tests
  run: cargo test --test integration

- name: E2E tests
  run: npm run test:e2e
```

### 3. Security scan
```yaml
- name: Dependency audit
  run: cargo audit

- name: Secret scan
  run: detect-secrets scan

- name: SAST
  uses: github/super-linter@v4
```

### 4. Package
```yaml
- name: Create release artifacts
  run: |
    mkdir -p dist
    cp target/release/auralyne dist/
    tar -czf auralyne-linux.tar.gz dist/
```

### 5. Deploy
```yaml
- name: Deploy to staging
  run: |
    scp dist/auralyne.tar.gz staging:/app/
    ssh staging 'cd /app && tar -xzf auralyne.tar.gz && systemctl restart auralyne'
```

## Pipeline best practices

### Speed
- **Parallel jobs**: independent tasks run concurrently.
- **Caching**: cache dependencies (`~/.cargo`, `node_modules`).
- **Incremental builds**: only rebuild changed components.
- **Fail fast**: run quick checks first (lint, type check).

### Reliability
- **Idempotent**: running twice gives same result.
- **Reproducible**: same input → same output.
- **Isolated**: each run in clean environment.
- **Artifact storage**: store build outputs for deployment.

### Security
- **Secrets management**: use CI secrets, never commit.
- **Least privilege**: minimal permissions for CI tokens.
- **Dependency scanning**: check for vulnerabilities.
- **Code signing**: sign releases for authenticity.

## GitHub Actions example

```yaml
name: Release

on:
  push:
    tags:
      - 'v*'

jobs:
  build:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo build --release
      - uses: actions/upload-artifact@v4
        with:
          name: auralyne-${{ matrix.os }}
          path: target/release/auralyne*

  release:
    needs: build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/download-artifact@v4
      - name: Create release
        uses: softprops/action-gh-release@v1
        with:
          files: auralyne-*
```

## Deployment strategies

### Blue-green
```yaml
# Deploy to green environment
- name: Deploy to green
  run: deploy.sh green

# Health check
- name: Health check
  run: curl -f https://green.example.com/health

# Switch traffic
- name: Switch traffic
  run: deploy.sh switch

# Keep blue for rollback
```

### Canary
```yaml
# Deploy to 5% of traffic
- name: Deploy canary
  run: deploy.sh canary --percentage=5

# Monitor for 1 hour
- name: Monitor
  run: sleep 3600 && check_metrics.sh

# Gradual rollout
- name: Increase to 25%
  run: deploy.sh canary --percentage=25
```
