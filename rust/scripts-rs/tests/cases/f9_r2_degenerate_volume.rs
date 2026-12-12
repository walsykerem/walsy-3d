//! Zero-volume primitives must never be reported as watertight solids, and a
//! real solid must keep reporting watertight. Regression for the invariant fix
//! in `PolyMesh::invariants` (area-degenerate faces + zero signed volume).

use scripts_rs::mesh::{walsy_box, walsy_cone, walsy_cylinder, walsy_sphere, walsy_torus, Vec3};

#[test]
fn zero_volume_primitives_are_not_watertight() {
    let cases = [
        ("box-zero", walsy_box(Vec3::ZERO)),
        ("box-flat", walsy_box(Vec3::new(2.0, 2.0, 0.0))),
        ("sphere-zero", walsy_sphere(0.0, 12, 8)),
        ("cylinder-zero-height", walsy_cylinder(1.0, 0.0, 12)),
        ("cylinder-zero-radius", walsy_cylinder(0.0, 1.0, 12)),
        ("cone-zero-height", walsy_cone(1.0, 0.0, 12)),
        ("torus-zero-minor", walsy_torus(1.0, 0.0, 12, 8)),
    ];
    for (name, mesh) in cases {
        let inv = mesh.invariants();
        assert_eq!(inv.volume, 0.0, "{name}: expected zero volume, got {inv:?}");
        assert!(
            !inv.watertight,
            "{name}: zero-volume mesh reported watertight: {inv:?}"
        );
    }
}

#[test]
fn real_solid_stays_watertight_and_not_degenerate() {
    for (name, size) in [
        ("unit", Vec3::new(1.0, 1.0, 1.0)),
        ("box", Vec3::new(2.0, 3.0, 4.0)),
    ] {
        let inv = walsy_box(size).invariants();
        assert!(inv.watertight, "{name}: {inv:?}");
        assert_eq!(inv.degenerate_faces, 0, "{name}: {inv:?}");
        assert!(inv.volume > 0.0, "{name}: {inv:?}");
    }
}
