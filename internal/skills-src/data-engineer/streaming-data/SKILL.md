---
name: Streaming Data
description: Process real-time data streams: Kafka/Flink semantics, windowing, exactly-once and backpressure.
version: 1.0.0
author: Auralyne
tags: []
---

# Streaming Data

## Purpose
Process unbounded data in real time — events as they happen.

## Core concepts

### Event time vs. processing time
- **Event time**: when the event actually occurred (embedded in data).
- **Processing time**: when the system processed it.
- Always prefer event time for correctness; processing time lies under load.

### Windows
```python
# Tumbling window — fixed, non-overlapping
window(TumblingProcessingTimeWindow.of(Duration.of_minutes(5)))

# Sliding window — overlapping
window(SlidingProcessingTimeWindow.of(
    Duration.of_minutes(10), Duration.of_minutes(1)))

# Session window — gap-based
window(ProcessingTimeSessionWindows.withGap(Duration.of_minutes(5)))
```

### Watermarks
Track how far event time has progressed; allow late-data policy:

```python
.watermark(Duration.of_seconds(30))  # events >30s late are dropped/side-output
```

### State & checkpointing
- **Keyed state**: per-key aggregates (counts, last values).
- **Checkpointing**: snapshot state for exactly-once recovery.
- **Savepoints**: manual checkpoints for upgrades/rollback.

## Delivery semantics

| Semantics | Guarantee | Cost |
|-----------|-----------|------|
| At-most-once | May lose events | Cheapest |
| At-least-once | May duplicate | Idempotent consumers needed |
| Exactly-once | No loss, no dup | Highest complexity |

Design consumers idempotent regardless — exactly-once is expensive to achieve
end-to-end.

## Backpressure

When consumers are slower than producers:
- **Bounded buffers** everywhere — apply backpressure upstream.
- **Autoscaling consumers** on lag metrics.
- ** shed load deliberately**: drop low-value events with metrics, don't
  silently lose them.
