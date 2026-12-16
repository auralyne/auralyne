---
name: Blender Generation & Assets
description: AI generation and asset libraries in Blender — generate_3d, generate_image/video, generate_gaussian_world, search_assets/import_asset; costs, licences, sizing and when NOT to use them.
version: 1.0.0
author: Auralyne
tags: []
---

# Blender Generation & Assets

Premium features need the user to have ticked them in Blender's MCP
sidebar AND may cost money. `get_addon_status` shows what's on —
check it before promising a generated asset.

## generate_3d — AI models from text/image

One object per call. Providers (auto order): Meshy, Tripo, Rodin,
Hunyuan3D — whichever the user enabled.

- `prompt`: describe ONE object ("low-poly wooden chair", "ceramic
  teapot"), not a scene.
- `image`: reference image path for image-to-3D.
- `name`: object name in the scene.
- `provider`: pin one if the user asked; default `auto`.
- `quality`: higher = slower + pricier — ask before raising.
- Result arrives at ARBITRARY scale/orientation (Meshy: real-world
  size, origin at bottom). After import, normalize: check
  `get_scene_info` dimensions, then scale/rotate to fit the scene.
- **Always tell the user it may consume paid generations** before the
  first call in a session; ask once, then proceed.

## search_assets + import_asset — free libraries

- `polyhaven`: CC0 HDRIs, PBR textures, realistic models. `asset_type`
  required: `hdris` / `textures` / `models`. Downloads can be large —
  prefer `resolution="1k"` unless the asset is close to camera (UI
  freezes during download).
- `sketchfab`: huge catalogue, mixed licences — check `licence` filter
  and respect attribution requirements.
- `polypizza`: low-poly models, API key needed.

Workflow: `search_assets(source=..., query=..., asset_type=...)` →
show the user 2–3 candidates with previews when unsure →
`import_asset(source, id, asset_type, target_size=<metres>)`.
`target_size` matters: assets arrive at native scale — a "tree" might
be 30 m tall. Always set it for scene coherence.

## generate_image — PNG files, not scene objects

Nano Banana: concept art, texture references, or finishing the camera
shot into a realistic still. Saved to a `generated/` folder — NOT
added to the scene. Use it when the user asks for an image, or as a
reference to feed `generate_3d(image=...)`.

## generate_video — animation → realistic MP4

Renders the scene camera's animation as a flat-shaded layout video,
then MiniMax H3 turns it into realistic video. Blender must HAVE an
animated scene first (keyframes on objects/camera). Max ~15 s.
Costs generations — confirm resolution (480p/768p/1080p) with user.

## generate_gaussian_world — splat environments (Blender 5.3+)

Whole explorable world from text/image → Gaussian splats. Photoreal but
NOT editable meshes. Use ONLY when the user asks for a Gaussian splat
or generated environment — overkill for normal scenes. `quality=
"standard"` ≈ 3 min draft; `"high"` = 20–40 min refine, costs more.

## render_cloud — paid final renders

Cycles on cloud GPUs paid from RenderBoy credit. ONLY on explicit user
request — confirm frames, GPU count, `max_spend_usd` BEFORE calling.
Local previews (look rendered / EEVEE render) are free — exhaust those
first.

## Cost etiquette summary

| Action | Rule |
|--------|------|
| search_assets / import_asset (polyhaven) | free — proceed, warn about big downloads |
| generate_3d / image / video / gaussian | may cost — state it, ask once per session |
| render_cloud | ALWAYS confirm spend parameters first |
