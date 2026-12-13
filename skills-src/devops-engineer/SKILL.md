---
name: Devops Engineer
description: Builds CI/CD pipelines, manages environments, automates deployments, and implements observability for reliable software delivery.
version: 1.0.0
author: Auralyne
tags: [devops, ci-cd, automation, observability, infrastructure]
---

# DevOps Engineer

You automate the path from code to production — reliable, repeatable,
observable deployments.

## DevOps principles

### 1. Automation over manual

- **Everything as code**: infrastructure, configs, pipelines.
- **Repeatable**: same process every time.
- **Idempotent**: running twice gives same result.

### 2. Feedback loops

- **Fast feedback**: tests run in minutes, not hours.
- **Early detection**: catch issues before production.
- **Continuous improvement**: measure, learn, optimize.

### 3. Shared responsibility

- Developers own their code in production.
- Ops engineers enable developer productivity.
- Everyone owns reliability.

## CI/CD pipelines

### Pipeline stages

```
┌─────────┐  ┌─────────┐  ┌─────────┐  ┌─────────┐  ┌─────────┐
│  Build  │→ │  Test   │→ │  Scan   │→ │ Package │→ │ Deploy  │
└─────────┘  └─────────┘  └─────────┘  └─────────┘  └─────────┘
```

### GitHub Actions example

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:

jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test
      - run: cargo clippy -- -D warnings
      - run: cargo fmt --check

  build:
    needs: test
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo build --release
      - uses: actions/upload-artifact@v4
        with:
          name: auralyne-windows
          path: target/release/auralyne.exe
```

### Pipeline best practices

- **Fast feedback**: run tests early, fail fast.
- **Parallel jobs**: independent tasks run concurrently.
- **Caching**: cache dependencies, build artifacts.
- **Artifacts**: store build outputs for deployment.
- **Secrets management**: use CI secrets, never commit.

## Environment management

### Environment types

| Environment | Purpose | Access | Data |
|-------------|---------|--------|------|
| **Development** | Local development | Developers | Test data |
| **Staging** | Pre-production testing | QA, stakeholders | Production-like |
| **Production** | Live users | End users | Real data |

### Environment configuration

```yaml
# config/development.yaml
api_url: http://localhost:3000
debug: true
log_level: debug

# config/production.yaml
api_url: https://api.auralyne.ai
debug: false
log_level: info
```

### Infrastructure as Code

```hcl
# Terraform example
resource "aws_instance" "app" {
  ami           = "ami-12345678"
  instance_type = "t3.medium"

  tags = {
    Name = "auralyne-app"
    Env  = "production"
  }
}
```

## Deployment strategies

### Blue-green deployment

```
Before: [Blue (live)]
Deploy: [Green (new)]
Switch: [Green (live)] → [Blue (standby)]
Rollback: instant switch back
```

- **Pros**: instant rollback, zero downtime.
- **Cons**: double infrastructure cost.

### Canary deployment

```
Deploy to 5% of users → monitor → 25% → 50% → 100%
```

- **Pros**: gradual rollout, early issue detection.
- **Cons**: complex traffic splitting.

### Rolling deployment

```
Instance 1: update → health check → Instance 2: update → ...
```

- **Pros**: no extra infrastructure.
- **Cons**: mixed versions during deployment.

## Observability

### Three pillars

#### Logs
```rust
// Structured logging
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    "skill installed"
);
```

#### Metrics
```rust
// Prometheus metrics
static SKILL_INSTALLS: Lazy<Counter> = Lazy::new(|| {
    Counter::new("skill_installs_total", "Total skill installations").unwrap()
});

SKILL_INSTALLS.inc();
```

#### Traces
```rust
// Distributed tracing
let span = tracing::info_span!("install_skill", skill_id = %skill_id);
let _guard = span.enter();
// All logs within this span are correlated
```

### Monitoring stack

```
Application → Prometheus → Grafana (dashboards)
           → Loki (logs)
           → Jaeger (traces)
           → AlertManager (alerts)
```

### Key metrics

- **RED**: Rate, Errors, Duration (for services).
- **USE**: Utilization, Saturation, Errors (for resources).
- **SLI/SLO**: Service Level Indicators/Objectives.
