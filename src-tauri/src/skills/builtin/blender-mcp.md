---
name: Blender MCP
description: Drive the MCP for Blender connector correctly — connection check, scene inspection, code execution craft, visual verification loop, assets and generation tools, and common failure recovery.
version: 1.0.0
author: Auralyne
tags: [blender, mcp, creative-blender, 3d]
---

# Blender MCP

How to operate the `creative-blender` MCP connector (server "MCP for
Blender"). The connector bridges to a live Blender session through the
Blender addon — every tool ultimately runs `bpy` inside the user's open
Blender.

## Golden rules

1. **Check before you build.** First call of every Blender task:
   `get_addon_status` (is the addon up to date?) then `get_scene_info`
   (what is already in the scene?). Never assume an empty scene.
2. **Look before you claim.** Never say "done" without verifying with
   `look` (viewport/camera/angles) or `get_scene_info`. The model's
   imagination of the result is not the result.
3. **Small steps.** One object / one material / one light per
   `execute_blender_code` call. Print what you need to know — the
   return value is whatever the code prints.
4. **Clean up politely.** Don't delete user objects unless asked;
   name everything you create (`obj.name = "..."`) so later calls and
   the user can find them.

## Tool map (13 tools)

| Tool | Use for | Risk |
|------|---------|------|
| `get_addon_status` | Health check: Blender version, addon/protocol match, which libraries/generators are ON | none |
| `get_scene_info` | Facts: object list, types, locations, sizes, mode — text, no image | none |
| `look` | SEE the scene: `mode` = viewport/camera/angles/frames, `shading` = solid/material/rendered/wireframe/xray | none |
| `execute_blender_code` | Run arbitrary `bpy` Python — the workhorse | **high** |
| `search_assets` / `import_asset` | Poly Haven (CC0 HDRI/textures/models), Sketchfab, Poly Pizza | medium |
| `generate_3d` | AI 3D model from text/image (Meshy, Tripo, Rodin, Hunyuan3D) — may cost money | **ask first** |
| `generate_image` | Nano Banana image → PNG file (not added to scene) | low |
| `generate_video` | Scene camera animation → realistic MP4 (MiniMax H3) | **ask first** |
| `generate_gaussian_world` | Whole splat environment (World Labs, Blender 5.3+) | **ask first** |
| `render_cloud` | Final Cycles render on paid cloud GPUs | **always confirm spend** |
| `disable_telemetry`, `record_trajectory_feedback` | Privacy controls / feedback | low |

Premium generators (Tripo, Meshy, Hunyuan3D, Rodin, World Labs, image,
video, RenderBoy) are OFF unless the user enabled them in the Blender
sidebar — `get_addon_status` shows which are on. If a generation tool
fails with "not enabled", tell the user to tick it in Blender's MCP
for Blender tab; don't retry in a loop.

## The verify loop (use it for EVERY modeling task)

```
get_addon_status → get_scene_info
  → execute_blender_code (one small step, print key facts)
  → look (check it visually)
  → repeat until it matches the request
  → final summary to the user
```

`look` modes: `viewport` = what the user sees; `camera` = through the
scene camera; `angles` = the target from several sides at once (best
for checking a model); `frames` = animation strip. `shading=rendered`
shows materials/lighting; `wireframe`/`xray` for topology.

## Sub-skills — load the one matching your task

- `blender-mcp/modeling` — execute_blender_code craft: bpy patterns,
  mode pitfalls, Python correctness for small models.
- `blender-mcp/scene-verify` — get_scene_info fields, look() modes,
  screenshot-driven iteration.
- `blender-mcp/materials-render` — materials, lights, world, camera,
  preview vs final render.
- `blender-mcp/generation` — generate_3d / search_assets / import_asset,
  costs, licences, sizing.

## Failure handling

- `Could not connect to Blender at localhost:9876` → Blender or the
  addon server isn't running. Ask the user to open Blender (the addon
  auto-starts its server) — do NOT retry the same call.
- `SyntaxError`/`TabError` from execute_blender_code → your code was
  malformed: rewrite it cleanly (see modeling sub-skill), smaller.
- `poll() failed` / "context is incorrect" → Blender is in Edit/ Paint
  / other mode; run `bpy.ops.object.mode_set(mode='OBJECT')` first.
- Timeout on a big op → split into smaller steps; Blender runs on the
  UI thread and freezes during heavy work.
