---
name: Event-Driven Design
description: Design event-driven systems: event sourcing, pub/sub, sagas, CQRS and eventual consistency.
version: 1.0.0
author: Auralyne
tags: []
---

# Event-Driven Design

## Purpose
Build systems that react to events — decoupled, scalable, audit-friendly.

## Core concepts

### Events vs. commands
- **Event**: something that HAPPENED (past tense): `SkillInstalled`,
  `PaymentProcessed`.
- **Command**: something that SHOULD HAPPEN (imperative): `InstallSkill`,
  `ProcessPayment`.

### Event flow
```
Producer → Event Bus → Consumer 1
                    → Consumer 2
                    → Consumer 3
```

## Patterns

### Pub/Sub
```rust
// Publisher
publisher.publish(Event::SkillInstalled { ... }).await?;

// Subscribers (independent)
subscriber.on::<SkillInstalled>(handler1);
subscriber.on::<SkillInstalled>(handler2);
```

### Event sourcing
Store events, not state — rebuild state by replaying:
```
Events: [SkillInstalled, SkillEnabled, SkillUpdated, SkillDeleted]
State: current skill state (derived)
```

### CQRS (Command Query Responsibility Segregation)
- **Commands**: write operations, update state.
- **Queries**: read operations, return DTOs.
- Separate models for read and write paths.

### Saga pattern
For distributed transactions:
```rust
// Saga: Install skill across services
1. Reserve space (Inventory Service)
2. Download skill (Download Service)
3. Install skill (Install Service)
4. Notify user (Notification Service)

// Each step has compensating action for rollback
```

## Implementation considerations

### Ordering
- **Per-key ordering**: events for same entity processed in order.
- **Global ordering**: expensive, rarely needed.
- **Partitioning**: by entity ID for parallelism + ordering.

### Delivery guarantees
- **At-least-once**: may deliver duplicates — make handlers idempotent.
- **Exactly-once**: complex, often not worth it — design for at-least-once.
- **Dead letter queues**: failed events for manual inspection/replay.

### Event schema evolution
- **Versioning**: `event_version` field.
- **Backward compatible**: add fields, don't remove/rename.
- **Upcasters**: transform old events to new schema on read.
