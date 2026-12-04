//! Small typed JSON surface over the in-crate mesh kernel.
//!
//! `eval` accepts one bounded, deterministic operation request and returns a
//! compact report. Mesh data stays inside this crate.

use crate::mesh::{
    walsy_bend, walsy_bevel, walsy_box, walsy_cone, walsy_csg, walsy_cylinder, walsy_decimate,
    walsy_extrude, walsy_inset, walsy_loft, walsy_pipe, walsy_revolve, walsy_shear, walsy_sphere,
    walsy_subdivide, walsy_sweep, walsy_taper, walsy_torus, walsy_translate, walsy_tube,
    walsy_twist, Bvh, CsgOp, PolyMesh, Vec3,
};
use serde_json::{json, Map, Value};

const MAX_SEGS: usize = 256;

fn num(spec: &Map<String, Value>, key: &str, default: f64) -> Result<f64, String> {
    match spec.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{key} must be a finite number")),
    }
}

fn count(spec: &Map<String, Value>, key: &str, default: usize) -> Result<usize, String> {
    let n = match spec.get(key) {
        None => default,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| format!("{key} must be a non-negative integer"))? as usize,
    };
    Ok(n.clamp(2, MAX_SEGS))
}

fn vec3(spec: &Map<String, Value>, key: &str, default: [f64; 3]) -> Result<Vec3, String> {
    match spec.get(key) {
        None => Ok(Vec3::new(default[0], default[1], default[2])),
        Some(v) => {
            let a = v
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or_else(|| format!("{key} must be [x, y, z]"))?;
            let mut out = [0.0; 3];
            for (i, x) in a.iter().enumerate() {
                out[i] = x
                    .as_f64()
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| format!("{key}[{i}] must be a finite number"))?;
            }
            Ok(Vec3::new(out[0], out[1], out[2]))
        }
    }
}

fn points(spec: &Map<String, Value>, key: &str) -> Result<Vec<Vec3>, String> {
    let a = spec
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be an array of [x, y, z]"))?;
    if a.len() < 2 || a.len() > 1024 {
        return Err(format!("{key} must hold 2..=1024 points"));
    }
    a.iter()
        .map(|p| {
            let p = p.as_array().filter(|p| p.len() == 3).ok_or("point needs 3 coordinates")?;
            let mut out = [0.0; 3];
            for (i, x) in p.iter().enumerate() {
                out[i] = x
                    .as_f64()
                    .filter(|x| x.is_finite())
                    .ok_or("coordinate must be a finite number")?;
            }
            Ok(Vec3::new(out[0], out[1], out[2]))
        })
        .collect()
}

fn pairs(spec: &Map<String, Value>, key: &str) -> Result<Vec<[f64; 2]>, String> {
    let a = spec
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be an array of [a, b]"))?;
    if a.len() < 2 || a.len() > 1024 {
        return Err(format!("{key} must hold 2..=1024 pairs"));
    }
    a.iter()
        .map(|p| {
            let p = p.as_array().filter(|p| p.len() == 2).ok_or("pair needs 2 values")?;
            let mut out = [0.0; 2];
            for (i, x) in p.iter().enumerate() {
                out[i] = x
                    .as_f64()
                    .filter(|x| x.is_finite())
                    .ok_or("value must be a finite number")?;
            }
            Ok(out)
        })
        .collect()
}

fn axis(spec: &Map<String, Value>) -> usize {
    match spec.get("axis").and_then(Value::as_str) {
        Some("y") => 1,
        Some("z") => 2,
        _ => 0,
    }
}

/// Build a mesh from a nested primitive/deform request.
fn mesh_from(spec: &Value) -> Result<PolyMesh, String> {
    let map = spec.as_object().ok_or("mesh must be an object")?;
    let op = map.get("op").and_then(Value::as_str).ok_or("mesh needs op")?;
    let mesh = match op {
        "box" => walsy_box(vec3(map, "size", [1.0, 1.0, 1.0])?),
        "sphere" => walsy_sphere(
            num(map, "radius", 1.0)?,
            count(map, "segs", 24)?,
            count(map, "rings", 12)?,
        ),
        "cylinder" => walsy_cylinder(
            num(map, "radius", 1.0)?,
            num(map, "height", 1.0)?,
            count(map, "segs", 24)?,
        ),
        "cone" => walsy_cone(
            num(map, "radius", 1.0)?,
            num(map, "height", 1.0)?,
            count(map, "segs", 24)?,
        ),
        "torus" => walsy_torus(
            num(map, "major", 1.0)?,
            num(map, "minor", 0.25)?,
            count(map, "segs", 24)?,
            count(map, "rings", 12)?,
        ),
        "revolve" => walsy_revolve(&pairs(map, "profile")?, count(map, "segs", 24)?),
        "extrude" => walsy_extrude(&pairs(map, "polygon")?, num(map, "height", 1.0)?),
        "pipe" => walsy_pipe(
            num(map, "outer", 1.0)?,
            num(map, "inner", 0.5)?,
            num(map, "height", 1.0)?,
            count(map, "segs", 24)?,
        ),
        "tube" => walsy_tube(
            &points(map, "path")?,
            num(map, "radius", 0.25)?,
            count(map, "segs", 16)?,
        ),
        "sweep" => walsy_sweep(&pairs(map, "profile")?, &points(map, "path")?),
        "loft" => {
            let rings = map
                .get("rings")
                .and_then(Value::as_array)
                .ok_or("rings must be an array")?;
            if rings.len() < 2 || rings.len() > 256 {
                return Err("rings must hold 2..=256 rings".into());
            }
            let mut built = Vec::with_capacity(rings.len());
            for ring in rings {
                let ring = ring.as_array().ok_or("ring must be an array")?;
                let mut out = Vec::with_capacity(ring.len());
                for p in ring {
                    let p = p.as_array().filter(|p| p.len() == 3).ok_or("ring point needs 3 values")?;
                    let mut xyz = [0.0; 3];
                    for (i, v) in p.iter().enumerate() {
                        xyz[i] = v
                            .as_f64()
                            .filter(|v| v.is_finite())
                            .ok_or("ring coordinate must be finite")?;
                    }
                    out.push(Vec3::new(xyz[0], xyz[1], xyz[2]));
                }
                built.push(out);
            }
            walsy_loft(&built)
        }
        "bevel" => walsy_bevel(&mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?, num(map, "distance", 0.1)?),
        "inset" => walsy_inset(&mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?, num(map, "distance", 0.1)?),
        "subdivide" => walsy_subdivide(&mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?),
        "decimate" => walsy_decimate(
            &mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?,
            num(map, "cell", 0.1)?,
        ),
        "bend" => walsy_bend(&mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?, num(map, "angle", 0.5)?),
        "twist" => walsy_twist(&mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?, num(map, "angle", 0.5)?),
        "taper" => walsy_taper(
            &mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?,
            axis(map),
            num(map, "factor", 0.5)?,
        ),
        "shear" => walsy_shear(
            &mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?,
            axis(map),
            num(map, "amount", 0.5)?,
        ),
        other => return Err(format!("unsupported mesh op {other}")),
    };
    Ok(mesh)
}

fn report(op: &str, mesh: &PolyMesh) -> Value {
    let inv = mesh.invariants();
    json!({
        "op": op,
        "ok": true,
        "vertices": inv.verts,
        "triangles": inv.tris,
        "watertight": inv.watertight,
        "volume": inv.volume,
        "surface_area": inv.surface_area,
        "euler": inv.euler,
        "genus": inv.genus,
        "components": inv.components,
        "boundary_edges": inv.boundary_edges,
        "non_manifold_edges": inv.non_manifold_edges,
        "degenerate_faces": inv.degenerate_faces,
        "size": inv.size,
    })
}

fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 11
}

fn fuzz(seed: u64, requests: usize) -> Result<Value, String> {
    if requests == 0 || requests > 10_000 {
        return Err("count must be 1..=10000".into());
    }
    let mut state = seed;
    let mut mesh = walsy_box(Vec3::new(1.0, 1.0, 1.0));
    let mut applied = 0usize;
    for i in 0..requests {
        match lcg(&mut state) % 10 {
            0 => mesh = walsy_box(Vec3::new(1.0, 1.0, 1.0)),
            1 => mesh = walsy_sphere(0.75, 12, 8),
            2 => mesh = walsy_cylinder(0.6, 1.5, 12),
            3 => mesh = walsy_cone(0.6, 1.5, 12),
            4 => mesh = walsy_torus(1.0, 0.25, 12, 8),
            5 => mesh = walsy_subdivide(&mesh),
            6 => mesh = walsy_twist(&mesh, 0.1 * (i % 7) as f64),
            7 => mesh = walsy_inset(&mesh, 0.01),
            8 => {
                let other = walsy_box(Vec3::new(0.75, 0.75, 0.75));
                mesh = walsy_csg(&mesh, &walsy_translate(&other, Vec3::new(0.2, 0.2, 0.2)), CsgOp::Union);
            }
            _ => mesh = walsy_decimate(&mesh, 0.2),
        }
        applied += 1;
        if mesh.verts.len() > 5_000 || mesh.faces.len() > 5_000 {
            mesh = walsy_box(Vec3::new(1.0, 1.0, 1.0));
        }
    }
    let inv = mesh.invariants();
    if inv.nan_verts != 0 || inv.verts == 0 || inv.faces == 0 || !inv.volume.is_finite() {
        return Err("fuzz produced an invalid mesh".into());
    }
    let mut out = report("fuzz", &mesh);
    if let Value::Object(ref mut m) = out {
        m.insert("seed".into(), json!(seed));
        m.insert("count".into(), json!(applied));
    }
    Ok(out)
}

/// Evaluate one mesh request. Every op is deterministic and bounded.
pub fn eval(spec: &Value) -> Result<Value, String> {
    let map = spec.as_object().ok_or("request must be an object")?;
    let op = map.get("op").and_then(Value::as_str).ok_or("request needs op")?;
    match op {
        "union" | "subtract" | "intersect" => {
            let a = mesh_from(map.get("a").ok_or("missing a")?)?;
            let b = mesh_from(map.get("b").ok_or("missing b")?)?;
            let kind = match op {
                "union" => CsgOp::Union,
                "subtract" => CsgOp::Subtract,
                _ => CsgOp::Intersect,
            };
            Ok(report(op, &walsy_csg(&a, &b, kind)))
        }
        "raycast" => {
            let mesh = mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?;
            let origin = vec3(map, "origin", [-2.0, 0.0, 0.0])?;
            let dir = vec3(map, "dir", [1.0, 0.0, 0.0])?;
            let bvh = Bvh::build(&mesh);
            let mut out = report(op, &mesh);
            if let Value::Object(ref mut m) = out {
                m.insert(
                    "hit".into(),
                    match bvh.raycast(origin, dir) {
                        Some(hit) => json!({"face": hit.face, "t": hit.t, "point": hit.point.to_array()}),
                        None => Value::Null,
                    },
                );
            }
            Ok(out)
        }
        "nearest" => {
            let mesh = mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?;
            let point = vec3(map, "point", [2.0, 2.0, 2.0])?;
            let bvh = Bvh::build(&mesh);
            let mut out = report(op, &mesh);
            if let Value::Object(ref mut m) = out {
                match bvh.nearest(point) {
                    Some(hit) => {
                        m.insert("distance".into(), json!(hit.point.sub(point).length()));
                        m.insert("point".into(), json!(hit.point.to_array()));
                        m.insert("face".into(), json!(hit.face));
                    }
                    None => {
                        m.insert("distance".into(), Value::Null);
                        m.insert("point".into(), Value::Null);
                    }
                }
            }
            Ok(out)
        }
        "invariants" => {
            let mesh = mesh_from(&map.get("mesh").cloned().unwrap_or(json!({"op": "box"})))?;
            Ok(report(op, &mesh))
        }
        "fuzz" => {
            let seed = map.get("seed").and_then(Value::as_u64).unwrap_or(7);
            let n = map.get("count").and_then(Value::as_u64).unwrap_or(1_000) as usize;
            fuzz(seed, n)
        }
        "box" | "sphere" | "cylinder" | "cone" | "torus" | "revolve" | "extrude" | "tube"
        | "pipe" | "loft" | "sweep" | "bevel" | "inset" | "subdivide" | "decimate" | "bend"
        | "twist" | "taper" | "shear" => Ok(report(op, &mesh_from(spec)?)),
        other => Err(format!("unsupported op {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_op_reports_ok_and_is_deterministic() {
        let cases = [
            json!({"op": "box", "size": [2.0, 2.0, 2.0]}),
            json!({"op": "sphere", "radius": 1.0, "segs": 12, "rings": 8}),
            json!({"op": "cylinder", "radius": 1.0, "height": 2.0, "segs": 12}),
            json!({"op": "cone", "radius": 1.0, "height": 2.0, "segs": 12}),
            json!({"op": "torus", "major": 2.0, "minor": 0.5, "segs": 12, "rings": 8}),
            json!({"op": "revolve", "profile": [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], "segs": 12}),
            json!({"op": "extrude", "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], "height": 1.0}),
            json!({"op": "pipe", "outer": 1.0, "inner": 0.5, "height": 1.0, "segs": 12}),
            json!({"op": "tube", "path": [[0.0, 0.0, 0.0], [0.0, 0.0, 2.0]], "radius": 0.5, "segs": 12}),
            json!({"op": "sweep", "profile": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], "path": [[0.0, 0.0, 0.0], [0.0, 0.0, 2.0]]}),
            json!({"op": "loft", "rings": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [[0.0, 0.0, 2.0], [1.0, 0.0, 2.0], [0.0, 1.0, 2.0]]]}),
            json!({"op": "bevel", "mesh": {"op": "box"}, "distance": 0.1}),
            json!({"op": "inset", "mesh": {"op": "box"}, "distance": 0.1}),
            json!({"op": "subdivide", "mesh": {"op": "box"}}),
            json!({"op": "decimate", "mesh": {"op": "subdivide", "mesh": {"op": "box"}}, "cell": 0.6}),
            json!({"op": "bend", "mesh": {"op": "box"}, "angle": 0.5}),
            json!({"op": "twist", "mesh": {"op": "box"}, "angle": 0.5}),
            json!({"op": "taper", "mesh": {"op": "box"}, "axis": "x", "factor": 0.5}),
            json!({"op": "shear", "mesh": {"op": "box"}, "axis": "x", "amount": 0.5}),
            json!({"op": "union", "a": {"op": "box"}, "b": {"op": "box", "size": [0.5, 0.5, 0.5]}}),
            json!({"op": "subtract", "a": {"op": "box"}, "b": {"op": "box", "size": [0.5, 0.5, 0.5]}}),
            json!({"op": "intersect", "a": {"op": "box"}, "b": {"op": "box", "size": [0.5, 0.5, 0.5]}}),
            json!({"op": "raycast", "mesh": {"op": "box"}, "origin": [-2.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0]}),
            json!({"op": "nearest", "mesh": {"op": "box"}, "point": [2.0, 0.0, 0.0]}),
            json!({"op": "invariants", "mesh": {"op": "box"}}),
            json!({"op": "fuzz", "seed": 3, "count": 24}),
        ];
        for case in cases {
            let first = eval(&case).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_eq!(first.get("ok"), Some(&Value::Bool(true)), "{case}");
            let second = eval(&case).unwrap();
            assert_eq!(first, second, "{case} not deterministic");
        }
    }

    #[test]
    fn raycast_and_nearest_hit_the_box() {
        let hit = eval(&json!({
            "op": "raycast",
            "mesh": {"op": "box"},
            "origin": [-2.0, 0.0, 0.0],
            "dir": [1.0, 0.0, 0.0]
        }))
        .unwrap();
        let t = hit["hit"]["t"].as_f64().unwrap();
        assert!((t - 1.5).abs() < 1e-9, "{hit}");
        let near = eval(&json!({
            "op": "nearest",
            "mesh": {"op": "box"},
            "point": [2.0, 0.0, 0.0]
        }))
        .unwrap();
        assert!((near["distance"].as_f64().unwrap() - 1.5).abs() < 1e-9, "{near}");
    }

    #[test]
    fn rejects_unknown_op_and_unbounded_or_non_finite_args() {
        assert!(eval(&json!({"op": "nope"})).is_err());
        assert!(eval(&json!({"op": "fuzz", "count": 10001})).is_err());
        assert!(eval(&json!({"op": "sphere", "radius": "x"})).is_err());
        assert!(eval(&json!({"op": "box", "size": [1.0, 2.0]})).is_err());
        let clamped = eval(&json!({"op": "sphere", "segs": 100000, "rings": 100000})).unwrap();
        assert_eq!(clamped["ok"], Value::Bool(true));
    }
}
