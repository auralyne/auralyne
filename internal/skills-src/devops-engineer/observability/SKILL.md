---
name: Observability
description: Implement observability: structured logging, metrics, distributed tracing, alerting, and dashboards.
version: 1.0.0
author: Auralyne
tags: []
---

# Observability

## Purpose
Understand system behavior in production — logs, metrics, traces tell the
full story.

## Three pillars

### 1. Logs
Structured, searchable, correlated:

```rust
// Structured logging (JSON)
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    version = %version,
    "skill installed"
);
// Output: {"user_id":"123","skill_id":"code-reviewer","version":"1.0.0","message":"skill installed"}
```

### 2. Metrics
Quantitative measurements:

```rust
// Prometheus metrics
use prometheus::{Counter, Histogram, register_counter, register_histogram};

static REQUEST_COUNT: Lazy<Counter> = Lazy::new(|| {
    register_counter!("http_requests_total", "Total HTTP requests").unwrap()
});

static REQUEST_DURATION: Lazy<Histogram> = Lazy::new(|| {
    register_histogram!("http_request_duration_seconds", "Request duration").unwrap()
});

// Usage
REQUEST_COUNT.inc();
let timer = REQUEST_DURATION.start_timer();
// ... handle request
// timer drops here, records duration
```

### 3. Traces
Follow requests across services:

```rust
// Distributed tracing
use tracing::{info_span, Instrument};

async fn handle_request(req: Request) -> Response {
    let span = info_span!("handle_request", request_id = %req.id);
    async move {
        // All logs within this span are correlated
        info!("Processing request");
        process_request(req).await
    }
    .instrument(span)
    .await
}
```

## Monitoring stack

```
Application
    ↓
┌─────────────┐  ┌─────────────┐  ┌─────────────┐
│ Prometheus  │  │    Loki     │  │   Jaeger    │
│  (metrics)  │  │   (logs)    │  │  (traces)   │
└──────┬──────┘  └──────┬──────┘  └──────┬──────┘
       │                │                │
       └────────────────┼────────────────┘
                        ↓
                 ┌─────────────┐
                 │   Grafana   │
                 │ (dashboards)│
                 └─────────────┘
                        ↓
                 ┌─────────────┐
                 │AlertManager │
                 │  (alerts)   │
                 └─────────────┘
```

## Key metrics

### RED method (for services)
- **Rate**: requests per second.
- **Errors**: error rate (4xx, 5xx).
- **Duration**: latency percentiles (p50, p95, p99).

### USE method (for resources)
- **Utilization**: % time resource is busy.
- **Saturation**: queue length, backlog.
- **Errors**: error count.

### SLIs and SLOs
- **SLI**: Service Level Indicator (what you measure).
- **SLO**: Service Level Objective (target, e.g., 99.9% uptime).

```yaml
# SLO example
slo:
  name: "API availability"
  target: 99.9  # 99.9% uptime
  window: 30d   # Rolling 30-day window
```

## Alerting

### Alert types
- **Threshold**: metric exceeds value (CPU > 80%).
- **Anomaly**: metric deviates from baseline.
- **Absence**: expected metric missing (no logs = problem).

### Alert best practices
- **Actionable**: every alert should require action.
- **Specific**: include context (which service, what value).
- **Not noisy**: avoid alert fatigue — tune thresholds.

```yaml
# Prometheus alert rule
- alert: HighErrorRate
  expr: rate(http_requests_total{status=~"5.."}[5m]) > 0.05
  for: 5m
  labels:
    severity: critical
  annotations:
    summary: "High error rate on {{ $labels.service }}"
    description: "Error rate is {{ $value | humanizePercentage }}"
```
