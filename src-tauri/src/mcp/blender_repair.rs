//! Pre-flight repair for Python snippets sent to Blender `execute_*_code`
//! tools. Small local models mangle bpy code in a small set of predictable
//! ways — bad casing (`bPy`), truncated identifiers (`bpy.data.m`,
//! `node_tre`), merged statements (`obj = bpy.context.active_object
//! obj.name = "X"` on one line), wrong op paths (`bpy.ops.cylinder_add`,
//! `bpy.ops.mesh.primitive_torus` without `_add`) and renamed kwargs
//! (`unlink=` instead of `do_unlink=`). Fixing the safe subset here saves
//! a Blender round-trip per error and keeps the model from brute-forcing
//! hundreds of near-identical retries.

use regex::Regex;
use std::sync::OnceLock;

pub struct RepairOutcome {
    pub code: String,
    pub fixes: Vec<String>,
}

fn re(pattern: &str) -> &'static Regex {
    static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static Regex>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut map = cache.lock().unwrap();
    if let Some(r) = map.get(pattern) {
        return *r;
    }
    let r: &'static Regex = Box::leak(Box::new(Regex::new(pattern).unwrap()));
    map.insert(pattern.to_string(), r);
    r
}

/// Primitive names the model invents, normalized to the real bpy.ops.mesh
/// primitive. `sphere` maps to uv_sphere (closest default).
fn primitive_name(raw: &str) -> &'static str {
    match raw {
        "sphere" | "uvsphere" | "uv_sphere" => "uv_sphere",
        "icosphere" | "ico_sphere" => "ico_sphere",
        "quadsphere" | "quad_sphere" => "quad_sphere",
        "cyl" | "cylinder" => "cylinder",
        "cube" => "cube",
        "cone" => "cone",
        "torus" => "torus",
        "monkey" => "monkey",
        "grid" => "grid",
        "plane" => "plane",
        "circle" => "circle",
        _ => "cube",
    }
}

const PRIMITIVES: &str =
    "cube|uvsphere|uv_sphere|icosphere|ico_sphere|quadsphere|quad_sphere|cyl|cylinder|cone|torus|monkey|grid|plane|circle|sphere";

/// Repair one line for merged statements: `<expr> <target> = value` where
/// `<expr>` ends in an object accessor (`active_object`, `context.object`…)
/// is never valid Python — the model glued the next assignment onto the
/// same line. Split it, preserving the line's indentation.
fn fix_merged_statements(line: &str, indent: &str) -> (String, bool) {
    // Group 1: dotted path ending in an object-ish accessor.
    // Group 2: the second statement's target (`name`, `name.attr`, ...).
    let pat = format!(
        r"((?:[A-Za-z_]\w*\.)*(?:active_object|active_ob|object))\b[ \t]+([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*)[ \t]*="
    );
    let caps = match re(&pat).captures(line) {
        Some(c) => c,
        None => return (line.to_string(), false),
    };
    let whole = caps.get(0).unwrap();
    // `==` comparison: the `=` we matched is the first of a pair — not an
    // assignment, leave the line alone (rust regex has no lookahead).
    if line[whole.end()..].starts_with('=') {
        return (line.to_string(), false);
    }
    let g1 = caps.get(1).unwrap().as_str();
    let g2 = caps.get(2).unwrap().as_str();
    let mut out = String::with_capacity(line.len() + indent.len() + 2);
    out.push_str(&line[..whole.start()]);
    out.push_str(g1);
    out.push('\n');
    out.push_str(indent);
    out.push_str(g2);
    out.push_str(" =");
    out.push_str(&line[whole.end()..]);
    (out, true)
}

/// Curated set of real `bpy.ops.<category>.<op>` paths used as fuzzy-repair
/// targets. Only commonly-used, stable operators are listed — the pass only
/// rewrites a path when a single candidate is a clear edit-distance winner,
/// so ops absent from this list are simply never "corrected" (they either
/// work or fail honestly in Blender).
const KNOWN_OPS: &[&str] = &[
    // mesh primitives
    "mesh.primitive_cube_add",
    "mesh.primitive_uv_sphere_add",
    "mesh.primitive_ico_sphere_add",
    "mesh.primitive_cylinder_add",
    "mesh.primitive_cone_add",
    "mesh.primitive_torus_add",
    "mesh.primitive_monkey_add",
    "mesh.primitive_grid_add",
    "mesh.primitive_plane_add",
    "mesh.primitive_circle_add",
    "mesh.primitive_quad_sphere_add",
    // mesh editing
    "mesh.extrude_region_move",
    "mesh.inset",
    "mesh.bevel",
    "mesh.loop_cut",
    "mesh.subdivide",
    "mesh.merge",
    "mesh.separate",
    "mesh.select_all",
    "mesh.flip_normals",
    "mesh.quads_convert_to_tris",
    // object
    "object.delete",
    "object.duplicate",
    "object.duplicate_move",
    "object.join",
    "object.transform_apply",
    "object.mode_set",
    "object.shade_smooth",
    "object.shade_flat",
    "object.origin_set",
    "object.parent_set",
    "object.parent_clear",
    "object.select_all",
    "object.hide_set",
    "object.light_add",
    "object.camera_add",
    "object.empty_add",
    "object.text_add",
    "object.modifier_apply",
    "object.modifier_add",
    "object.modifier_remove",
    "object.convert",
    // curve primitives
    "curve.primitive_bezier_curve_add",
    "curve.primitive_bezier_circle_add",
    "curve.primitive_nurbs_curve_add",
    "curve.primitive_nurbs_circle_add",
    // transform
    "transform.translate",
    "transform.rotate",
    "transform.resize",
    // misc
    "render.render",
    "wm.save_as_mainfile",
    "wm.open_mainfile",
    "wm.quit_blender",
    "wm.read_factory_settings",
    "material.new",
    "image.save_as",
];

/// Classic Levenshtein distance over bytes — op paths are ASCII so byte-level
/// DP is exact and fast enough (candidates are ~30 chars, ~60 targets).
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1)
                .min(cur[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Rewrite `bpy.ops.<path>` occurrences whose path is a near-miss of a known
/// operator. Conservative: the best candidate must be within
/// `max(1, len/6)` edits AND strictly closer than the runner-up, so
/// valid-but-unlisted ops, ties and genuinely different paths are left alone.
fn fuzzy_ops_pass(code: &str) -> (String, bool) {
    let pat = re(r"bpy\.ops\.([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*)");
    let mut out = String::with_capacity(code.len());
    let mut last = 0usize;
    let mut changed = false;
    for caps in pat.captures_iter(code) {
        let whole = caps.get(0).unwrap();
        let cand = caps.get(1).unwrap().as_str();
        if KNOWN_OPS.contains(&cand) {
            continue;
        }
        let limit = (cand.len() / 6).max(1);
        let mut best: Option<(&str, usize)> = None;
        let mut second = usize::MAX;
        for op in KNOWN_OPS {
            let d = edit_distance(cand, op);
            match best {
                Some((_, bd)) if d >= bd => {
                    if d < second {
                        second = d;
                    }
                }
                _ => {
                    if let Some((_, bd)) = best {
                        second = bd.min(second);
                    }
                    best = Some((op, d));
                }
            }
        }
        if let Some((op, d)) = best {
            // Strict winner only: ties are left untouched rather than
            // guessed at.
            if d <= limit && second > d {
                out.push_str(&code[last..whole.start()]);
                out.push_str("bpy.ops.");
                out.push_str(op);
                last = whole.end();
                changed = true;
            }
        }
    }
    if !changed {
        return (code.to_string(), false);
    }
    out.push_str(&code[last..]);
    (out, true)
}

pub fn repair(code: &str) -> RepairOutcome {
    let mut fixes: Vec<String> = Vec::new();
    let mut out = code.to_string();
    let note = |name: &str, fixes: &mut Vec<String>| {
        if !fixes.iter().any(|f| f == name) {
            fixes.push(name.to_string());
        }
    };

    // 1. Merged statements — line by line so indentation is known.
    {
        let mut lines: Vec<String> = Vec::with_capacity(out.lines().count() + 4);
        let mut changed = false;
        for line in out.split_inclusive('\n') {
            let body = line.strip_suffix('\n').unwrap_or(line);
            let indent: String = body.chars().take_while(|c| c.is_whitespace()).collect();
            let (fixed, did) = fix_merged_statements(body, &indent);
            if did {
                changed = true;
                // `fixed` may itself contain a newline; keep the trailing \n.
                if line.ends_with('\n') {
                    lines.push(format!("{}\n", fixed.trim_end_matches('\n')));
                } else {
                    lines.push(fixed);
                }
            } else {
                lines.push(line.to_string());
            }
        }
        if changed {
            out = lines.concat();
            note("split merged statements onto separate lines", &mut fixes);
        }
    }

    // 2. bpy module casing: bPy / Bpy / BPY / bPY … → bpy
    {
        let new = re(r"\b[Bb][Pp][Yy]\b").replace_all(&out, "bpy").into_owned();
        if new != out {
            out = new;
            note("bPy→bpy casing", &mut fixes);
        }
    }

    // 3. Common wrong namespaces / truncated paths.
    let namespace_fixes: &[(&str, &str, &str)] = &[
        (r"\bbpy\.psi\b", "bpy.ops", "bpy.psi→bpy.ops"),
        (r"\bbpy\.context\.mesh\.", "bpy.ops.mesh.", "bpy.context.mesh→bpy.ops.mesh"),
        (r"\bbpy\.data\.ob\b", "bpy.data.objects", "bpy.data.ob→bpy.data.objects"),
        (r"\bnode_tre\b", "node_tree", "node_tre→node_tree"),
        (r"\bactive_ob\b", "active_object", "active_ob→active_object"),
    ];
    for (pat, to, label) in namespace_fixes {
        let new = re(pat).replace_all(&out, *to).into_owned();
        if new != out {
            out = new;
            note(label, &mut fixes);
        }
    }

    // 4. Lowercase full bpy.ops.<path> — op names are always lowercase.
    {
        let new = re(r"bpy\.ops\.[A-Za-z_][\w.]*")
            .replace_all(&out, |m: &regex::Captures| m[0].to_lowercase())
            .into_owned();
        if new != out {
            out = new;
            note("lowercased bpy.ops path", &mut fixes);
        }
    }

    // 5. `bpy.ops.primitive_*` missing the `mesh.` category.
    {
        let new = re(r"bpy\.ops\.primitive_")
            .replace_all(&out, "bpy.ops.mesh.primitive_")
            .into_owned();
        if new != out {
            out = new;
            note("bpy.ops.primitive_→bpy.ops.mesh.primitive_", &mut fixes);
        }
    }

    // 6. `bpy.ops.<prim>` / `bpy.ops.<prim>_add` shorthand → full primitive op.
    {
        let pat = format!(r"bpy\.ops\.({})(?:_add)?\s*\(", PRIMITIVES);
        let new = re(&pat)
            .replace_all(&out, |c: &regex::Captures| {
                format!("bpy.ops.mesh.primitive_{}_add(", primitive_name(&c[1]))
            })
            .into_owned();
        if new != out {
            out = new;
            note("bpy.ops.<prim>→bpy.ops.mesh.primitive_*_add", &mut fixes);
        }
    }

    // 7. `bpy.ops.mesh.<prim>_add` (missing `primitive_` infix).
    {
        let pat = format!(r"bpy\.ops\.mesh\.({})_add\s*\(", PRIMITIVES);
        let new = re(&pat)
            .replace_all(&out, |c: &regex::Captures| {
                format!("bpy.ops.mesh.primitive_{}_add(", primitive_name(&c[1]))
            })
            .into_owned();
        if new != out {
            out = new;
            note("bpy.ops.mesh.<prim>_add→primitive_*_add", &mut fixes);
        }
    }

    // 8. primitive name normalization + missing `_add` suffix.
    {
        // primitive_uvsphere_add → primitive_uv_sphere_add etc.
        let pat = format!(r"primitive_(uvsphere|icosphere|quadsphere|cyl|sphere)_add");
        let new = re(&pat)
            .replace_all(&out, |c: &regex::Captures| {
                format!("primitive_{}_add", primitive_name(&c[1]))
            })
            .into_owned();
        if new != out {
            out = new;
            note("normalized primitive name", &mut fixes);
        }
        // primitive_torus( → primitive_torus_add( (no _add suffix at all)
        let pat = format!(r"primitive_({})(\s*\()", PRIMITIVES);
        let new = re(&pat)
            .replace_all(&out, |c: &regex::Captures| {
                format!("primitive_{}_add{}", primitive_name(&c[1]), &c[2])
            })
            .into_owned();
        // Guard: the previous pass must not have touched names already ending
        // in _add — the pattern requires `(` right after the bare name, and
        // `_add` contains no `(` so `primitive_cube_add(` is safe (the regex
        // would need `cube(` — `cube_add(` has `_` after cube).
        if new != out {
            out = new;
            note("added missing _add suffix", &mut fixes);
        }
    }

    // 9. Fuzzy bpy.ops.* — near-miss operator paths (`primitive_cubeadd`,
    // `tranform_apply`, `primitve_cube_add`) repaired against a curated
    // list of real operators via edit distance. Runs after the deterministic
    // primitive fixes so it only sees what they could not resolve.
    {
        let (new, changed) = fuzzy_ops_pass(&out);
        if changed {
            out = new;
            note("fuzzy bpy.ops path repair", &mut fixes);
        }
    }

    // 10. `bpy.ops.object.mode(mode=…)` / `mode_mode_set` → `mode_set`.
    {
        let new = re(r"bpy\.ops\.object\.mode(?:_mode_set)?\s*\(")
            .replace_all(&out, "bpy.ops.object.mode_set(")
            .into_owned();
        if new != out {
            out = new;
            note("bpy.ops.object.mode→mode_set", &mut fixes);
        }
    }

    // 11. `unlink=` kwarg on objects.remove → `do_unlink=` (line-scoped).
    {
        let mut lines: Vec<String> = Vec::with_capacity(out.lines().count());
        let mut changed = false;
        for line in out.split_inclusive('\n') {
            if line.contains(".remove(") {
                let new = re(r"\bunlink\s*=")
                    .replace_all(line, "do_unlink=")
                    .into_owned();
                if new != *line {
                    changed = true;
                    lines.push(new);
                    continue;
                }
            }
            lines.push(line.to_string());
        }
        if changed {
            out = lines.concat();
            note("unlink=→do_unlink=", &mut fixes);
        }
    }

    // 12. `do_unlink=Tr` → `do_unlink=True` (truncated literal).
    {
        let new = re(r"do_unlink\s*=\s*Tr\b")
            .replace_all(&out, "do_unlink=True")
            .into_owned();
        if new != out {
            out = new;
            note("do_unlink=Tr→True", &mut fixes);
        }
    }

    // 13. Bracket balance + missing call parens — runs LAST so it sees the
    // final text. `math.hypot cx, cy` and `for i in range(4:` are the
    // classic small-model manglings a SyntaxError round-trip can't fix.
    {
        let bal = crate::codefix::balance_python(&out);
        if bal.code != out {
            out = bal.code;
            for f in bal.fixes {
                note(&f, &mut fixes);
            }
        }
    }

    RepairOutcome { code: out, fixes }
}

/// Blender bpy cheat-sheet appended to `describe_mcp` results for
/// Blender-bridge connectors — the model sees the rules in the same
/// response that lists `execute_blender_code`, right before it writes code.
pub const BPY_RULES: &str = "\
[bpy rules — apply to every execute_blender_code call]
- Primitives (Blender 5.x, ALL end in _add): bpy.ops.mesh.primitive_cube_add, \
primitive_uv_sphere_add, primitive_ico_sphere_add, primitive_cylinder_add, \
primitive_cone_add, primitive_torus_add, primitive_monkey_add, primitive_grid_add, \
primitive_plane_add, primitive_circle_add, primitive_quad_sphere_add.
- ONE Python statement per line, 4-space indent, `import bpy` first, `bpy` lowercase.
- Delete objects: bpy.data.objects.remove(ob, do_unlink=True) — pass the OBJECT, \
never its name; never use unlink=.
- bpy.ops.* are operators, NOT iterable and NOT attributes of bpy.data — call them \
directly. bpy.data.objects / bpy.data.materials / bpy.context.object are the \
collections to use.
- Context matters: bpy.ops.* poll() fails in Edit/Sculpt mode — start scripts with \
`if bpy.context.object and bpy.context.object.mode != 'OBJECT': \
bpy.ops.object.mode_set(mode='OBJECT')` when touching existing objects.
- After ANY bpy.ops.*_add, the new object is bpy.context.active_object — grab and \
name it on the NEXT line: `ob = bpy.context.active_object` then `ob.name = 'X'`.
- Materials: bpy.data.materials.new('Name'), mat.use_nodes=True, then \
mat.node_tree.nodes / .links. Assign: obj.data.materials.append(mat).
- Keep scripts SMALL: build the scene in 2-4 execute_blender_code calls \
(geometry, then materials/lights, then camera/render) instead of one giant script.
- If a call fails, READ the traceback and fix THAT line — do not resend a \
near-identical script.";

#[cfg(test)]
mod tests {
    use super::repair;

    #[test]
    fn fixes_merged_statements() {
        let code = "import bpy\nsph = bpy.context.active_object sph.name = \"Sphere\"\n";
        let r = repair(code);
        assert!(r.code.contains("active_object\nsph.name = \"Sphere\""), "{}", r.code);
        assert!(r.fixes.iter().any(|f| f.contains("merged")));
    }

    #[test]
    fn fixes_merged_statements_inside_function() {
        let code = "def f():\n    ob = bpy.context.object ob.name = \"X\"\n";
        let r = repair(code);
        assert!(r.code.contains("bpy.context.object\n    ob.name"), "{}", r.code);
    }

    #[test]
    fn does_not_touch_valid_assignment() {
        let code = "x = bpy.context.active_object\nname = \"ok\"\n";
        let r = repair(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn fixes_casing_and_kwargs() {
        let code = "import bPy\nbPy.data.objects.remove(ob, unlink=True)\n";
        let r = repair(code);
        assert!(r.code.contains("import bpy"));
        assert!(r.code.contains("do_unlink=True"));
        assert!(!r.code.contains(", unlink="));
    }

    #[test]
    fn fixes_primitive_variants() {
        for (bad, good) in [
            ("bpy.ops.mesh.primitive_torus(", "bpy.ops.mesh.primitive_torus_add("),
            ("bpy.ops.mesh.prIMITIVE_cube_add(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.cylinder_add(", "bpy.ops.mesh.primitive_cylinder_add("),
            ("bpy.ops.torus_add(", "bpy.ops.mesh.primitive_torus_add("),
            ("bpy.ops.mesh.primitive_uvsphere_add(", "bpy.ops.mesh.primitive_uv_sphere_add("),
            ("bpy.ops.primitive_plane_add(", "bpy.ops.mesh.primitive_plane_add("),
            ("bpy.ops.mesh.sphere_add(", "bpy.ops.mesh.primitive_uv_sphere_add("),
        ] {
            let r = repair(&format!("{}size=1)", bad));
            assert!(r.code.contains(good), "{} -> {}", bad, r.code);
        }
    }

    #[test]
    fn fixes_misc_paths() {
        let code = "bpy.psi.mesh.sphere_add()\nbpy.context.mesh.primitive_cube_add()\nbpy.data.ob.remove(x)\nmat.node_tre\nbpy.context.active_ob\n";
        let r = repair(code);
        assert!(r.code.contains("bpy.ops.mesh.primitive_uv_sphere_add"), "{}", r.code);
        assert!(r.code.contains("bpy.ops.mesh.primitive_cube_add"), "{}", r.code);
        assert!(r.code.contains("bpy.data.objects.remove"), "{}", r.code);
        assert!(r.code.contains("node_tree"), "{}", r.code);
        assert!(r.code.contains("active_object"), "{}", r.code);
    }

    #[test]
    fn fixes_reported_heightmap_snippet() {
        // Exact failure from the field: `math.hypot cx, cy` missing call
        // parens + `max(0 int(round(base)))` missing comma.
        let code = "import bpy, json, math, random\nrandom.seed(42)\nN = 44\nh = []\nfor y in range(N):\n    row = []\n    for x in range(N):\n        cx = x - N*0.5\n        cy = y - N*0.5\n        r = math.hypot cx, cy / (N*0.55)\n        n = 2.0*math.sin(x*0.55)*math.cos(y*0.6)\n        base = (1.15 - r*r) * 13 + n\n        row.append(max(0 int(round(base))))\n    h.append(row)\n";
        let r = repair(code);
        assert!(r.code.contains("math.hypot(cx, cy)"), "{}", r.code);
        assert!(r.code.contains("range(N):"), "{}", r.code);
    }

    #[test]
    fn fuzzy_fixes_near_miss_ops() {
        for (bad, good) in [
            ("bpy.ops.mesh.primitive_cubeadd(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.object.tranform_apply(", "bpy.ops.object.transform_apply("),
            ("bpy.ops.mesh.primitve_cube_add(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.mesh.primitive_tor_add(", "bpy.ops.mesh.primitive_torus_add("),
            ("bpy.ops.transform.translat(", "bpy.ops.transform.translate("),
        ] {
            let r = repair(&format!("{}size=1)", bad));
            assert!(r.code.contains(good), "{} -> {}", bad, r.code);
        }
    }

    #[test]
    fn fuzzy_leaves_valid_and_unknown_ops() {
        // Exact known ops and unlisted-but-valid paths must pass through.
        let code = "bpy.ops.mesh.primitive_cube_add(size=1)\nbpy.ops.export_scene.fbx(filepath='x.fbx')\nbpy.ops.mesh.select_mode(type='VERT')\n";
        let r = repair(code);
        assert_eq!(r.code, code, "{}", r.code);
    }

    #[test]
    fn valid_code_untouched() {
        let code = "import bpy\nbpy.ops.mesh.primitive_cube_add(size=2, location=(0,0,1))\nob = bpy.context.active_object\nob.name = 'Cube'\nbev = ob.modifiers.new('Bevel', 'BEVEL')\n";
        let r = repair(code);
        assert_eq!(r.code, code);
        assert!(r.fixes.is_empty());
    }

    // ---- fuzzy bpy.ops battery -------------------------------------------------

    #[test]
    fn fuzzy_fixes_field_reported_patterns() {
        // Shapes actually observed in production tool-call failures.
        for (bad, good) in [
            ("bpy.ops.mesh.primitive_cubeadd(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.mesh.primitive_cube_ad(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.mesh.primitive_cube_addd(", "bpy.ops.mesh.primitive_cube_add("),
            ("bpy.ops.object.tranform_apply(", "bpy.ops.object.transform_apply("),
            ("bpy.ops.object.transfrom_apply(", "bpy.ops.object.transform_apply("),
            ("bpy.ops.object.modifier_aply(", "bpy.ops.object.modifier_apply("),
            ("bpy.ops.mesh.primitve_plane_add(", "bpy.ops.mesh.primitive_plane_add("),
            ("bpy.ops.mesh.primitive_uv_sphereadd(", "bpy.ops.mesh.primitive_uv_sphere_add("),
            ("bpy.ops.curve.primitive_bezier_curv_add(", "bpy.ops.curve.primitive_bezier_curve_add("),
            ("bpy.ops.transform.rotat(", "bpy.ops.transform.rotate("),
            ("bpy.ops.render.rende(", "bpy.ops.render.render("),
            ("bpy.ops.wm.save_as_mainfilee(", "bpy.ops.wm.save_as_mainfile("),
            ("bpy.ops.mesh.primitive_monkey_addd(", "bpy.ops.mesh.primitive_monkey_add("),
        ] {
            let r = repair(&format!("{}size=1)", bad));
            assert!(r.code.contains(good), "{} -> {}", bad, r.code);
        }
    }

    #[test]
    fn fuzzy_pipeline_interaction_missing_mesh_prefix() {
        // `bpy.ops.primitive_cubeadd(` → step 5 adds `mesh.` → fuzzy fixes it.
        let r = repair("bpy.ops.primitive_cubeadd(size=1)\n");
        assert!(r.code.contains("bpy.ops.mesh.primitive_cube_add("), "{}", r.code);
    }

    #[test]
    fn fuzzy_fixes_multiple_bad_ops_in_one_script() {
        let code = "import bpy\nbpy.ops.mesh.primitive_cubeadd(size=1)\nbpy.ops.object.tranform_apply()\nbpy.ops.mesh.primitive_tor_add(size=1)\n";
        let r = repair(code);
        assert!(r.code.contains("primitive_cube_add("), "{}", r.code);
        assert!(r.code.contains("transform_apply("), "{}", r.code);
        assert!(r.code.contains("primitive_torus_add("), "{}", r.code);
    }

    #[test]
    fn fuzzy_never_touches_valid_unlisted_ops() {
        // Real bpy.ops paths that are NOT in KNOWN_OPS must survive: the
        // distance threshold + strict-winner rule is the only protection.
        for line in [
            "bpy.ops.export_scene.fbx(filepath='x.fbx')",
            "bpy.ops.import_scene.gltf(filepath='x.gltf')",
            "bpy.ops.mesh.select_mode(type='VERT', action='TOGGLE')",
            "bpy.ops.object.shade_auto_smooth(angle=0.5)",
            "bpy.ops.object.light_add(type='SUN', location=(0,0,5))",
            "bpy.ops.mesh.normals_make_consistent(inside=False)",
            "bpy.ops.wm.read_factory_settings(use_empty=True)",
            "bpy.ops.outliner.orphans_purge(do_recursive=True)",
        ] {
            let r = repair(&format!("{}\n", line));
            assert!(r.code.contains(line), "{} -> {}", line, r.code);
        }
    }

    #[test]
    fn fuzzy_rejects_distant_candidates() {
        // Ops that look vaguely bpy-ish but are nowhere near a known op.
        for line in [
            "bpy.ops.mesh.bevel_edges(weight=0.5)",
            "bpy.ops.object.vertex_group_assign()",
            "bpy.ops.image.pack()",
        ] {
            let r = repair(&format!("{}\n", line));
            assert!(r.code.contains(line), "{} -> {}", line, r.code);
        }
    }

    #[test]
    fn fuzzy_sphere_add_maps_to_uv_sphere() {
        // `primitive_sphere_add` does not exist in Blender 4.x/5.x; the
        // closest real op is uv_sphere_add (documented repair behaviour).
        let r = repair("bpy.ops.mesh.primitive_sphere_add(size=1)\n");
        assert!(r.code.contains("primitive_uv_sphere_add("), "{}", r.code);
    }

    #[test]
    fn fuzzy_respects_distance_limit_boundary() {
        // `bpy.ops.object.del()` — 3 edits from delete, len 12 → limit 2 →
        // too far, must NOT be rewritten to delete.
        let r = repair("bpy.ops.object.del()\n");
        assert!(r.code.contains("bpy.ops.object.del()"), "{}", r.code);
    }

    #[test]
    fn fuzzy_ignores_non_ops_paths() {
        // Only `bpy.ops.` paths are candidates — bpy.data / attributes stay.
        let code = "bpy.data.meshes.new('m')\nobj.modifiers.new('b','BEVEL')\nbpy.context.scene.render.engine='BLENDER_EEVEE'\n";
        let r = repair(code);
        assert_eq!(r.code, code, "{}", r.code);
    }

    #[test]
    fn fuzzy_matches_inside_fstring_text() {
        // Documented trade-off: like every other repair pass, the fuzzy
        // matcher works on raw text — `bpy.ops.` inside a string literal is
        // also rewritten. Kept as a regression pin, not a desired feature.
        let r = repair("print(\"call bpy.ops.mesh.primitive_cubeadd()\")\n");
        assert!(r.code.contains("primitive_cube_add"), "{}", r.code);
    }
}
