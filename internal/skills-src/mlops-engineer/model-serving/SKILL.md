---
name: Model Serving
description: Serve models in production: batch vs online, latency optimization, canary deployments, and autoscaling.
version: 1.0.0
author: Auralyne
tags: []
---

# Model Serving

## Purpose
Deliver model predictions reliably and fast — serving is where ML meets
production engineering.

## Serving patterns comparison

| Pattern | Latency | Complexity | Best for |
|---------|---------|------------|----------|
| Batch | Hours | Low | Reports, triggers |
| Online API | ms | Medium | Real-time decisions |
| Streaming | ms | High | Continuous scoring |
| Edge | ms (local) | High | Privacy/offline |

## Online serving architecture

```
Client → API Gateway → Feature Service → Model Service → Response
                          ↓                    ↓
                    Feature Store        Model Registry
                    (online, low-latency)
```

### FastAPI serving example

```python
from fastapi import FastAPI
import onnxruntime as ort

app = FastAPI()
session = ort.InferenceSession("model.onnx")

@app.post("/v1/predict")
async def predict(features: dict):
    input_tensor = vectorize(features)  # SAME code as training!
    result = session.run(None, {"input": input_tensor})
    return {"prediction": result[0].tolist(), "model_version": "v12"}
```

## Latency optimization

- **Model optimization**: ONNX export, quantization (INT8), distillation.
- **Batching**: dynamic batching for GPU utilization.
- **Caching**: prediction cache for repeated inputs (with TTL).
- **Async features**: precompute features before request arrives.
- **Model placement**: co-locate with feature store, same region/AZ.

## Canary deployment

```yaml
# Route 5% traffic to new model version
canary:
  model_v13: 5%
  model_v12: 95%

# After 24h with no SLO breach → promote to 100%
```

Compare: prediction quality, latency, error rate between versions on live
traffic — not just offline metrics.

## Autoscaling

- Scale on request rate AND queue depth (inference is expensive).
- GPU instances: scale slower, cost more — warm pools for spikes.
- KEDA/custom metrics: scale on inference queue length, not just CPU.
