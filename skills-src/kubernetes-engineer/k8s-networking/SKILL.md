---
name: K8s Networking
description: Kubernetes networking: Services, Ingress, NetworkPolicy, DNS, and load balancing.
version: 1.0.0
author: Auralyne
tags: []
---

# K8s Networking

## Purpose
Route traffic correctly inside and into the cluster.

## Service types

```yaml
# ClusterIP — internal only (default)
# NodePort — expose on every node's port (debug only)
# LoadBalancer — cloud LB provisioned (AWS NLB/ALB, GCP LB)
# ExternalName — DNS CNAME to external service
```

```yaml
apiVersion: v1
kind: Service
metadata: { name: web }
spec:
  type: LoadBalancer
  selector: { app: web }
  ports:
  - port: 80
    targetPort: 8080
```

## Ingress

```yaml
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: web-ingress
  annotations:
    nginx.ingress.kubernetes.io/rate-limit: "100"
spec:
  ingressClassName: nginx
  tls:
  - hosts: [app.example.com]
    secretName: tls-secret
  rules:
  - host: app.example.com
    http:
      paths:
      - path: /api
        pathType: Prefix
        backend:
          service: { name: api, port: { number: 80 } }
      - path: /
        pathType: Prefix
        backend:
          service: { name: web, port: { number: 80 } }
```

Ingress controllers: nginx, traefik, AWS ALB, GCE — pick per cloud.

## NetworkPolicy — pod firewall

```yaml
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata: { name: default-deny }
spec:
  podSelector: {}
  policyTypes: [Ingress, Egress]
---
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata: { name: allow-web }
spec:
  podSelector: { matchLabels: { app: web } }
  ingress:
  - from:
    - podSelector: { matchLabels: { app: frontend } }
    ports: [{ port: 8080 }]
  egress:
  - to:
    - podSelector: { matchLabels: { app: api } }
    ports: [{ port: 80 }]
```

Default-deny + explicit allows = zero-trust inside cluster. Requires CNI
support (Calico, Cilium).

## DNS & service discovery

- `service-name.namespace.svc.cluster.local` → ClusterIP.
- Headless services (`clusterIP: None`) for StatefulSets — direct pod DNS.
- ExternalName for pointing at services outside cluster.

## Debugging

```bash
kubectl get svc,endpoints -n prod          # endpoints populated?
kubectl describe svc web -n prod           # events, selector match?
kubectl run debug --rm -it --image=nicolaka/netshoot -- /bin/bash
# then: curl web.default.svc.cluster.local
kubectl logs -n kube-system -l k8s-app=kube-dns  # DNS issues
```
