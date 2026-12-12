//! Regression: a profile touching the axis at both ends must not create an
//! all-identical-vertex fan face at the poles. `walsy_revolve` strips the axis
//! endpoints; `mesh_from_parts` and `invariants` now reject such faces. If any
//! layer regresses, this mesh reports a degenerate face / not watertight.

use scripts_rs::mesh::{walsy_revolve, PolyMesh};

#[test]
fn axis_touching_revolve_has_no_degenerate_pole_faces() {
    // Spindle profile: radius 0 at both ends, an equator of radius 1.
    let profile = [
        [0.0, -1.0],
        [0.5, -0.5],
        [1.0, 0.0],
        [0.5, 0.5],
        [0.0, 1.0],
    ];
    let mesh = walsy_revolve(&profile, 16);
    assert!(mesh.verts.len() > 0, "empty revolve: {mesh:?}");
    let inv = mesh.invariants();
    assert_eq!(inv.degenerate_faces, 0, "degenerate pole fan: {inv:?}");
    assert!(inv.watertight, "revolve not watertight: {inv:?}");

    // No face may list the same vertex index twice (consecutive or not).
    let mut no_dupes = PolyMesh::new();
    no_dupes.verts = mesh.verts.clone();
    no_dupes.faces = mesh.faces.clone();
    for face in &no_dupes.faces {
        let mut sorted = face.verts.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), face.verts.len(), "face has repeated vertices: {face:?}");
    }
}
