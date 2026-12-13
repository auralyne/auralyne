---
name: Segmentation & OCR
description: Pixel-level segmentation and text extraction: SAM, Mask R-CNN, OCR pipelines, and document understanding.
version: 1.0.0
author: Auralyne
tags: []
---

# Segmentation & OCR

## Purpose
Go beyond boxes — pixel-accurate masks and text extraction from images.

## Segmentation types

- **Semantic**: every pixel → class (road, sky, person).
- **Instance**: each object instance separate mask.
- **Panoptic**: both — "thing" instances + "stuff" semantics.

### Tools
- **SAM/SAM2**: promptable segmentation (click/box/text prompt → mask) —
  zero-shot, foundation model.
- **Mask R-CNN**: instance segmentation, detection+mask jointly.
- **SegFormer/DeepLab**: semantic segmentation, efficient transformers.

### When SAM shines
Combine detector (find objects) + SAM (precise mask from box prompt) for
open-vocabulary instance segmentation without training a segmentation model.

## OCR pipeline

```
Document image → Deskew/denoise → Text detection → Text recognition →
Structure (tables, reading order) → Output (text/JSON/hOCR)
```

### Engine choices
- **PaddleOCR**: strong multilingual, PP-Structure for documents.
- **Tesseract**: classic, free, weaker on complex layouts.
- **EasyOCR**: deep-learning based, good balance.
- **Vision LLMs** (GPT-4V, Qwen-VL): zero-shot document understanding —
  slower/costlier but handles complex layouts natively.

### Document understanding
- **Table extraction**: table detection → cell grid → structured output.
- **Form parsing**: key-value pair detection.
- **Reading order**: XY-cut or learned ordering for multi-column docs.

## Production concerns

- **Preprocessing matters most**: binarization, deskew, denoise — often
  bigger gains than model swaps.
- **Confidence scores**: flag low-confidence regions for human review.
- **Language support**: verify script coverage before choosing engine.
- **Latency**: OCR is expensive — batch documents, cache results.
