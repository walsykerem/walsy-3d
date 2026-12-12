//! Exact geometry laws for voxel meshing, deformers, CSG and mesh inspection.
//! Std-only: no external test framework or deps.

use scripts_rs::io;
use scripts_rs::mesh::{
    walsy_bend, walsy_box, walsy_csg, walsy_shear, walsy_sphere, walsy_taper, walsy_translate,
    walsy_twist,
    CsgOp, Face, PolyMesh, Vec3,
};
use scripts_rs::scene;
use serde_json::{json, Value};

fn solid_block(a: usize, b: usize, c: usize) -> Value {
    Value::Array(
        (0..a)
            .map(|_| {
                Value::Array(
                    (0..b)
                        .map(|_| {
                            Value::Array(
                                (0..c).map(|_| json!([255, 255, 255, 255])).collect(),
                            )
                        })
                        .collect(),
                )
            })
            .collect(),
    )
}

fn as_poly(mesh: &io::Mesh) -> PolyMesh {
    PolyMesh {
        verts: mesh
            .positions
            .iter()
            .map(|p| Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
            .collect(),
        faces: mesh
            .indices
            .chunks_exact(3)
            .map(|t| Face::new(t.iter().map(|&i| i as usize).collect(), 0, 0))
            .collect(),
    }
}

#[test]
fn voxel_block_mesh_obeys_surface_area_and_volume_laws() {
    for (a, b, c, s) in [(1usize, 1usize, 1usize, 1.0f64), (2, 1, 1, 1.0), (2, 3, 4, 0.5)] {
        let inv = as_poly(&io::volume_to_mesh(&solid_block(a, b, c), s).unwrap()).invariants();
        let quads = 2 * (a * b + b * c + a * c);
        let area = quads as f64 * s * s;
        let volume = (a * b * c) as f64 * s * s * s;
        assert!(inv.watertight && inv.nan_verts == 0, "{a}x{b}x{c}: {inv:?}");
        assert_eq!((inv.components, inv.genus), (1, 0), "{a}x{b}x{c}: {inv:?}");
        assert_eq!(inv.tris, quads * 2, "{a}x{b}x{c}: {inv:?}");
        assert!(
            (inv.surface_area - area).abs() <= area * 1e-9,
            "{a}x{b}x{c}: area {} vs {area}",
            inv.surface_area
        );
        assert!(
            (inv.volume - volume).abs() <= volume * 1e-9,
            "{a}x{b}x{c}: volume {} vs {volume}",
            inv.volume
        );
    }
}

#[test]
fn deformers_are_exact_identity_at_their_identity_element() {
    let centered = walsy_box(Vec3::new(1.5, 0.7, 2.3));
    let off_center = walsy_translate(&centered, Vec3::new(0.3, -0.2, 0.1));
    for base in [&centered, &off_center] {
        for (label, out) in [
            ("twist", walsy_twist(base, 0.0)),
            ("bend", walsy_bend(base, 0.0)),
            ("shear", walsy_shear(base, 1, 0.0)),
            ("taper", walsy_taper(base, 2, 1.0)),
            ("shift", walsy_translate(base, Vec3::ZERO)),
        ] {
            assert_eq!(base.verts, out.verts, "{label} not identity");
            assert_eq!(base.faces.len(), out.faces.len(), "{label} topology");
        }
    }
}

#[test]
fn uniform_dilation_scales_area_volume_and_bounds_by_powers() {
    let s = 3.0f64;
    let base = walsy_sphere(1.0, 16, 10);
    let mut scaled = base.clone();
    for v in &mut scaled.verts {
        *v = v.mul(s);
    }
    let (b, d) = (base.invariants(), scaled.invariants());
    assert_eq!((b.euler, b.genus, b.components), (d.euler, d.genus, d.components));
    assert!((d.surface_area - b.surface_area * s * s).abs() <= b.surface_area * s * s * 1e-9);
    assert!((d.volume - b.volume * s * s * s).abs() <= b.volume * s * s * s * 1e-9);
    for i in 0..3 {
        assert!((d.size[i] - b.size[i] * s).abs() <= 1e-9, "axis {i}");
    }
}

#[test]
fn csg_obeys_inclusion_exclusion() {
    let a = walsy_box(Vec3::new(2.0, 2.0, 2.0));
    let b = walsy_translate(&walsy_box(Vec3::new(2.0, 2.0, 2.0)), Vec3::new(0.7, 0.3, 0.0));
    let union = walsy_csg(&a, &b, CsgOp::Union).signed_volume();
    let intersect = walsy_csg(&a, &b, CsgOp::Intersect).signed_volume();
    let total = a.signed_volume() + b.signed_volume();
    assert!(
        (union + intersect - total).abs() <= total.abs() * 1e-6,
        "union {union} + intersect {intersect} vs {total}"
    );
}

#[test]
fn inspect_mesh_min_max_match_bounds() {
    let mesh = io::Mesh {
        positions: vec![[-1.5, 0.25, 2.0], [3.0, -4.0, 0.5]],
        indices: vec![],
    };
    let (low, high) = mesh.bounds().unwrap();
    let report = scene::inspect_mesh(&mesh);
    assert_eq!(report["min"], json!(low));
    assert_eq!(report["max"], json!(high));
}
