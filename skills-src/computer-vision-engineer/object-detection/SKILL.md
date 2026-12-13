---
name: Object Detection
description: Detect and localize objects: YOLO/DETR families, anchor strategies, NMS, and real-time constraints.
version: 1.0.0
author: Auralyne
tags: []
---

# Object Detection

## Purpose
Find objects and their locations — boxes, classes, confidence scores.

## Architecture families

| Family | Examples | Strengths |
|--------|----------|-----------|
| One-stage | YOLOv8/11, RT-DETR, FCOS | Fast, real-time |
| Two-stage | Faster R-CNN, Cascade R-CNN | Accurate, slower |
| Transformer | DETR, DINO | No anchors/NMS, elegant |
| Open-vocab | Grounding DINO, OWL-ViT | Detect arbitrary text-described classes |

## Key concepts

- **Anchor boxes / queries**: candidate regions the model refines.
- **IoU**: intersection-over-union — matching + NMS metric.
- **NMS**: suppress duplicate detections per class (soft-NMS gentler).
- **mAP@0.5:0.95**: COCO standard — mean AP across IoU thresholds.

## Training pipeline

1. Format dataset (COCO JSON or YOLO txt).
2. Start from pretrained weights (domain matters — COCO pretrain helps).
3. Augment: mosaic, copy-paste, random crop, HSV jitter.
4. Train with cosine LR schedule, EMA weights.
5. Tune confidence threshold per deployment context.

## Real-time deployment

```python
# TensorRT path for max speed
model = torch2trt or onnx → tensorrt
# Typical: YOLOv8n at 640px ≈ 1-3ms GPU, ~10ms CPU per frame
```

- FP16/INT8 quantization: 2-4x speedup, small accuracy cost — measure.
- Input resolution is the main speed lever: 320 vs 640 vs 1280.
- Batch frames when latency budget allows.

## Postprocessing for products

- Per-class thresholds (rare classes need lower thresholds).
- Temporal tracking (ByteTrack) to stabilize video detections.
- Zone/line-crossing logic for counting and alerts — business logic,
  not model output.
