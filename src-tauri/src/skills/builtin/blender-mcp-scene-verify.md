---
name: Blender Scene & Verify
description: Inspect and verify Blender scenes — get_scene_info field selection, look() modes and shading, screenshot-driven iteration until the result matches the request.
version: 1.0.0
author: Auralyne
tags: []
---

# Blender Scene & Verify

Two tools answer "what's there" and "what does it look like". Use both —
info for facts, look for judgement.

## get_scene_info — facts as text

Args: `query` (name substring filter), `root` (subtree), `fields`
(array of field names), `limit` (default 20).

Default output: one header (counts, active object, mode) + one line per
top-level object: `name | type | location | size | hidden | children`.

- `fields`: ask for exactly what you need — e.g.
  `["location","dimensions","material","polygons"]` keeps the result
  small instead of dumping everything.
- `query`: filter to the objects you care about (`"gem"`, `"light"`).
- `root`: inspect inside a collection/parent.
- `limit`: raise only when you truly need the full list.

Use it to: confirm an object exists before modifying it, check
positions/sizes after a build step, count objects, detect the active
mode problems.

## look — the scene as an image

Args: `mode`, `target` (object names), `views`, `distance`, `shading`,
`frames`/`frame_count`, `max_size`.

| mode | What you see | Best for |
|------|--------------|----------|
| `viewport` | What the user sees right now | quick sanity check |
| `camera` | Through the scene camera | what a render would frame |
| `angles` | Target from several sides at once | **checking a model you just built** |
| `frames` | Animation strip across frames | motion checks |

`shading`: `solid` (fast shapes), `material` (colors/textures),
`rendered` (full lighting — closest to final), `wireframe`, `xray`
(see through geometry — topology/overlaps).

- `target`: object names to frame — always frame what you changed.
- `distance`: pull back when the target fills the frame.
- `max_size`: leave default unless detail matters.

## The iteration loop

1. Build step → `execute_blender_code` (prints facts).
2. `look(mode='angles', target=['YourObject'], shading='material')`.
3. Compare against the request: shape right? proportions? facing?
   materials visible? floating/clipping?
4. Fix with another small code call → look again.
5. Stop when it matches — max ~4 look iterations per feature, then
   summarize honestly what was achieved.

## Red flags in a look()

- Object tiny/dot → camera too far or object scale wrong.
- Flat single color everywhere → materials not assigned or shading
  `solid` instead of `material`/`rendered`.
- Black image → no light, or camera inside geometry.
- Overlapping/z-fighting surfaces → coincident faces, check
  `get_scene_info` positions.

## Screenshots of the USER's screen (Auralyne screen tools)

When the user says "the window is on screen 2" or asks you to check
their display, use the screen capture tools (`list_monitors`,
`capture_screen`) — NOT Blender's look(). Blender look() sees the 3D
scene; screen capture sees their actual monitor (Blender UI, renders,
other apps). `monitor_id` comes from `list_monitors` — copy it
exactly; bare `DISPLAY2` also resolves.
