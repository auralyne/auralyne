---
name: K8s Storage & Observability
description: Kubernetes storage, monitoring and debugging: volumes, metrics, logging, tracing, and troubleshooting.
version: 1.0.0
author: Auralyne
tags: []
---

# K8s Storage & Observability

## Purpose
Persistent data and visibility into cluster health.

## Storage

### Volume types

| Type | Lifetime | Use case |
|------|----------|----------|
| emptyDir | Pod | Scratch, cache |
| hostPath | Node | DaemonSets, node agents (avoid for apps) |
| PVC + StorageClass | Persistent | Databases, user uploads |
| ConfigMap/Secret | Until deleted | Config, credentials |
| projected | Pod | Combined secrets/configmaps |

### PVC example

```yaml
apiVersion: v1
kind: PersistentVolumeClaim
metadata: { name: data }
spec:
  accessModes: [ReadWriteOnce]   # RWO single-node | RWX multi-node
  storageClassName: gp3
  resources: { requests: { storage: 20Gi } }
```

Access modes matter: RWO can't mount on 2 nodes — ReadWriteMany (EFS, CephFS)
needed for shared data.

### StatefulSet storage

```yaml
volumeClaimTemplates:
- metadata: { name: data }
  spec:
    accessModes: [ReadWriteOnce]
    storageClassName: gp3
    resources: { requests: { storage: 10Gi } }
# Each pod gets data-<podname>-0, data-<podname>-1 PVCs
```

## Observability stack

### Metrics (Prometheus)

```yaml
# ServiceMonitor for Prometheus Operator
apiVersion: monitoring.coreos.com/v1
kind: ServiceMonitor
metadata: { name: web }
spec:
  selector: { matchLabels: { app: web } }
  endpoints:
  - port: metrics
    path: /metrics
```

Key metrics: pod CPU/memory vs requests, restart count, HPA replicas,
node capacity, etcd health.

### Logging

- **stdout only**: apps log to stdout, node agent (Fluent Bit/Promtail)
  collects → Loki/ELK. Never write log files inside containers.
- Structured JSON logs with pod_name, trace_id fields.
- `kubectl logs --previous` for crashed containers.

### Tracing

- OpenTelemetry → Jaeger/Tempo.
- Instrument at service boundaries; propagate trace context headers.

## Troubleshooting playbook

```bash
# Pod won't schedule
kubectl describe pod <pod> | grep -A5 Events
# → insufficient CPU/memory? node selector mismatch? taints?

# CrashLoopBackOff
kubectl logs <pod> --previous
# → app error? OOMKilled? liveness probe killing it?

# ImagePullBackOff
kubectl describe pod <pod> | grep -i image
# → wrong tag? missing imagePullSecret? private registry auth?

# Pending forever
kubectl get pods -o wide  # check node assignment
# → PVC not bound? resource quota? node affinity?
```

## Debugging tools

- `kubectl debug` ephemeral containers (no restart needed).
- `kubectl exec` for live inspection.
- Network policies blocking traffic → temporarily allow for debugging.
- Events are your best friend: `kubectl get events --sort-by=.lastTimestamp`.
