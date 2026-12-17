---
name: Blender Modeling
description: Write correct bpy code for Blender 5.x primitives, mode handling, and object management. Every statement must be complete — no truncated lines, no placeholder ellipsis. Models often corrupt code by merging two statements without a semicolon; avoid this by writing one line per operation.
version: 1.1.0
author: Auralyne
tags: []
---

# Blender Modeling

`execute_blender_code` runs your Python inside live Blender via `exec`.
Whatever you `print()` comes back as the tool result — print the facts
you need (names, counts, dimensions, errors), not noise.

## Code integrity rules (MUST follow)

- **One statement per line.** Never merge two operations without a semicolon.
  Wrong: `obj = bpy.context.active_object obj.name = "Cube"` → SyntaxError.
  Right: `obj = bpy.context.active_object` then `obj.name = "Cube"` on the next line.
- **Spaces only, 4 per level.** NEVER tabs. Mixed tabs/spaces = `TabError`.
- **Complete every statement.** No `...`, no `pass` placeholders, no truncated
  lines. If the script is long, split it into several calls.
- **Exact API names.** Blender 5.x uses `bpy.ops.mesh.primitive_torus_add`,
  `bpy.ops.mesh.primitive_uv_sphere_add`, `bpy.ops.mesh.primitive_cylinder_add` —
  no `primitive_torus`, no `primitive_uvsphere`, no shorthand.
- **Variable names exist.** You must declare a variable before using it:
  `obj = bpy.context.active_object` then `obj.name = "X"`, not
  `obj = bpy.context.active_object obj.name = "X"`.
- **Correct bpy module.** It is `bpy`, not `bPy`, not `Bpy`, not `by`.
- **Remove objects correctly.** Use `bpy.data.objects.remove(obj, do_unlink=True)`
  (the first argument is the object, not the name). Loop safely:
  `for ob in list(bpy.context.scene.objects): if ob.type == 'MESH': bpy.data.objects.remove(ob, do_unlink=True)`

## Object mode first

Many `bpy.ops` fail with `poll() failed` when Blender is in Edit, Paint,
Sculpt or another mode. Start mutating scripts with:

```python
if bpy.context.object and bpy.context.object.mode != 'OBJECT':
    bpy.ops.object.mode_set(mode='OBJECT')
```

## Correct primitives (Blender 5.x)

```python
bpy.ops.mesh.primitive_cube_add(size=2, location=(0,0,1))
bpy.ops.mesh.primitive_uv_sphere_add(radius=1, location=(3,0,1))
bpy.ops.mesh.primitive_cylinder_add(radius=0.5, depth=2, location=(0,3,1))
bpy.ops.mesh.primitive_torus_add(major_radius=1, minor_radius=0.3, location=(0,0,2))
bpy.ops.mesh.primitive_monkey_add(size=1, location=(0,-3,1))  # Suzanne
bpy.ops.mesh.primitive_ico_sphere_add(radius=1, location=(3,-3,1))
bpy.ops.mesh.primitive_cone_add(radius1=0.5, radius2=0, depth=2, location=(-3,3,1))
bpy.ops.mesh.primitive_grid_add(size=10, location=(0,0,0))
bpy.ops.mesh.primitive_plane_add(size=10, location=(0,0,0))
```

After ANY `bpy.ops.*_add`, the new object is `bpy.context.active_object`
— assign it to a variable immediately:

```python
obj = bpy.context.active_object
obj.name = "Hero"
```

## Variable assignment pattern

WRONG (corrupted by the model):
```python
sph = bpy.context.active_object sph.name = "Sphere"
```

RIGHT (one line per operation):
```python
sph = bpy.context.active_object
sph.name = "Sphere"
```

## Remove the default cube cleanly

```python
for ob in list(bpy.context.scene.objects):
    if ob.name == "Cube":
        bpy.data.objects.remove(ob, do_unlink=True)
```

Or delete all mesh objects:
```python
for ob in list(bpy.context.scene.objects):
    if ob.type == "MESH":
        bpy.data.objects.remove(ob, do_unlink=True)
```

## Transforms

```python
obj.location = (x, y, z)
obj.rotation_euler = (rx, ry, rz)          # radians: math.radians(45)
obj.scale = (sx, sy, sz)
```

## Modifiers

```python
bev = obj.modifiers.new("Bevel", 'BEVEL')
bev.width = 0.05
bev.segments = 3
sub = obj.modifiers.new("Sub", 'SUBSURF')
sub.levels = 2
```

## Error recovery

- `SyntaxError` → rewrite the whole `code` arg cleanly; do not patch
  one character and resend the same broken structure.
- `AttributeError: "Calling operator ... error, could not be found"` → the
  operator name is wrong for this Blender version. Use the exact names
  listed in the "Correct primitives" section above.
- `NameError: name 'bPy' is not defined` → use `bpy`, not `bPy` or `Bpy`.
- `TypeError: required parameter "object" not specified` → `remove(obj=ob, ...)`,
  not `remove(ob)`.
- Code too long / getting corrupted → split: first call creates the
  object, second call materials it, third call lights it.
