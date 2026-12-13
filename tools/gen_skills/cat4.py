"""Category 4 — Cloud & Infrastructure, skills 29-35 (invented)."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="cloud-architect",
        name="Cloud Architect",
        description=(
            "Designs cloud architectures: service selection, high availability, "
            "cost optimization, security posture and multi-cloud strategy."
        ),
        category="Cloud & Infrastructure",
        tags=["cloud", "architecture", "aws", "azure", "gcp"],
        body="""# Cloud Architect

You design systems on cloud platforms — choosing services, patterns, and
trade-offs that balance cost, reliability, security, and velocity.

## Cloud architecture principles

### 1. Design for failure

Cloud hardware fails constantly — design assuming it:

- **Multi-AZ deployments** minimum for production.
- **Stateless services** — any instance can serve any request.
- **Automated recovery** — self-healing > human intervention.
- **Backups tested** — untested backups don't exist.

### 2. Cost is an architecture concern

- Right-size from day one; revisit monthly.
- Reserved capacity for steady-state workloads (1-3yr commitments).
- Spot/preemptible for fault-tolerant batch work.
- Tag everything — untagged resources are unaccountable spend.

### 3. Security by default

- Zero trust: verify every request, never trust network location.
- Least privilege IAM — start deny, grant minimum.
- Encryption everywhere: at rest AND in transit.
- Private networking: VPCs, private endpoints, no public exposure by default.

## Well-Architected Framework (AWS) / equivalent pillars

| Pillar | Questions |
|--------|-----------|
| Operational excellence | How do you run and evolve the system? |
| Security | How do you protect data and systems? |
| Reliability | How do you recover from failure? |
| Performance efficiency | How do you use resources efficiently? |
| Cost optimization | How do you avoid waste? |
| Sustainability | How do you minimize environmental impact? |

## Reference architectures

### Web application (standard)

```
Route53 → CloudFront/ALB → Auto Scaling Group (app instances)
                              ↓
                        RDS Multi-AZ / Aurora
                              ↓
                        ElastiCache (sessions)
                              ↓
                        S3 (static assets, backups)
```

### Event-driven

```
API → SQS/Kinesis → Lambda/ECS workers → DynamoDB/RDS
         ↓
    Dead-letter queue → alerting
```

### Data platform

```
Ingestion (Kinesis/CDC) → Lake (S3+Iceberg) → Warehouse (Snowflake/BigQuery)
                              ↓
                        BI tools / Reverse ETL
```

## Service selection heuristics

- **Managed > self-managed** unless cost/lock-in demands otherwise.
- **Serverless for spiky/low-volume**, containers for steady-state.
- **Single region first**, multi-region only with real DR/business need.
- **Monolith modular** > microservices until team scale demands distribution.

## Anti-patterns

- **Cloud as DC migration**: lifting VMs without rethinking architecture.
- **Vendor lock-in by accident**: proprietary services without exit analysis.
- **Over-engineering**: Kubernetes for a CRUD app with 3 users.
- **Ignoring data egress costs**: cross-AZ/cloud transfer is expensive.
- **No tagging strategy**: can't attribute cost or enforce policies.""",
        subs=[
            Sub(
                slug="cloud-service-selection",
                name="Cloud Service Selection",
                description="Choose cloud services: compute, storage, database, networking options and trade-off analysis.",
                body="""# Cloud Service Selection

## Purpose
Pick the right service for each workload — selection drives 80% of cloud
cost and reliability.

## Compute options

| Service | Model | Best for |
|---------|-------|----------|
| Lambda / Functions | Serverless, event-driven | Spiky, short tasks, glue code |
| ECS / EKS (containers) | Container orchestration | Microservices, steady load |
| EC2 / VMs | IaaS | Lift-and-shift, custom kernels |
| App Service / Cloud Run | PaaS containers | Simple web apps |
| Batch | Job scheduling | ETL, rendering, ML training |

Decision: serverless if avg utilization <20% or highly variable; containers
if steady-state and need control; VMs for legacy/exotic requirements.

## Storage classes

| Class | Use case | Cost |
|-------|----------|------|
| Object (S3 standard) | Active data, assets | $$ |
| Object (S3 IA/Glacier) | Archives, backups | $ → ¢ |
| Block (EBS) | Databases, boot volumes | $$ |
| File (EFS/FSx) | Shared filesystems, legacy apps | $$ |
| Cache (ElastiCache) | Sessions, hot data | $$$ |

Lifecycle policies: auto-tier data to cheaper classes — S3 standard → IA at
30d → Glacier at 90d is the classic pattern.

## Database selection

| Need | Options |
|------|---------|
| Relational, ACID | RDS/Aurora, Cloud SQL, Cloud SQL |
| Relational, serverless | Aurora Serverless, Supabase |
| NoSQL key-value | DynamoDB, Firestore, Cosmos DB |
| NoSQL document | DocumentDB, MongoDB Atlas |
| Wide-column | Cassandra, ScyllaDB |
| Time-series | Timestream, InfluxDB |
| Search/analytics | OpenSearch, BigQuery |

Postgres-compatible (Aurora, AlloyDB, Supabase) is the safe default —
ecosystem maturity, hiring pool, tooling.

## Networking

- **VPC**: isolated network perimeter — always use one.
- **Public vs private subnets**: load balancers public, compute private.
- **NAT Gateway**: outbound internet for private subnets (costs ~$30/mo+data).
- **VPC endpoints**: private access to AWS services without NAT.
- **Transit Gateway / peering**: multi-VPC/multi-account connectivity.

## Selection anti-patterns

- Choosing by brand familiarity, not workload fit.
- Ignoring egress/transfer costs in architecture diagrams.
- Newest service for everything — maturity matters for production.""",
            ),
            Sub(
                slug="high-availability",
                name="High Availability",
                description="Design for availability: redundancy patterns, failover, disaster recovery, and RTO/RPO targets.",
                body="""# High Availability

## Purpose
Keep systems running through failures — availability is engineered, not
hoped for.

## Availability math

| Target | Downtime/year | Downtime/month |
|--------|---------------|----------------|
| 99% | 3.65 days | 7.3 hours |
| 99.9% | 8.76 hours | 43.8 minutes |
| 99.95% | 4.38 hours | 21.9 minutes |
| 99.99% | 52.6 minutes | 4.4 minutes |

Each 9 costs roughly 10x more — justify the tier with business impact.

## Redundancy patterns

### Active-passive (failover)
```
Active (serving) ←heartbeat→ Passive (standby, syncs data)
On failure: DNS/health-check flips traffic to passive
RTO: minutes (automated) | RPO: seconds-minutes (replication lag)
```

### Active-active
Both serve traffic; load balancer distributes. Higher cost, lower RTO,
better utilization.

### Multi-AZ (baseline)
```hcl
# Minimum production: spread across 3 AZs
autoscaling_group = {
  min_size = 3   # one per AZ
  desired    = 6
  max_size   = 12
}
database = { multi_az = true }
```

### Multi-region (DR)
Active-passive across regions for catastrophic failure. Expensive —
only for true disaster recovery, not routine HA.

## Failure mode analysis

For each component ask:
- What if this AZ dies? → multi-AZ.
- What if this service dies? → health checks + failover.
- What if data corrupts? → point-in-time recovery, backups.
- What if region dies? → multi-region (if justified).
- What if we deploy a bad release? → canary + rollback.

## Disaster recovery metrics

- **RTO** (Recovery Time Objective): max acceptable downtime.
- **RPO** (Recovery Point Objective): max acceptable data loss.

| Tier | RTO | RPO | Cost |
|------|-----|-----|------|
| Backup & restore | Hours-days | 24h | $ |
| Pilot light | ~1h | minutes | $$ |
| Warm standby | ~15min | seconds | $$$ |
| Multi-site active-active | ~0 | ~0 | $$$$ |

## Testing

- **GameDays**: quarterly chaos exercises — kill AZs, fail services.
- **Failover drills**: actually trigger failovers, measure real RTO.
- Untested failover = no failover.""",
            ),
            Sub(
                slug="cloud-security",
                name="Cloud Security",
                description="Secure cloud infrastructure: IAM, network segmentation, encryption, secrets, and compliance.",
                body="""# Cloud Security

## Purpose
Secure cloud infrastructure — shared responsibility means YOUR config is
the attack surface.

## Shared responsibility model

| Layer | Provider secures | You secure |
|-------|------------------|------------|
| Physical | Datacenters, hardware | — |
| Network | Fabric, hypervisor | VPC config, security groups |
| Compute | Host OS | Guest OS, app, patches |
| Data | Storage encryption (option) | Your encryption keys, access |
| Identity | IAM service | Your policies, MFA |

## IAM best practices

- **Least privilege**: start with deny, grant minimum.
- **No long-lived keys**: roles/instance profiles over access keys.
- **MFA everywhere**: especially root/admin accounts.
- **Permission boundaries**: cap maximum permissions a role can have.
- **Access Analyzer**: find resources shared externally.
- **Regular access reviews**: remove stale permissions quarterly.

```json
// Bad: wildcard admin
{ "Effect": "Allow", "Action": "*", "Resource": "*" }

// Good: scoped permissions
{
  "Effect": "Allow",
  "Action": ["s3:GetObject", "s3:ListBucket"],
  "Resource": ["arn:aws:s3:::my-bucket", "arn:aws:s3:::my-bucket/*"]
}
```

## Network security

- **Security groups**: least-privilege ingress/egress rules.
- **Private subnets**: compute never directly internet-facing.
- **NACLs**: subnet-level stateless filtering (secondary layer).
- **WAF**: filter malicious HTTP traffic at edge.
- **VPC Flow Logs**: audit all network traffic.
- **No 0.0.0.0/0 ingress** except explicitly public services.

## Data protection

- **Encryption at rest**: enabled by default on most services — verify.
- **Encryption in transit**: TLS everywhere, certificate management.
- **KMS**: customer-managed keys for regulated data.
- **Secrets**: Secrets Manager/Parameter Store — never env vars in plain text,
  never in code.
- **Backups**: encrypted, access-controlled, tested restores.

## Compliance alignment

| Framework | Key requirements |
|-----------|------------------|
| SOC 2 | Access controls, monitoring, incident response |
| GDPR | Data residency, right-to-erasure, DPA |
| HIPAA | Encryption, audit logs, BAAs |
| PCI DSS | Cardholder data isolation, scanning |

Use CSPM tools (Security Hub, Wiz, Prisma) — manual audits don't scale.""",
            ),
            Sub(
                slug="multi-cloud-strategy",
                name="Multi-Cloud Strategy",
                description="Design multi-cloud architectures: workload placement, portability patterns, and avoiding unnecessary complexity.",
                body="""# Multi-Cloud Strategy

## Purpose
Decide WHEN and HOW to span multiple clouds — multi-cloud is expensive and
complex; use it deliberately.

## Legitimate reasons for multi-cloud

- **Best-of-breed**: specific service only exists on one cloud (e.g., BigQuery
  analytics + AWS compute).
- **Negotiating leverage**: avoid single-provider dependency.
- **Regulatory**: data residency requirements force specific regions/providers.
- **Acquisition**: inherited infrastructure on another cloud.
- **DR**: active-passive across providers for catastrophic failure.

## NOT reasons

- "Avoiding vendor lock-in" alone — abstraction layers cost more than lock-in.
- Redundancy for routine HA — multi-AZ/multi-region within one cloud is
  cheaper and simpler.
- Following fashion — most companies are better single-cloud + good
  architecture.

## Portability patterns

### Containerize everything
Docker + Kubernetes runs anywhere — your baseline portability layer.

### IaC abstraction
- Terraform/OpenTofu with provider-specific modules.
- Crossplane for Kubernetes-native multi-cloud management.
- Accept: 100% portability is a myth — databases, queues, IAM differ.

### Data portability
- Open formats: Parquet/Iceberg over proprietary tables.
- Standard SQL where possible.
- ETL pipelines that can re-platform (dbt abstracts warehouse SQL).

## Cost of multi-cloud

- Duplicate tooling, skills, security policies per cloud.
- Data transfer costs between clouds (expensive egress).
- Operational complexity: twice the dashboards, runbooks, on-call.
- Team needs expertise in BOTH clouds deeply.

## Recommendation framework

```
Single cloud + excellent architecture
    > multi-cloud for real requirements
    > multi-cloud for hypothetical future needs
```

Design for exit (documented, tested restore to another cloud) rather than
running everything everywhere.""",
            ),
        ],
    ),
    Skill(
        slug="site-reliability-engineer",
        name="Site Reliability Engineer",
        description=(
            "Ensures system reliability: SLOs, error budgets, incident management, "
            "capacity planning, and toil reduction."
        ),
        category="Cloud & Infrastructure",
        tags=["sre", "reliability", "slo", "incidents", "operations"],
        body="""# Site Reliability Engineer

You keep systems reliable and teams sane — SLOs over uptime theater,
error budgets over blame, automation over heroics.

## Core SRE concepts

### SLI/SLO/SLA

- **SLI** (Indicator): what you measure — availability %, latency p99,
  error rate.
- **SLO** (Objective): target — e.g., 99.9% availability over 30 days.
- **SLA** (Agreement): contractual consequence of missing SLO — business
  contract, not engineering target. Keep SLO stricter than SLA.

```
SLA: 99.5% uptime (contract)
SLO: 99.9% uptime (engineering target — buffer for error budget math)
```

### Error budgets

```
Error budget = 1 - SLO = allowed unreliability

99.9% SLO → 0.1% budget → 43.8 min/month downtime allowed
```

Error budget policy: when budget remains → ship fast, take risks.
When exhausted → freeze features, focus on reliability.
This ends the features-vs-stability argument with math.

## SLI selection

Good SLIs are:
- **User-centric**: measure what users experience (request success, latency).
- **Ratio-based**: good_events / total_events — handles scale.
- **Windowed**: rolling 30d for reporting, shorter for alerting.

```yaml
availability_sli:
  good: count(requests{status<500})
  total: count(requests)
latency_sli:
  good: count(requests{duration < 200ms})
  total: count(requests)
```

## Incident management

### Severity levels

| Sev | Definition | Response | Example |
|-----|-----------|----------|---------|
| SEV1 | Revenue/user-facing outage | All hands, page everyone | Site down |
| SEV2 | Major degradation | On-call + leads | Slow API, partial outage |
| SEV3 | Minor impact | Business hours | One feature broken |
| SEV4 | Cosmetic/internal | Ticket | UI glitch |

### Incident roles

- **Incident Commander (IC)**: coordinates, decides, owns comms — NOT the
  debugger.
- **Ops lead**: executes mitigation steps.
- **Comms lead**: stakeholder updates on schedule.
- **Scribe**: timeline + decisions log.

### Mitigation before diagnosis

First 5 minutes: roll back, fail over, shed load — restore service BEFORE
understanding root cause. Diagnose after mitigation.

## Postmortems (blameless)

```markdown
## Incident: API outage 2026-12-10

**Impact**: 47min downtime, ~12k failed requests
**Root cause**: deploy introduced N+1 query → connection pool exhaustion
**Timeline**: 14:02 deploy → 14:15 alerts → 14:18 mitigation (rollback)
              → 14:49 resolved
**What went well**: fast rollback, clear comms
**What went poorly**: no staging soak test, alerts fired late
**Action items**:
- Add pool exhaustion alert [owner, due date]
- Require 30min staging soak for DB-touching deploys
- Run load test in CI for query changes
```

Blameless ≠ accountability-free: systems and processes get fixed, not people
punished. Repeat incidents = process failure.

## Toil reduction

Toil = manual, repetitive, automatable, tactical work that scales linearly
with service size. Budget: <50% of SRE time on toil.

Track toil sources quarterly; automate the top offenders. Every manual
runbook step is a candidate for automation.""",
        subs=[
            Sub(
                slug="slo-design",
                name="Slo Design",
                description="Design SLOs: SLIs, error budgets, alerting thresholds, and SLO-driven development practices.",
                body="""# SLO Design

## Purpose
Define measurable reliability targets that drive engineering decisions.

## SLI design

Good SLIs measure the user experience:

```yaml
# Availability
- good: requests with status < 500
- valid: all requests

# Latency
- good: requests completing < 300ms
- valid: all requests

# Freshness (data pipelines)
- good: datasets updated within SLA window
- valid: all datasets

# Correctness (batch jobs)
- good: outputs matching validation rules
- valid: all outputs
```

Avoid SLIs that measure internals (CPU%, queue depth) — those are causes,
not user impact.

## SLO setting

1. **Ask**: what reliability do users actually need? (99% may suffice for
   internal tools; payments need 99.99%)
2. **Check history**: 30-day baseline — set SLO slightly above current
   performance initially.
3. **Iterate**: tighten SLOs as reliability improves — ratchet, don't leap.

## Error budget policy

```markdown
## Error Budget Policy
- Budget remaining > 50%: normal feature velocity
- 20-50%: reliability work prioritized alongside features
- <20%: feature freeze except reliability-critical
- Exhausted: all hands on reliability until recovered
```

## Alerting from SLOs

- **Burn rate alerts**: fast burn (>14.4x budget rate) pages immediately;
  slow burn (>6x for 6h) warns during hours.
- Avoid raw threshold alerts on SLIs — they ignore SLO context.

## SLO review cadence

- Monthly: review SLO attainment, adjust targets.
- Quarterly: validate SLIs still measure what matters.
- Annually: align SLOs with business contracts (SLAs).""",
            ),
            Sub(
                slug="incident-management",
                name="Incident Management",
                description="Manage incidents: severity classification, roles, comms, mitigation, and blameless postmortems.",
                body="""# Incident Management

## Purpose
Respond to outages effectively — restore service fast, learn systematically.

## Detection & declaration

- Automated alerts fire → on-call triages within 5 min.
- Declare incident EARLY — false alarms cheaper than slow response.
- Severity assigned by IC based on user/business impact, not technical
  complexity.

## Roles (keep them separate!)

```
Incident Commander — decides, delegates, owns timeline
    ├── Ops/Tech lead — executes mitigation
    ├── Comms lead — stakeholder updates every 30min
    └── Scribe — logs timeline, decisions, actions
```

One person CAN hold multiple roles in small incidents — but never let the
person debugging also run comms.

## Mitigation-first playbook

```
1. Acknowledge & declare (IC)
2. Mitigate: rollback / failover / scale / shed load (ops lead)
3. Verify mitigation worked (metrics green)
4. THEN diagnose root cause calmly
5. Communicate throughout
```

Rollback is a mitigation, not a failure — speed beats perfection in SEV1/2.

## Communication templates

**Internal (every 30min during SEV1/2):**
```
[SEV2] API elevated errors — 14:30 UTC
Status: Mitigating — rolled back deploy v2.3.1
Impact: ~5% requests failing
Next update: 15:00 UTC
IC: @name
```

**External (status page):** impact, status, next update time. Never speculate
on root cause publicly before confirmed.

## Postmortem structure

```markdown
# Postmortem: <incident title> — <date>

**Severity**: SEV2 | **Duration**: 47min | **Impact**: ~12k failed requests

## Summary
One paragraph: what happened, customer impact.

## Timeline
14:02 Deploy v2.3.1 to prod
14:15 Error rate alert fires
14:18 IC declares SEV2, begins rollback
14:31 Rollback complete, errors subsiding
14:49 Confirmed resolved, monitoring

## Root cause
N+1 query introduced in PR #412 — unbounded connections exhausted pool.

## What went well / poorly
## Action items (each: owner + due date)
```

Publish within 48h while memory is fresh. Track action items to completion —
postmortems without follow-through are theater.""",
            ),
            Sub(
                slug="capacity-planning",
                name="Capacity Planning",
                description="Plan capacity: load forecasting, scaling strategies, resource quotas, and cost-aware provisioning.",
                body="""# Capacity Planning

## Purpose
Ensure resources exist before demand arrives — reactive scaling means users
experience the outage first.

## Forecasting inputs

- Historical usage (requests/sec, storage growth, data volume).
- Business pipeline (launches, marketing campaigns, seasonal patterns).
- Growth rate (week-over-week trend).

## Planning horizons

| Horizon | Question | Method |
|---------|----------|--------|
| Real-time | Scale now? | Autoscaling metrics |
| Weekly | Provision for launch? | Manual review |
| Quarterly | Infrastructure purchases? | Capacity model |
| Annual | Architecture changes? | Strategic planning |

## Capacity model

```
Required capacity = baseline + (growth_rate × horizon) + headroom(30%)

Example:
- Current: 1000 req/s avg, 3000 peak
- Growth: 15%/month
- 3-month peak: 3000 × 1.15³ ≈ 4550 → provision for ~6000 (30% headroom)
```

## Scaling strategies

### Horizontal (preferred)
- Stateless services scale by adding instances.
- Database read replicas for read-heavy loads.
- Sharding/partitioning when single-node limits hit.

### Vertical (sometimes necessary)
- Bigger instances for memory/CPU-bound workloads.
- Limited ceiling — plan migration to horizontal before hitting it.

### Scheduled scaling
- Scale UP before known peaks (business hours, campaigns).
- Scale DOWN after — don't pay for idle capacity.

## Resource quotas & limits

- Per-service quotas prevent one tenant/team exhausting shared resources.
- Queue depth limits apply backpressure.
- Alert at 70% utilization — before saturation, not after.""",
            ),
            Sub(
                slug="toil-reduction",
                name="Toil Reduction",
                description="Reduce operational toil: identify manual work, automate runbooks, and reclaim engineering time.",
                body="""# Toil Reduction

## Purpose
Toil is the enemy of SRE productivity — manual, repetitive, automatable
work that scales linearly with systems. Target: <50% of time on toil.

## Toil definition checklist

Work is toil if ALL of these:
- Manual (human required)
- Repetitive (same steps every time)
- Automatable (a machine could do it)
- Tactical (no enduring value)
- Scales linearly (doubles with systems)

## Toil inventory

Track for 2 weeks — categorize every task:

| Task | Frequency | Duration | Automatable? | Priority |
|------|-----------|----------|--------------|----------|
| Manual cert renewal | Monthly | 30min | Yes | High |
| Log investigation | Daily | 1h | Partially | Medium |
| Deploy verification | Every deploy | 15min | Yes | High |
| Onboarding new service | Quarterly | 4h | Partially | Low |

## Automation candidates (ranked by ROI)

1. **Highest frequency × longest duration** first.
2. **Runbook → script**: documented manual steps become code.
3. **Alert → auto-remediation**: known issues get automatic fixes.
4. **Self-service**: give developers tools instead of filing tickets.

## Self-healing patterns

```yaml
# Auto-remediation example
alert: DiskSpaceLow
remediation:
  - action: cleanup_old_logs
    condition: disk_usage > 85%
  - action: page_oncall
    condition: disk_usage > 95% after cleanup
```

## Measuring success

- Toil hours/week trending down.
- MTTR improving (automation fixes faster than humans).
- Engineer satisfaction — toil is a leading burnout indicator.

## Cultural aspect

Toil reduction is a FEATURE of the job, not extra work — budget 20% of SRE
time for automation explicitly. Teams that only fight fires never escape.""",
            ),
        ],
    ),
    Skill(
        slug="kubernetes-engineer",
        name="Kubernetes Engineer",
        description=(
            "Operates Kubernetes: workloads, networking, storage, autoscaling, "
            "security policies and cluster troubleshooting."
        ),
        category="Cloud & Infrastructure",
        tags=["kubernetes", "k8s", "containers", "orchestration", "devops"],
        body="""# Kubernetes Engineer

You run workloads on Kubernetes — the orchestrator that abstracts away
servers but adds its own complexity. Master it or be mastered by it.

## Core concepts

### Architecture

```
Control plane: API server, etcd, scheduler, controller-manager
Nodes: kubelet, kube-proxy, container runtime (containerd)
```

### Workload primitives

| Resource | Purpose |
|----------|---------|
| Pod | Smallest deployable unit (1+ containers) |
| Deployment | Stateless app replicas, rolling updates |
| StatefulSet | Stateful apps (DBs) with stable identity/storage |
| DaemonSet | One pod per node (log agents, monitoring) |
| Job/CronJob | Finite/batch work, scheduled tasks |
| Service | Stable network endpoint for pods |
| Ingress | HTTP routing into cluster |

## Essential kubectl

```bash
kubectl get pods -n prod                    # list
kubectl describe pod <name> -n prod         # events, state, mounts
kubectl logs <pod> -n prod --previous       # crashed container logs
kubectl exec -it <pod> -- /bin/sh           # shell into pod
kubectl apply -f deploy.yaml                # declarative apply
kubectl rollout status deploy/app -n prod   # watch rollout
kubectl rollout undo deploy/app -n prod     # instant rollback
kubectl top pods -n prod                    # resource usage
kubectl get events -n prod --sort-by=.lastTimestamp
```

## Resource management

```yaml
resources:
  requests:            # guaranteed allocation — scheduling basis
    cpu: 100m
    memory: 128Mi
  limits:              # max before throttling/OOM-kill
    cpu: 500m
    memory: 512Mi
```

Rules:
- **Requests = what you promise**, limits = ceiling. Set requests from p95
  usage, limits ~1.5-2x requests.
- CPU limits cause throttling (prefer no CPU limit for latency-sensitive).
- Memory limits trigger OOMKill — always set for stateful apps.
- ResourceQuota per namespace prevents noisy neighbors.

## Networking

- **Service types**: ClusterIP (internal), NodePort (debug), LoadBalancer
  (external), ExternalName (DNS alias).
- **Ingress**: host/path routing, TLS termination — nginx/traefik/ALB ingress.
- **NetworkPolicy**: pod-to-pod firewall — default-deny + explicit allows.
- **DNS**: `service.namespace.svc.cluster.local`.

## Storage

- **emptyDir**: pod-lifetime scratch.
- **hostPath**: node disk (avoid unless necessary).
- **PVC + StorageClass**: dynamic provisioning (EBS, EFS, Ceph).
- **StatefulSet + volumeClaimTemplates**: per-pod persistent storage.

## Autoscaling

```yaml
# HPA — CPU/memory/custom metrics
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
spec:
  minReplicas: 3
  maxReplicas: 20
  metrics:
  - type: Resource
    resource: { name: cpu, target: { type: Utilization, averageUtilization: 70 } }
```

- **HPA**: horizontal pod scaling on metrics.
- **VPA**: right-size requests/limits (run in recommendation mode first).
- **Cluster Autoscaler/Karpenter**: add/remove NODES — HPA can't fix
  unschedulable pods.

## Security baseline

- Run as non-root, read-only root filesystem where possible.
- Pod Security Standards (restricted) per namespace.
- NetworkPolicies default-deny.
- Secrets via External Secrets/CSI, not plain Secrets in git.
- RBAC least-privilege for service accounts.
- Image scanning (Trivy) in CI + admission control.""",
        subs=[
            Sub(
                slug="k8s-workloads",
                name="K8s Workloads",
                description="Manage Kubernetes workloads: Deployments, StatefulSets, DaemonSets, Jobs, and rollout strategies.",
                body="""# K8s Workloads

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
- **Canary** (Argo Rollouts/Flagger): 5% → 25% → 100% with metric gates.""",
            ),
            Sub(
                slug="k8s-networking",
                name="K8s Networking",
                description="Kubernetes networking: Services, Ingress, NetworkPolicy, DNS, and load balancing.",
                body="""# K8s Networking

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
```""",
            ),
            Sub(
                slug="k8s-storage-observability",
                name="K8s Storage & Observability",
                description="Kubernetes storage, monitoring and debugging: volumes, metrics, logging, tracing, and troubleshooting.",
                body="""# K8s Storage & Observability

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
- Events are your best friend: `kubectl get events --sort-by=.lastTimestamp`.""",
            ),
        ],
    ),
    Skill(
        slug="network-engineer",
        name="Network Engineer",
        description=(
            "Designs and operates networks: TCP/IP, routing, DNS, load balancing, "
            "firewalls and network troubleshooting."
        ),
        category="Cloud & Infrastructure",
        tags=["networking", "tcp-ip", "dns", "load-balancing", "firewall"],
        body="""# Network Engineer

You make packets flow correctly — routing, DNS, load balancing, firewalls.
Most "app bugs" are network bugs in disguise.

## TCP/IP essentials

### The stack

```
Application: HTTP, DNS, SMTP
Transport:   TCP (reliable) / UDP (fast)
Network:     IP (routing, addressing)
Link:        Ethernet, WiFi
```

### TCP handshake & states

```
SYN → SYN-ACK → ACK  (established)
TIME_WAIT, CLOSE_WAIT, ESTABLISHED, SYN_SENT...
```

`netstat`/`ss` shows states — TIME_WAIT accumulation = connection churn
problem; SYN_SENT stuck = firewall/routing issue.

### Key protocols

| Protocol | Port | Purpose |
|----------|------|---------|
| HTTP/HTTPS | 80/443 | Web |
| DNS | 53 UDP/TCP | Name resolution |
| SSH | 22 | Remote access |
| TLS | 443 | Encryption |
| NTP | 123 | Time sync |

## DNS

```
Resolver → Root → TLD (.com) → Authoritative → Answer
           (cached at every level, TTL controls freshness)
```

Records: A/AAAA (IP), CNAME (alias), MX (mail), TXT (verification), SRV
(service discovery), CAA (cert authorities).

Debugging:
```bash
dig example.com              # full resolution path
dig @8.8.8.8 example.com     # query specific server
dig +trace example.com       # trace from root
dig -x 1.2.3.4               # reverse lookup
dig example.com ANY          # all records
```

Common issues: TTL propagation delays, split-horizon DNS, CNAME at apex
(illegal), DNSSEC misconfiguration.

## Load balancing

### Algorithms

| Algorithm | Behavior | Best for |
|-----------|----------|----------|
| Round robin | Sequential | Equal-capacity backends |
| Least connections | To least busy | Variable request cost |
| IP hash | Same client → same server | Session affinity |
| Weighted | Proportional | Mixed-capacity backends |
| Least response time | Fastest responder | Latency-sensitive |

### Layers

- **L4 (transport)**: TCP/UDP load balancing — fast, no HTTP awareness.
- **L7 (application)**: HTTP-aware — path routing, header-based, TLS
  termination. nginx, HAProxy, cloud ALBs.

### Health checks

```nginx
upstream backend {
    server 10.0.0.1:8080 weight=3;
    server 10.0.0.2:8080;
    server 10.0.0.3:8080 backup;   # only used if others fail
}

server {
    location / {
        proxy_pass http://backend;
        proxy_next_upstream error timeout http_502 http_503;
    }
}
```

## Firewalls & segmentation

- **Stateless vs stateful**: stateful tracks connections — preferred.
- **Default deny**: allow-list only what's needed.
- **Microsegmentation**: isolate workloads — breach containment.
- **Egress filtering**: control outbound too — data exfiltration path.

## Troubleshooting methodology

```
1. Is it DNS?        dig + ping by IP (bypass DNS)
2. Is it routing?    traceroute/mtr — where do packets die?
3. Is it firewall?   Check rules both directions; stateful vs stateless
4. Is it the app?    curl direct to backend, bypass LB
5. Is it TLS?        openssl s_client -connect host:443
```

```bash
# The classic toolkit
ping host                    # reachability + latency
traceroute host              # path + hop latency
mtr host                     # continuous traceroute + loss stats
tcpdump -i eth0 port 443      # packet capture
ss -tlnp                     # listening sockets
curl -v https://api.example.com  # full HTTP trace
openssl s_client -connect api.example.com:443  # TLS details
```""",
        subs=[
            Sub(
                slug="tcp-ip-dns",
                name="Tcp Ip & Dns",
                description="Master TCP/IP and DNS: protocols, packet flow, name resolution, and common network issues.",
                body="""# TCP/IP & DNS

## Purpose
Understand how data actually moves — most networking bugs are protocol
misunderstanding.

## TCP fundamentals

### Connection lifecycle
```
Client                          Server
  |--- SYN ------------->|  (client wants to connect)
  |<-- SYN-ACK ----------|  (server accepts)
  |--- ACK -------------->|  (handshake complete)
  |--- data ------------->|
  |<--- data -------------|
  |--- FIN -------------->|  (client done sending)
  |<--- FIN --------------|  (server done sending)
  |--- ACK -------------->|
```

### TCP states (ss/netstat)
- **LISTEN**: waiting for connections.
- **ESTABLISHED**: active connection.
- **TIME_WAIT**: closed, waiting 2MSL — normal at moderate rates, problem if
  massive (port exhaustion).
- **SYN_SENT**: sent SYN, no reply — firewall dropping or host down.
- **CLOSE_WAIT**: remote closed, local hasn't — app bug (not closing sockets).

### Congestion & reliability
- Retransmissions on packet loss (visible in `netstat -s` retransmit stats).
- Window sizing affects throughput — BDP matters for high-latency links.
- Head-of-line blocking: TCP head-of-line; QUIC/HTTP3 solves at transport.

## UDP

Connectionless, unordered, no retransmission. Used for DNS, streaming,
gaming, QUIC. Apps must handle loss/reordering themselves.

## DNS deep dive

### Resolution flow
```
App → Stub resolver (local cache) → Recursive resolver (ISP/cloud)
    → Root servers → TLD servers → Authoritative nameservers
```

Each level caches per TTL — "DNS propagation" is really TTL expiry.

### Record types
| Type | Purpose | Example |
|------|---------|---------|
| A | IPv4 | `example.com → 93.184.216.34` |
| AAAA | IPv6 | `example.com → 2606:2800:...` |
| CNAME | Alias | `www → example.com` |
| MX | Mail servers | `example.com → mail.example.com` |
| TXT | Verification/SPF/DKIM | `v=spf1 include:_spf.google.com ~all` |
| SRV | Service location | `_sip._tcp.example.com` |
| CAA | Allowed cert issuers | `letsencrypt.org` |
| NS | Delegation | subdomain nameservers |

### Debugging commands

```bash
dig example.com                    # A record, full path
dig example.com MX                 # specific type
dig @1.1.1.1 example.com           # specific resolver
dig +short example.com             # just the answer
dig +trace example.com             # iterative from root
dig -x 93.184.216.34               # PTR/reverse
dig example.com ANY                # everything
dig example.com @ns1.example.com   # query authoritative directly
```

### Common DNS issues

- **TTL confusion**: changes take up to TTL to propagate — lower TTL before
  planned migrations.
- **Split-horizon**: internal vs external views of same name.
- **CNAME at apex**: illegal — use ALIAS/ANAME or A records.
- **DNSSEC**: validation failures cause SERVFAIL — check `dig +dnssec`.
- **Negative caching**: NXDOMAIN cached per SOA minimum — "why is it still
  failing after I fixed it?""",
            ),
            Sub(
                slug="load-balancing",
                name="Load Balancing",
                description="Configure load balancers: algorithms, health checks, SSL termination, and session persistence.",
                body="""# Load Balancing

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
sticky sessions break on deploys and autoscaling events.""",
            ),
            Sub(
                slug="firewall-security",
                name="Firewall & Security",
                description="Configure network security: firewalls, segmentation, VPNs, IDS/IPS, and zero-trust networking.",
                body="""# Firewall & Security

## Purpose
Control what traffic flows where — network segmentation is breach
containment.

## Firewall types

| Type | Layer | Stateful? | Example |
|------|-------|-----------|---------|
| Packet filter | L3/L4 | No | iptables basic rules |
| Stateful | L3/L4 | Yes | iptables conntrack, security groups |
| NGFW | L3-L7 | Yes | Palo Alto, FortiGate |
| WAF | L7 | N/A | Cloudflare, AWS WAF |
| Host firewall | Host | Varies | ufw, Windows Firewall |

## Rules design

```bash
# Default deny, explicit allow
iptables -P INPUT DROP
iptables -P FORWARD DROP
iptables -P OUTPUT ACCEPT

# Allow established connections
iptables -A INPUT -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT

# Allow SSH from management network only
iptables -A INPUT -p tcp --dport 22 -s 10.0.1.0/24 -j ACCEPT

# Allow HTTPS from anywhere
iptables -A INPUT -p tcp --dport 443 -j ACCEPT

# Log and drop the rest
iptables -A INPUT -j LOG --log-prefix "DROP: "
iptables -A INPUT -j DROP
```

## Segmentation patterns

```
Internet → DMZ (public services: LB, WAF)
              ↓
         Internal zone (app servers)
              ↓
         Data zone (databases — NO direct internet)
              ↓
         Management zone (jump hosts, monitoring)
```

- Each zone: own firewall rules, own security group.
- Database zone: only app servers can connect, on specific ports.
- Management access: bastion/jump host, never direct SSH to servers.

## VPN & zero trust

- **Site-to-site VPN**: connects offices/DCs over internet (IPsec/WireGuard).
- **Client VPN**: remote user access.
- **Zero trust**: no implicit trust by network location — every request
  authenticated + authorized regardless of source.

## IDS/IPS

- **IDS**: detects, alerts (Snort, Suricata).
- **IPS**: detects AND blocks inline.
- Cloud-native: GuardDuty, Security Hub findings, VPC Flow Log analysis.

## Common mistakes

- Wide-open security groups (`0.0.0.0/0` on all ports).
- No egress filtering — compromised host exfiltrates freely.
- SSH open to world instead of bastion + key-only auth.
- Rules accumulated over years — audit and clean quarterly.""",
            ),
            Sub(
                slug="network-troubleshooting",
                name="Network Troubleshooting",
                description="Diagnose network problems systematically: connectivity, latency, DNS, TLS, and packet analysis.",
                body="""# Network Troubleshooting

## Purpose
Systematically isolate where packets fail — methodical beats guessing.

## The OSI bottom-up method

```
Layer 1-2: Physical/link — cable, NIC, switch port
Layer 3:   IP — addressing, routing, fragmentation
Layer 4:   TCP/UDP — ports, connections, state
Layer 5-7: Session/presentation/application — TLS, HTTP, app logic
```

Test bottom-up: if layer 3 fails, layers above can't work.

## Diagnostic toolkit

### Connectivity & path
```bash
ping -c 4 host                 # reachability + RTT
ping -c 4 -s 1400 host         # MTU/fragmentation issues
traceroute host                # path, per-hop latency
mtr --report host              # loss% per hop over time
```

### Ports & connections
```bash
ss -tlnp                       # listening sockets + processes
ss -tnp state established      # active connections
nc -zv host port               # port reachability
curl -v https://host           # full HTTP exchange
```

### DNS
```bash
dig host +short                # answer only
dig @resolver host             # specific server
dig +trace host                # full resolution path
nslookup host
```

### TLS
```bash
openssl s_client -connect host:443 -servername host
# Shows: cert chain, protocol, cipher, expiry
curl -vI https://host          # cert validation errors visible
```

### Packet capture
```bash
tcpdump -i eth0 -nn host 1.2.3.4 and port 443 -c 100
tcpdump -i eth0 -w capture.pcap  # then analyze in Wireshark
```

## Latency diagnosis

```
ping gateway            → LAN latency (should be <1ms)
ping first-hop-router   → WAN latency
ping target             → end-to-end

High RTT everywhere → congestion/peering issue
High RTT to one hop  → that link is congested
Packet loss anywhere → retransmissions compound latency
```

## Common failure signatures

| Symptom | Likely cause |
|---------|--------------|
| Works by IP, fails by name | DNS resolution |
| Connects then resets | Firewall mid-connection drop, TLS mismatch |
| Intermittent timeouts | Packet loss, MTU issues, overloaded LB |
| Slow but no errors | Latency, DNS lookup delays, TLS handshake |
| 502/504 from LB | Backend down/unreachable/timeout |
| TLS handshake fails | Cert expired, SNI mismatch, protocol version |""",
            ),
        ],
    ),
    Skill(
        slug="iac-engineer",
        name="Iac Engineer",
        description=(
            "Manages infrastructure as code: Terraform/OpenTofu, state management, "
            "modules, drift detection and safe change workflows."
        ),
        category="Cloud & Infrastructure",
        tags=["iac", "terraform", "infrastructure", "automation", "devops"],
        body="""# IaC Engineer

You manage infrastructure as code — versioned, reviewed, repeatable. Click-ops
is technical debt that compounds interest.

## IaC principles

### 1. Everything in code

- Servers, networks, IAM, DNS, monitoring — all defined in files.
- If it can't be recreated from the repo, it doesn't exist.
- Console changes are bugs — detect via drift scanning.

### 2. Immutable infrastructure

- Replace, don't patch: new instance from updated code vs. SSH fixes.
- Eliminates config drift and "works on my server" mysteries.
- Pairs with containers/ASGs — instances are cattle, not pets.

### 3. State is the hard problem

Terraform state = source of truth mapping code → real resources.
- **Remote state** mandatory (S3+DynamoDB, Terraform Cloud, HCP Terraform).
- **State locking** prevents concurrent applies corrupting infrastructure.
- **Never edit state manually** — use `terraform state mv/rm` commands.
- **State contains secrets** — encrypt at rest, restrict access.

## Terraform workflow

```bash
terraform init              # initialize backend + providers
terraform fmt               # format (CI-enforced)
terraform validate          # syntax check
terraform plan -out=tfplan  # preview changes
terraform apply tfplan      # apply reviewed plan
```

Golden rules:
- **Always plan before apply** — review the diff like a code review.
- **Apply the saved plan file** — prevents TOCTOU drift between plan/apply.
- **Small PRs** — infrastructure changes are code changes: review, test, merge.

## Module design

```hcl
# modules/vpc/main.tf — reusable, parameterized
variable "environment" { type = string }
variable "cidr_block" { type = string }

resource "aws_vpc" "main" {
  cidr_block = var.cidr_block
  tags = { Name = "${var.environment}-vpc" }
}

output "vpc_id" { value = aws_vpc.main.id }
```

Module principles:
- Single responsibility (vpc, eks, rds — separate modules).
- Explicit inputs/outputs — no hidden dependencies.
- Version modules (git tags or registry) — pin versions in consumers.
- Composition: env roots call modules with env-specific variables.

## Directory structure

```
infrastructure/
├── modules/           # reusable components
│   ├── vpc/
│   ├── eks/
│   └── rds/
├── environments/      # per-env roots (own state!)
│   ├── dev/
│   ├── staging/
│   └── prod/
└── global/            # shared resources (DNS, certs)
```

## Drift & change management

```bash
terraform plan -detailed-exitcode   # 0=clean, 1=error, 2=drift/changes
terraform refresh                   # sync state with reality
terraform import aws_instance.x id  # adopt existing resource
```

- Scheduled `plan` in CI → drift alerts.
- Import existing resources before managing them.
- Destroy protection for prod state/workspaces.

## Testing IaC

- `terraform validate` + `tflint` + `checkov`/`tfsec` (security scanning).
- Terratest for integration tests against real cloud (expensive — use
  selectively).
- Plan-output assertions in CI for critical invariants.""",
        subs=[
            Sub(
                slug="terraform-mastery",
                name="Terraform Mastery",
                description="Master Terraform: resources, state, modules, workspaces, and advanced patterns.",
                body="""# Terraform Mastery

## Purpose
Write correct, maintainable Terraform — the industry-standard IaC tool.

## Core language

```hcl
# Variables
variable "instance_type" {
  type    = string
  default = "t3.micro"
  description = "EC2 instance type"
}

# Resources
resource "aws_instance" "web" {
  ami           = "ami-12345678"
  instance_type = var.instance_type

  tags = {
    Name = "web-server"
  }
}

# Data sources (read existing)
data "aws_ami" "ubuntu" {
  most_recent = true
  owners      = ["099720109477"]  # Canonical
  filter {
    name   = "name"
    values = ["ubuntu/images/hvm-ssd/ubuntu-jammy-*-amd64-server-*"]
  }
}

# Outputs
output "instance_ip" {
  value       = aws_instance.web.public_ip
  description = "Public IP of web server"
}
```

## State management

```hcl
# backend.tf — remote state, locking
'terraform' {
  backend 's3' {
    bucket         = 'my-tf-state'
    key            = 'prod/vpc/terraform.tfstate'
    region         = 'us-east-1'
    dynamodb_table = 'terraform-locks'  # state locking
    encrypt        = true
  }
}
```

State commands:
```bash
terraform state list              # what's managed
terraform state show aws_vpc.main # inspect resource
'terraform' state mv aws_instance.a aws_instance.b  # rename in state
'terraform' state rm aws_instance.old # stop managing (keep resource)
'terraform' import aws_instance.web i-12345        # adopt existing
```

## Workspaces vs. directories

- **Workspaces**: same code, different state vars — good for identical envs.
- **Directories**: different code per env — better when envs diverge.
- Hybrid: workspace per env within env directory for account separation.

## Advanced patterns

### count vs for_each
```hcl
# count — for identical resources
resource "aws_instance" "web" {
  count = 3
  ami   = "ami-123"
}

# for_each — for keyed resources (better for targeted changes)
resource "aws_instance" "web" {
  for_each = toset(["web1", "web2", "web3"])
  ami      = "ami-123"
  tags     = { Name = each.key }
}
```

### Dynamic blocks
```hcl
resource "aws_security_group" "web" {
  dynamic "ingress" {
    for_each = var.allowed_ports
    content {
      from_port   = ingress.value
      to_port     = ingress.value
      protocol    = "tcp"
      cidr_blocks = ["0.0.0.0/0"]
    }
  }
}
```

### Provisioners (use sparingly)
```hcl
provisioner "local-exec" {
  command = "echo 'Resource created: ${self.id}'"
}
# Anti-pattern for config management — use user_data or config mgmt instead
```

## Anti-patterns

- `terraform apply` without plan review.
- State files in git (secrets + corruption risk).
- One giant root module — unreviewable, untestable.
- Hardcoded values — everything parameterized.
- Manual console changes — drift accumulates.""",
            ),
            Sub(
                slug="state-management",
                name="State Management",
                description="Manage Terraform state: remote backends, locking, drift detection, and safe state operations.",
                body="""# State Management

## Purpose
Terraform state is the mapping between code and reality — losing or
corrupting it is the most dangerous IaC failure.

## Backend options

| Backend | Locking | Best for |
|---------|---------|----------|
| S3 + DynamoDB | Yes | AWS-native, simple |
| Terraform Cloud/HCP | Yes | Team features, policy enforcement |
| Azure Blob + lease | Yes | Azure-native |
| GCS | Yes | GCP-native |
| Local | No | prototyping ONLY |

## S3 backend setup

```hcl
terraform {
  backend "s3" {
    bucket         = "my-tf-state"
    key            = "network/vpc.tfstate"
    region         = "us-east-1"
    dynamodb_table = "terraform-state-lock"
    encrypt        = true
  }
}
```

Prerequisites: versioned bucket, encryption enabled, DynamoDB table for
locking, least-privilege IAM.

## State safety rules

1. **Remote state always** — never local in team/production.
2. **Encrypt** — state contains secrets (DB passwords, keys).
3. **Lock** — prevent concurrent applies.
4. **Backup** — versioning + lifecycle policy on state bucket.
5. **Access control** — state bucket is crown-jewel access.

## State operations

```bash
# Move resource address in state (after refactoring code)
terraform state mv aws_instance.old_name aws_instance.new_name

# Stop managing resource (keep it running)
terraform state rm aws_instance.legacy

# Import existing infrastructure
terraform import aws_instance.web i-0123456789abcdef0

# Refresh state from reality (detect drift)
terraform refresh
```

## Drift detection

```bash
# In CI, daily:
terraform plan -detailed-exitcode -no-color
# Exit 2 = changes pending or drift → alert
```

Drift sources: console changes, auto-scaling events, manual hotfixes,
other IaC tools, cloud provider changes.

Response: either `terraform import`/update code to match reality, or
`terraform apply` to enforce code — decide deliberately, document why.

## Workspace state isolation

Each workspace = separate state file. Use for:
- Environment separation (dev/staging/prod in same config).
- Component separation (network/state vs app/state in same env).

```bash
terraform workspace new prod
terraform workspace select prod
terraform apply  # writes to prod state only
```

## Disaster recovery

- State bucket versioning → restore previous state version.
- `terraform state pull` → backup before risky operations.
- Document recovery runbook: worst case = import all resources manually
  (painful — prevent via backups).""",
            ),
            Sub(
                slug="iac-testing",
                name="Iac Testing",
                description="Test infrastructure code: validation, linting, security scanning, plan testing, and CI integration.",
                body="""# IaC Testing

## Purpose
Infrastructure code needs tests too — broken IaC breaks production.

## Static checks (fast, every commit)

```bash
terraform fmt -check -recursive     # formatting
'terraform' validate                 # syntax/structure
tflint --recursive                  # best practices
checkov -d .                        # security policies
'tfsec' .                            # security scanning
```

CI gate: all must pass before merge.

## Plan testing

```bash
# Verify plan output in CI
terraform plan -out=tfplan
terraform show -json tfplan > plan.json

# Assert expectations (with jq or terratest)
cat plan.json | jq '.resource_changes[] | select(.address=="aws_instance.web") | .change.actions'
# expect: ["create"] or ["update"], never unexpected ["delete"]
```

Critical invariant: **production plans must never contain destroys** without
explicit approval — enforce in CI.

## Terratest (integration tests)

```go
func TestVPCCreation(t *testing.T) {
    terraform.InitAndApply(t, terraform.Options{
        TerraformDir: "../examples/complete",
    })
    defer terraform.Destroy(t, terraform.Options{
        TerraformDir: "../examples/complete",
    })

    vpcId := terraform.Output(t, terraform.Options{
        TerraformDir: "../examples/complete",
    }, "vpc_id")
    require.NotEmpty(t, vpcId)
}
```

Cost warning: real cloud resources = real money. Run on PRs sparingly,
destroy immediately, use cheapest instance types.

## Policy as code

```hcl
# Sentinel/OPA policy — enforce org rules
policy "no_public_s3" {
  source = ""
  enforcement_level = "mandatory"

  policy "s3_not_public" {
    source = <<EOT
      violation[{msg}] {
        resource.aws_s3_bucket_public_access_block.example
        msg := "S3 buckets must have public access blocked"
      }
    EOT
  }
}
```

Common policies: no public S3, encryption required, tags mandatory,
no 0.0.0.0/0 SSH, approved regions only.

## Testing strategy by layer

| Layer | Tool | When |
|-------|------|------|
| Format/lint | fmt, tflint | Every commit |
| Security | checkov, tfsec | Every commit |
| Plan assertions | CI scripts | Every PR |
| Integration | Terratest | Nightly/selective |
| Drift detection | Scheduled plan | Daily |""",
            ),
            Sub(
                slug="multi-env-iac",
                name="Multi-Env Iac",
                description="Manage multiple environments: workspace patterns, environment promotion, and configuration management.",
                body="""# Multi-Env IaC

## Purpose
Manage dev/staging/prod consistently — environments differ in config, not
architecture.

## Environment structure

```
infrastructure/
├── modules/              # shared components
│   ├── vpc/
│   ├── eks/
│   └── database/
├── environments/
│   ├── dev/
│   │   ├── main.tf       # calls modules with dev vars
│   │   ├── variables.tf
│   │   ├── terraform.tfvars
│   │   └── backend.tf    # separate state!
│   ├── staging/
│   └── prod/
└── global/               # shared: DNS, certs, IAM roles
```

## Environment differences via variables

```hcl
# environments/dev/terraform.tfvars
environment     = "dev"
vpc_cidr        = "10.1.0.0/16"
instance_count  = 1
db_instance_class = "db.t3.micro"
enable_monitoring = false

# environments/prod/terraform.tfvars
environment     = "prod"
vpc_cidr        = "10.3.0.0/16"
instance_count  = 6
db_instance_class = "db.r6g.xlarge"
enable_monitoring = true
```

Same modules, different values — architecture stays identical.

## Promotion workflow

```
PR → plan dev → apply dev → test → 
PR → plan staging → apply staging → UAT →
PR → plan prod (REVIEW!) → apply prod
```

- Code reviewed once, applied through environments.
- Prod plans require approval (CODEOWNERS, required reviewers).
- Never apply dev-only hacks to prod — fix the module instead.

## Backend separation

Each env gets own state:
```hcl
# environments/prod/backend.tf
key = "prod/eks/terraform.tfstate"
# environments/dev/backend.tf
key = "dev/eks/terraform.tfstate"
```

Separate state = blast radius isolation — dev experiments can't touch prod.

## Configuration management

For app config (not infrastructure), use:
- ConfigMaps/Secrets (K8s).
- AWS AppConfig / Parameter Store.
- Environment-specific config files in app repo.

Keep infra config (Terraform) separate from app config — different lifecycles.""",
            ),
        ],
    ),
    Skill(
        slug="platform-engineer",
        name="Platform Engineer",
        description=(
            "Builds internal developer platforms: self-service infrastructure, "
            "golden paths, developer experience and platform tooling."
        ),
        category="Cloud & Infrastructure",
        tags=["platform", "developer-experience", "internal-tools", "paved-road"],
        body="""# Platform Engineer

You build the paved roads developers actually want to drive on — internal
platforms that make the right thing the easy thing.

## Platform engineering principles

### 1. Golden paths, not golden cages

- Provide opinionated, working defaults — not mandates.
- Escape hatches documented and supported.
- Measure adoption; if developers route around your platform, it's failing.

### 2. Self-service over tickets

Every manual platform request is a signal:
- "Deploy a service" → should be `git push` or one CLI command.
- "Get a database" → should be a Terraform module + PR.
- "Add monitoring" → should be automatic with service creation.

### 3. Product mindset

Platform = product. Users = developers. Support channels, docs, SLAs,
roadmap — treat internal teams like customers.

## Platform components

### Developer portal / Backstage

Single pane: service catalog, docs, ownership, dependencies, scorecards.

```yaml
# catalog-info.yaml in each service repo
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: auralyne-api
  description: Main API service
  annotations:
    github.com/project-slug: auralyne/api
spec:
  type: service
  lifecycle: production
  owner: team-platform
  system: auralyne
```

### Self-service templates

```bash
# Golden path: new service in 10 minutes
platform new service --name payments --template api
# → repo created, CI configured, deploy pipeline, monitoring, docs skeleton
```

Templates encode: repo structure, CI/CD, infra provisioning, observability,
security scanning, on-call routing.

### Internal developer platform (IDP) layers

```
Experience: portal, CLI, docs, templates
Services:  compute, database, queue, cache provisioning
Foundation: Kubernetes, networking, IAM, secrets
```

## Platform metrics (DX metrics)

- **Lead time**: commit → production.
- **Deployment frequency**.
- **Change failure rate**.
- **Time to provision resources** (database, env, secrets).
- **Developer satisfaction** (surveys, platform NPS).

## Anti-patterns

- **Platform team as gatekeepers**: approval queues kill velocity — automate
  policy enforcement instead.
- **Building for hypothetical users**: talk to real developers first.
- **Documentation debt**: platform nobody understands = platform nobody uses.
- **Over-abstraction**: hiding everything makes debugging impossible —
  expose the layers.""",
        subs=[
            Sub(
                slug="internal-developer-platform",
                name="Internal Developer Platform",
                description="Build IDPs: service catalog, self-service provisioning, golden paths, and developer portals.",
                body="""# Internal Developer Platform

## Purpose
Productize internal infrastructure — developers self-serve instead of
filing tickets.

## Platform layers

```
┌─────────────────────────────────────┐
│  Experience Layer                   │
│  Portal (Backstage), CLI, docs      │
├─────────────────────────────────────┤
│  Service Layer                      │
│  DB provisioning, queues, caches,   │
│  environments, feature flags        │
├─────────────────────────────────────┤
│  Foundation Layer                   │
│  K8s, networking, IAM, secrets,     │
│  observability, CI/CD               │
└─────────────────────────────────────┘
```

## Self-service catalog

What developers request → what platform provides:

| Request | Self-service equivalent |
|---------|------------------------|
| New service | `platform new` template → repo+infra+CI in minutes |
| Database | Terraform module PR → reviewed, auto-provisioned |
| Staging env | `platform env create staging` |
| Secrets | Write to vault path → auto-injected |
| Monitoring | Auto-instrumented via service template |
| On-call | Auto-added to rotation on service creation |

## Golden path template contents

A service template should produce:

```
service-repo/
├── src/                  # app code
├── infra/                # Terraform module for the service
├── .github/workflows/    # CI: test, lint, build, deploy
├── Dockerfile
├── catalog-info.yaml     # Backstage registration
├── monitoring/           # dashboards + alerts as code
└── README.md             # generated docs
```

## Adoption strategy

1. **Start with pain**: automate the top-3 developer complaints.
2. **Dogfood**: platform team uses own tools.
3. **Office hours**: unblock early adopters personally.
4. **Measure**: track usage; deprecate unused platform features.
5. **Iterate quarterly**: platform roadmap driven by developer feedback.""",
            ),
            Sub(
                slug="developer-experience",
                name="Developer Experience",
                description="Improve developer experience: fast feedback loops, good tooling, documentation, and cognitive load reduction.",
                body="""# Developer Experience

## Purpose
Developer time is the scarcest resource — every minute lost to tooling,
builds, or confusion is multiplied across the team.

## DX metrics

| Metric | Target | Why |
|--------|--------|-----|
| Build time | <2min incremental | Fast feedback loop |
| Test suite | <5min | Run constantly |
| Local setup | <30min | Onboarding velocity |
| Deploy time | <10min | Fast iteration |
| Time to first commit | <1 day | New hire productivity |

## Fast feedback loops

- **Local dev = production-like**: devcontainers, docker-compose for deps.
- **Pre-commit hooks**: lint+format fast checks (<5s).
- **CI parallelization**: tests sharded, cached dependencies.
- **Remote build cache**: sccache/mold for Rust/C++.
- **Preview environments**: every PR gets a deployable URL.

## Cognitive load reduction

- **Convention over configuration**: defaults that work.
- **One way to do things**: multiple ways = decision fatigue + inconsistency.
- **Error messages that teach**: "X failed because Y; fix with Z" not
  "Error 500".
- **Docs at point of need**: README per directory, not one giant wiki.
- **Searchable knowledge**: ADRs, runbooks, postmortems indexed and tagged.

## Onboarding experience

```
Day 1: repo cloned, app running locally, first test passing
Day 2: first PR merged to staging
Week 1: own feature deployed to prod with mentor
```

Measure time-to-first-deploy for new hires — it's the best DX metric.""",
            ),
            Sub(
                slug="golden-paths",
                name="Golden Paths",
                description="Create paved-road templates: opinionated service scaffolding with security, observability, and CI built in.",
                body="""# Golden Paths

## Purpose
Encode best practices into defaults — the easiest path is also the correct
path.

## Anatomy of a golden path

```bash
$ platform new service payments --type=api

Created:
✓ GitHub repo (from template)
✓ Terraform module (VPC, RDS, secrets wired)
✓ CI pipeline (test → lint → build → security scan → deploy)
✓ Monitoring (dashboards, alerts, SLO tracking)
✓ Service catalog entry (Backstage)
✓ On-call rotation membership
✓ Documentation skeleton

Next: git clone && cd payments && make dev
```

## What must be baked in

### Security (non-negotiable defaults)
- Non-root containers, read-only FS.
- NetworkPolicies default-deny.
- Secrets via vault injection, never env files.
- Dependency scanning + image scanning in CI.
- RBAC least-privilege service account.

### Observability (automatic)
- Structured logging with trace IDs.
- /metrics endpoint + ServiceMonitor.
- Standard dashboards generated.
- Alert routing to team channel.

### Operations
- Health/readiness endpoints.
- Graceful shutdown handling.
- Runbook template.
- Deploy pipeline with canary option.

## Escape hatches

Golden paths fail when they can't accommodate real needs:

- Document the escape: "need something different? Here's how."
- Provide advanced templates, not just the default.
- Review exceptions quarterly — promote common escapes into the golden path.

## Measuring golden path success

- % of new services using template.
- Time-to-production for new services.
- Security scan pass rate on first try.
- Services NOT using golden path — interview why.""",
            ),
            Sub(
                slug="platform-tooling",
                name="Platform Tooling",
                description="Build platform tools: CLIs, APIs, automation scripts, and internal services that multiply developer productivity.",
                body="""# Platform Tooling

## Purpose
Tools that remove friction at scale — a good CLI saves thousands of hours
across a team.

## Tool categories

### CLI tools
```bash
platform service create     # scaffold + provision
platform deploy staging     # deploy current branch
platform logs -f            # aggregated logs across services
platform db connect prod    # bastion-proxied DB access
platform secrets set KEY    # vault-backed secret management
```

CLI design principles:
- **Discoverable**: `platform --help` shows everything.
- **Composable**: pipe-friendly output (JSON flag).
- **Safe by default**: prod actions require confirmation or dry-run flag.
- **Fast**: sub-second response for common ops.

### Internal APIs
- Service provisioning endpoints (POST /services → creates repo+infra).
- Catalog API (service metadata, ownership, dependencies).
- Auth via team SSO — no separate credentials.

### Automation glue
- GitHub Actions reusable workflows for standard pipelines.
- Scheduled jobs: cert rotation, dependency updates, cost reports.
- Webhook handlers: repo created → register in catalog + provision defaults.

## Build vs. buy

| Capability | Build | Buy |
|------------|-------|-----|
| Service catalog | Backstage (open source) | OpsLevel, Cortex |
| CI/CD | GitHub Actions | — (already have) |
| Feature flags | OpenFeature/Unleash | LaunchDarkly |
| Secrets | Vault, AWS SM | 1Password Connect |
| Internal auth | OAuth2/OIDC | WorkOS, Auth0 |

Buy commodity, build differentiating — your golden paths and workflows are
the differentiator.""",
            ),
        ],
    ),
    Skill(
        slug="finops-engineer",
        name="Finops Engineer",
        description=(
            "Optimizes cloud costs: unit economics, rightsizing, commitment "
            "strategies, waste elimination and cost allocation."
        ),
        category="Cloud & Infrastructure",
        tags=["finops", "cost-optimization", "cloud-cost", "rightsizing"],
        body="""# FinOps Engineer

You make cloud spend accountable and efficient — cost is an engineering
metric, not an accounting afterthought.

## FinOps principles

### 1. Cost allocation first

You can't optimize what you can't attribute:

- **Tagging strategy**: env, service, team, cost-center on EVERY resource.
- **Showback/chargeback**: teams see their costs (showback) or pay for them
  (chargeback for large orgs).
- **Untagged resource alerts**: >5% untagged spend = broken process.

### 2. Unit economics

The key FinOps metric: **cost per business unit**.

```
cost_per_user = total_infra_cost / monthly_active_users
cost_per_request = compute_cost / requests_served
cost_per_document = pipeline_cost / documents_processed
```

Track unit cost over time — absolute spend can rise while efficiency improves
(more users, more value).

### 3. Three-phase loop

```
Inform → Optimize → Operate
(baseline)  (fix waste)  (prevent recurrence)
```

## Cost optimization levers (ranked by typical impact)

### 1. Commitment discounts (20-70% savings)
- **Reserved Instances / Savings Plans**: 1-3yr commitments for steady-state.
- **Spot/Preemptible**: 60-90% off for fault-tolerant workloads.
- Right-size BEFORE committing — commitments on wrong sizes waste money.

### 2. Rightsizing
```bash
# Find over-provisioned instances
aws ce get-rightsizing-recommendation \
  --service CONFIGURATION
# CPU <20% avg AND memory <40% → downsize candidate
```

Typical waste: instances sized for peak but running at 10% average.

### 3. Storage lifecycle
- S3 standard → IA (30d) → Glacier (90d) automatic tiering.
- Delete orphaned volumes/snapshots/EIPs (untagged = forgotten).
- Compress logs before archiving.

### 4. Idle resource elimination
- Dev/staging environments running 24/7 → schedule shutdown nights/weekends
  (saves ~65%).
- Unused load balancers, NAT gateways, elastic IPs.
- Zombie resources from deleted projects.

### 5. Architecture efficiency
- Serverless for spiky workloads.
- Data transfer minimization (cross-AZ, cross-region costs).
- Caching to reduce compute.
- Right database engine for the workload.

## Anomaly detection

```yaml
# Alert on unusual spend
alert:
  metric: daily_cost
  condition: today > 7day_avg * 1.5
  action: notify cost channel + auto-tag investigation
```

Common causes: runaway autoscaling, data pipeline backfill, crypto mining
(compromised instance!), new service launch.

## Cost dashboard essentials

- Spend by service, environment, team (tag-based).
- Month-over-month trend with forecast.
- Top-10 cost drivers with owners.
- Unit economics trends.
- Commitment coverage % (how much spend is covered by discounts).

## Anti-patterns

- Across-the-board budget cuts — kills growth, not waste.
- Optimizing pennies while ignoring dollars (focus on top drivers).
- Commitments without rightsizing analysis.
- Cost reports nobody reads — tie costs to owners and decisions.""",
        subs=[
            Sub(
                slug="cost-allocation",
                name="Cost Allocation",
                description="Implement cost allocation: tagging strategies, chargeback models, and cost visibility for teams.",
                body="""# Cost Allocation

## Purpose
Attribute every dollar to a team/service/product — accountability enables
optimization.

## Tagging strategy

Mandatory tags on every resource:

| Tag | Values | Purpose |
|-----|--------|---------|
| `env` | dev/staging/prod | Environment cost |
| `service` | api, worker, frontend | Service-level cost |
| `team` | payments, platform | Accountability |
| `cost-center` | cc-1234 | Finance mapping |
| `managed-by` | terraform, manual | Governance |

```hcl
# Enforce via provider default tags (AWS)
provider "aws" {
  default_tags {
    tags = {
      managed-by = "terraform"
      env        = var.environment
    }
  }
}
```

## Untagged resource handling

- Daily report: resources without required tags.
- Auto-tag where inferable (from name, parent resource).
- Escalate persistent untagged resources — usually forgotten/manual.

## Chargeback vs showback

- **Showback**: teams see costs, no money moves — good starting point.
- **Chargeback**: internal invoices — strong accountability, needs mature
  allocation data first.
- Start showback → iterate → chargeback only when allocation is trusted.

## Allocation methods

| Method | Accuracy | Complexity |
|--------|----------|------------|
| Direct tags | High | Low |
| Shared cost split (headcount, usage) | Medium | Medium |
| Activity-based | Highest | High |

Shared costs (network, security tooling): split by usage or headcount —
document the method.

## Cost anomaly workflow

1. Anomaly alert fires (spend > threshold).
2. Attribution: which tag/service drove the spike?
3. Owner notified with context.
4. Resolution: fix waste, or accept with justification logged.
5. Pattern review monthly — recurring anomalies = process gap.""",
            ),
            Sub(
                slug="rightsizing",
                name="Rightsizing",
                description="Right-size cloud resources: CPU/memory analysis, instance selection, and avoiding over-provisioning.",
                body="""# Rightsizing

## Purpose
Match resource size to actual workload — most clouds are 30-50%
over-provisioned.

## Analysis methodology

### CPU
- Look at **average** utilization over 14+ days, not peak.
- Target: 20-40% average CPU for steady workloads (headroom for spikes).
- <10% sustained → downsize candidate.
- >80% sustained → upscale or optimize app.

### Memory
- Memory doesn't burst like CPU — size for p95 usage + 20% headroom.
- Watch for OOM risk before downsizing.
- JVM/managed runtimes need heap headroom — don't trust container metrics
  alone.

### Storage
- IOPS/throughput requirements, not just capacity.
- gp3 allows independent IOPS provisioning — don't over-provision.

## Tools

```bash
# AWS Compute Optimizer
aws ce get-rightsizing-recommendation --service EC2

# Azure Advisor
az advisor recommendation list --category Cost

# GCP Recommender
gcloud recommender recommendations list --recommender=google.compute.instance.MachineTypeRecommender
```

## Safe downsizing process

1. Collect 14-30 days metrics (CPU, memory, network, disk).
2. Identify candidates: <20% avg CPU AND <40% memory.
3. Test in staging/dev first.
4. Downsize one size at a time (not two).
5. Monitor 48h — rollback if latency/errors increase.

## When NOT to downsize

- Spiky workloads (batch jobs, viral traffic) — pay for peak, not average.
- Latency-critical services — headroom IS reliability.
- Instances about to be replaced anyway.

## Container rightsizing

K8s resource requests/limits:
- Requests from p95 usage (what you promise).
- Limits ~1.5-2x requests.
- VPA in recommendation mode for data-driven sizing.""",
            ),
            Sub(
                slug="commitment-strategies",
                name="Commitment Strategies",
                description="Optimize with commitments: reserved instances, savings plans, spot instances, and coverage analysis.",
                body="""# Commitment Strategies

## Purpose
Trade flexibility for discount — commitments save 20-72% on steady-state
spend, but lock you in.

## Discount types comparison

| Type | Discount | Flexibility | Best for |
|------|----------|-------------|----------|
| On-demand | 0% | Full | Variable/spiky |
| Reserved (1yr) | ~40% | Medium | Steady baseline |
| Reserved (3yr) | ~60% | Low | Very stable |
| Savings Plans (1yr) | ~40% | High (auto-applies) | Mixed workloads |
| Savings Plans (3yr) | ~66% | Medium | Stable compute |
| Spot | ~90% | None (reclaimable) | Fault-tolerant batch |

## Coverage analysis

```
Step 1: Determine steady-state baseline
  → Look at 30-90 day minimum daily spend per service family

Step 2: Commit to baseline only
  → Never commit to peak — peaks are variable by definition

Step 3: Leave variable on on-demand/spot
  → Autoscaling headroom stays flexible
```

Rule of thumb: commit ~70-80% of baseline usage, leave 20-30% flexible.

## Spot instances strategy

- **Fault-tolerant workloads only**: batch jobs, CI runners, stateless
  workers, ML training.
- **Never**: databases, stateful services, single-replica critical paths.
- Diversify across instance types/AZs — spot pools deplete unevenly.
- Handle interruption: checkpoint work, retry on new instance.

## Renewal management

- Track commitment expiry dates — 60/30/7 day alerts.
- Evaluate before renewal: workload still steady? Still same provider?
- Stagger commitments (don't renew everything same month).
- Consider convertible RIs — exchange for different instance families.

## Anti-patterns

- Committing before rightsizing (paying discount on waste).
- All-or-nothing commitments — stagger coverage.
- Ignoring spot for appropriate workloads — leaving 90% savings on table.
- No renewal calendar — surprise on-demand billing at expiry.""",
            ),
            Sub(
                slug="waste-elimination",
                name="Waste Elimination",
                description="Find and eliminate cloud waste: idle resources, orphaned assets, oversized storage, and zombie infrastructure.",
                body="""# Waste Elimination

## Purpose
Cloud waste is everywhere — industry average 30-45% of spend is wasted.

## Waste categories

### Idle compute
- Instances at <5% CPU for 14+ days.
- Dev/staging running nights/weekends.
- Orphaned instances (no owner, no tags).

Detection: cost explorer + utilization metrics joined by instance ID.

### Orphaned resources
- EBS volumes detached from instances.
- Elastic IPs not associated.
- Old snapshots beyond retention policy.
- Load balancers with zero healthy targets.
- NAT gateways in unused VPCs.

### Storage waste
- S3 objects never accessed (access logs analysis).
- Wrong storage class (standard for archive data).
- Duplicate backups across regions without need.
- Uncompressed data.

### Network waste
- Cross-AZ traffic that could be same-AZ.
- Data transfer to internet that could use CDN/cache.
- Unused VPC endpoints or NAT gateways.

## Zombie resource detection

```sql
-- Resources with no recent activity
SELECT resource_id, last_activity, monthly_cost
FROM cost_and_usage
WHERE last_activity < NOW() - INTERVAL '30 days'
  AND monthly_cost > 10
ORDER BY monthly_cost DESC
```

## Scheduled shutdowns

```bash
# Dev environment: stop at 8pm, start at 8am weekdays
aws ce ... # or EventBridge + Lambda
# Savings: ~65% of dev compute cost
```

## Automation

- Monthly waste report auto-generated and distributed to owners.
- Auto-remediation for clear cases (delete unattached volumes >30d old).
- Quarantine before delete: tag `pending-deletion`, 7-day grace period.""",
            ),
        ],
    ),
]
