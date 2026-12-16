---
name: Blender Modeling
description: Craft execute_blender_code calls that actually work — bpy patterns for primitives, meshes, transforms, collections; Python correctness rules that prevent the most common failures with local models.
version: 1.0.0
author: Auralyne
tags: []
---

# Blender Modeling

`execute_blender_code` runs your Python inside live Blender via `exec`.
Whatever you `print()` comes back as the tool result — print the facts
you need (names, counts, dimensions, errors), not noise.

## Non-negotiable Python rules

- **Spaces only, 4 per level. NEVER tabs.** Mixed tabs/spaces =
  `TabError`. Write flat code: few nesting levels, early `continue`.
- **Complete every statement.** No `...`, no `pass` placeholders, no
  truncated lines. If the script is long, split it into several calls.
- **No escaped identifiers.** `primitive\_cube\_add` is a SyntaxError —
  write `bpy.ops.mesh.primitive_cube_add` plainly inside the JSON
  string; the transport handles escaping, you don't.
- **Import at the top of each call.** The exec namespace persists but
  don't rely on it: `import bpy, bmesh, math` every time.
- **Verify object names before using them.** `bpy.data.objects["X"]`
  throws KeyError if absent — use `.get()` and print when missing.

## Object mode first

Many `bpy.ops` fail with `poll() failed` when Blender is in Edit, Paint,
Sculpt or another mode. Start mutating scripts with:

```python
if bpy.context.object and bpy.context.object.mode != 'OBJECT':
    bpy.ops.object.mode_set(mode='OBJECT')
```

## Reliable building blocks

Primitives (location/rotation in metres/radians):

```python
bpy.ops.mesh.primitive_cube_add(size=2, location=(0,0,1))
bpy.ops.mesh.primitive_uv_sphere_add(radius=1, location=(3,0,1))
bpy.ops.mesh.primitive_cylinder_add(radius=0.5, depth=2, location=(0,3,1))
bpy.ops.mesh.primitive_torus_add(major_radius=1, minor_radius=0.3, location=(0,0,2))
bpy.ops.mesh.primitive_monkey_add(size=1, location=(0,-3,1))  # Suzanne
```

After ANY `bpy.ops.*_add`, the new object is `bpy.context.active_object`
— rename and configure it immediately:

```python
obj = bpy.context.active_object
obj.name = "Hero"
obj.data.materials.append(mat)
```

Transforms:

```python
obj.location = (x, y, z)
obj.rotation_euler = (rx, ry, rz)          # radians: math.radians(45)
obj.scale = (sx, sy, sz)
```

Selection sanity before ops that need it:

```python
bpy.ops.object.select_all(action='DESELECT')
obj.select_set(True)
bpy.context.view_layer.objects.active = obj
```

Custom mesh via bmesh (when primitives aren't enough) — build verts/
faces, then `bm.to_mesh(...)`, `bm.free()`, wrap in an object:

```python
me = bpy.data.meshes.new("Gem")
ob = bpy.data.objects.new("Gem", me)
bpy.context.collection.objects.link(ob)
bm.to_mesh(me); bm.free()
```

Bevels/modifiers for nicer silhouettes:

```python
bev = obj.modifiers.new("Bev", 'BEVEL'); bev.width = 0.05; bev.segments = 3
sub = obj.modifiers.new("Sub", 'SUBSURF'); sub.levels = 2
```

Apply modifiers only when needed (`bpy.ops.object.modifier_apply`).

## Cleanup pattern

Delete the default cube and orphan data at the start of a build:

```python
for ob in list(bpy.data.objects):
    if ob.name in ("Cube", "TestCube") or ob.type == 'MESH' and ob.name.startswith("Cube"):
        bpy.data.objects.remove(ob, do_unlink=True)
```

Only delete what YOU created or obvious defaults — never wipe the
user's scene.

## Error recovery

- `SyntaxError` → rewrite the whole `code` arg cleanly; don't patch
  one character and resend the same broken structure.
- `NameError`/`AttributeError` → check the API name for THIS Blender
  version (5.x renamed some ops); simplify to a primitive +
  transforms instead of exotic ops.
- Code too long / getting corrupted → split: first call creates the
  object, second call materials it, third lights it.
