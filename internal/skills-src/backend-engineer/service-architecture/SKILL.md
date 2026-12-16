---
name: Service Architecture
description: Design service boundaries, communication patterns, and deployment topologies for backend systems.
version: 1.0.0
author: Auralyne
tags: []
---

# Service Architecture

## Purpose
Define how backend services are structured, communicate, and scale.

## Service decomposition

### By business capability
```
┌─────────────┐  ┌─────────────┐  ┌─────────────┐
│   Skills    │  │   Catalog   │  │   Plugins   │
│   Service   │  │   Service   │  │   Service   │
└──────┬──────┘  └──────┬──────┘  └──────┬──────┘
       │                │                │
       └────────────────┼────────────────┘
                        │
                 ┌──────▼──────┐
                 │   Shared    │
                 │   Database  │
                 └─────────────┘
```

### Communication patterns

| Pattern | When | Pros | Cons |
|---------|------|------|------|
| Sync (REST/gRPC) | Request-response | Simple, immediate | Tight coupling, latency |
| Async (queue) | Long-running tasks | Decoupled, scalable | Eventual consistency |
| Event streaming | Real-time, analytics | High throughput | Complex, ordering |
| WebSocket | Bidirectional real-time | Low latency | Stateful, harder to scale |

## Deployment topologies

### Single instance
```
[Load Balancer] → [App Instance] → [Database]
```
- Simplest, for development/small apps.

### Multiple instances
```
[Load Balancer] → [App 1] ┐
                       [App 2] ├→ [Database]
                       [App 3] ┘
```
- Horizontal scaling, load distribution.

### Microservices
```
[API Gateway] → [Service A] → [DB A]
             → [Service B] → [DB B]
             → [Service C] → [DB C]
```
- Independent scaling, team autonomy.
- Complex: service discovery, distributed tracing, data consistency.

## Service design rules

- **Single responsibility**: each service does one thing well.
- **Loose coupling**: services communicate through stable APIs, not shared DB.
- **High cohesion**: related functionality stays together.
- **Stateless**: services don't store session state (use JWT, Redis).
- **Own your data**: each service owns its database.
