---
name: Rightsizing
description: Right-size cloud resources: CPU/memory analysis, instance selection, and avoiding over-provisioning.
version: 1.0.0
author: Auralyne
tags: []
---

# Rightsizing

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
- VPA in recommendation mode for data-driven sizing.
