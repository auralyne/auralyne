---
name: K8s Workloads
description: Manage Kubernetes workloads: Deployments, StatefulSets, DaemonSets, Jobs, and rollout strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# K8s Workloads

## Purpose
Run containerized applications correctly on Kubernetes.

## Deployment (stateless default)

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
spec:
  replicas: 3
  strategy:
    type: RollingUpdate
    rollingUpdate:
      maxSurge: 1        # extra pods during rollout
      maxUnavailable: 0  # never drop below desired
  selector:
    matchLabels: { app: web }
  template:
    metadata:
      labels: { app: web }
    spec:
      containers:
      - name: web
        image: myapp:1.4.2
        ports: [{ containerPort: 8080 }]
        readinessProbe:           # traffic only when ready
          httpGet: { path: /health, port: 8080 }
          periodSeconds: 5
        livenessProbe:            # restart if hung
          httpGet: { path: /live, port: 8080 }
          periodSeconds: 10
```

## Probes — the most-skipped critical piece

- **startupProbe**: slow-starting apps (give 60s+ before liveness applies).
- **readinessProbe**: "can I serve traffic?" — remove from Service endpoints.
- **livenessProbe**: "am I deadlocked?" — restart container.
- Never point liveness at dependencies (DB down ≠ restart app — use readiness).

## StatefulSet (databases, queues)

```yaml
volumeClaimTemplates:
- metadata: { name: data }
  spec:
    accessModes: [ReadWriteOnce]
    resources: { requests: { storage: 10Gi } }
```

Stable pod names (`db-0`, `db-1`), ordered start/stop, per-pod PVCs.

## DaemonSet

One pod per node — log collectors, monitoring agents, GPU drivers.
Tolerations for control-plane/specialized nodes.

## Jobs & CronJobs

```yaml
apiVersion: batch/v1
kind: CronJob
spec:
  schedule: "0 2 * * *"     # daily 2am
  concurrencyPolicy: Forbid # don't overlap runs
  successfulJobsHistoryLimit: 3
  failedJobsHistoryLimit: 3
  jobTemplate:
    spec:
      backoffLimit: 3
      template: { ... }
```

## Rollout strategies

- **RollingUpdate** (default): gradual replacement.
- **Recreate**: kill all, start new — for apps that can't run two versions.
- **Blue-green** (manual/Argo Rollouts): full parallel env, instant switch.
- **Canary** (Argo Rollouts/Flagger): 5% → 25% → 100% with metric gates.
