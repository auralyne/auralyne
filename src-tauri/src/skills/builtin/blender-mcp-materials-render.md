---
name: Blender Materials & Render
description: Materials, lights, world and camera work in Blender — Principled BSDF patterns, three-point lighting, look() vs final render, and render_cloud cautions.
version: 1.0.0
author: Auralyne
tags: []
---

# Blender Materials & Render

## Materials (Principled BSDF)

Create + assign in one code call:

```python
import bpy

mat = bpy.data.materials.new(name="Mat_Red")
mat.use_nodes = True
bsdf = mat.node_tree.nodes["Principled BSDF"]
bsdf.inputs["Base Color"].default_value = (0.8, 0.1, 0.1, 1.0)
bsdf.inputs["Roughness"].default_value = 0.35
bsdf.inputs["Metallic"].default_value = 0.6
obj.data.materials.append(mat)
```

Input names vary slightly by Blender version — if `"Base Color"` KeyErrors,
print `[i.name for i in bsdf.inputs]` first and adapt.

Common looks:
- plastic/glossy: Roughness 0.2–0.4, Metallic 0
- metal: Metallic 1.0, Roughness 0.25–0.5
- matte/fabric: Roughness 0.8–1.0
- glass: Transmission 1.0, Roughness 0.1, IOR 1.45
- emissive: Emission Color + Strength (for lamps/screens)

Multi-material objects: append several materials then set
`obj.data.polygons[i].material_index` per face.

## Lights

```python
bpy.ops.object.light_add(type='SUN', location=(4,-4,6))
bpy.context.active_object.data.energy = 4
# types: 'POINT','SUN','SPOT','AREA' — AREA with size for softboxes
```

Three-point setup for product shots: key AREA (warm, ~800W, upper
front-right), fill AREA (cool, ~300W, opposite, lower energy), rim
SPOT/SUN behind. World ambient: `bpy.context.scene.world` →
`use_nodes` → Background color/strength (~0.3–1.0) so shadows aren't
pure black.

## Camera

```python
bpy.ops.object.camera_add(location=(5,-5,3))
cam = bpy.context.active_object
bpy.context.scene.camera = cam
# Aim: track-to or manual rotation_euler; for quick framing prefer
# look(mode='camera') to check, then adjust location/rotation.
```

Field of view: `cam.data.lens` (mm, ~50 = normal, 24 = wide).

## Preview vs final

- `look(shading='rendered')` uses EEVEE-ish viewport render — good
  enough for 95% of checks, fast.
- `look(shading='material')` ignores lighting — checks assignments only.
- For a TRUE final render ask before `render_cloud`: it costs the user's
  RenderBoy credit (GPUs + frames + spend limit). Always confirm frames,
  GPU count and `max_spend_usd` with the user first. Local alternative:
  set `scene.render.engine='BLENDER_EEVEE_NEXT'` (or CYCLES low samples)
  + `bpy.ops.render.render(write_still=True)` — free but slower/blocking.

## Render settings quick reference

```python
sc = bpy.context.scene
sc.render.resolution_x = 1280; sc.render.resolution_y = 720
sc.render.filepath = "//render.png"   # next to the .blend
sc.render.image_settings.file_format = 'PNG'
# sc.render.engine = 'BLENDER_EEVEE_NEXT'  # fast preview engine
# sc.render.engine = 'CYCLES'; sc.cycles.samples = 64  # quality
```

`//` = relative to the .blend file. Render blocks Blender's UI thread —
warn the user for CYCLES/high-res.
