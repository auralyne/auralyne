---
name: Vision Deployment
description: Deploy vision systems: edge optimization, camera pipelines, video analytics, and production monitoring.
version: 1.0.0
author: Auralyne
tags: []
---

# Vision Deployment

## Purpose
Run vision models in production — cameras, edge devices, real-time video.

## Edge optimization

| Technique | Speedup | Accuracy cost |
|-----------|---------|---------------|
| FP16 inference | ~2x | Negligible |
| INT8 quantization | ~2-4x | Small (measure per-class) |
| Model pruning | 1.5-3x | Varies |
| Distillation | Variable | Student < teacher |
| Lower resolution | Linear-ish | Small objects suffer |
| TensorRT/ONNX Runtime | 2-10x vs PyTorch | None (same math) |

Typical stack: PyTorch → ONNX → TensorRT (NVIDIA) or OpenVINO (Intel) or
CoreML (Apple).

## Camera pipeline design

```python
# Frame management for real-time
class CameraPipeline:
    def __init__(self):
        self.latest_frame = None
        self.processing = False

    def on_frame(self, frame):
        self.latest_frame = frame  # always keep newest
        if not self.processing:
            self.processing = True
            threading.Thread(target=self._process).start()

    def _process(self):
        while self.latest_frame is not None:
            frame = self.latest_frame
            self.latest_frame = None  # drop stale frames
            results = self.model.infer(frame)
            self.publish(results)
        self.processing = False
```

Key: drop stale frames rather than queue infinitely — latency stays bounded.

## Video analytics patterns

- **Frame skipping**: infer every Nth frame, track between.
- **Region-of-interest**: only process relevant frame areas.
- **Multi-camera**: shared tracker across views, ReID for cross-camera.
- **Alerting logic**: dwell time, line crossing, zone intrusion — usually
  simple rules on top of detections, not more ML.

## Production monitoring

- Per-camera model performance (drift differs per location).
- Camera health: occlusion, lighting changes, focus drift.
- Business metrics: detections/hour, alert precision.
- Feedback loop: production mistakes → labeling → retraining.
