---
name: Load Balancing
description: Configure load balancers: algorithms, health checks, SSL termination, and session persistence.
version: 1.0.0
author: Auralyne
tags: []
---

# Load Balancing

## Purpose
Distribute traffic across backends — availability and scale in one layer.

## LB types

### L4 (transport layer)
- Balances TCP/UDP connections.
- Fast, protocol-agnostic — can't see HTTP paths.
- NLB, HAProxy TCP mode, cloud NLB.

### L7 (application layer)
- HTTP-aware: routes by path, headers, cookies.
- SSL termination at LB (offloads cert management + crypto CPU).
- ALB, nginx, HAProxy HTTP mode, Traefik.

## Algorithms

```nginx
upstream backend {
    least_conn;                    # least active connections
    server 10.0.0.1:8080 weight=3; # weighted
    server 10.0.0.2:8080;
    server 10.0.0.3:8080 backup;   # failover only
}
```

| Algorithm | Use when |
|-----------|----------|
| round_robin | Equal backends, stateless |
| least_conn | Variable request cost |
| ip_hash | Session affinity needed |
| least_time | Latency-sensitive |
| consistent_hash | Minimal remapping on membership change |

## Health checks

Active checks probe backends; passive checks watch real traffic failures.

```nginx
upstream backend {
    server 10.0.0.1:8080;
    keepalive 32;
}

server {
    location / {
        proxy_pass http://backend;
        proxy_next_upstream error timeout http_502 http_503 http_504;
        proxy_next_upstream_tries 3;
        proxy_connect_timeout 2s;
    }
}
```

Health check design: check a REAL dependency-light endpoint (`/health`),
not `/` which may hit the DB. Interval ~5s, 2-3 failures to mark down,
fast recovery check.

## SSL/TLS termination

At LB: cert management centralized, backends get plain HTTP internally.
Trade-off: traffic LB→backend unencrypted inside trusted network.
Re-encrypt hop-by-hop for compliance (expensive).

## Session persistence

Prefer stateless + shared session store (Redis) over sticky sessions —
sticky sessions break on deploys and autoscaling events.
