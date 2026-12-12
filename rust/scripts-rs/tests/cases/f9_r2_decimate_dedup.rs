//! `walsy_decimate` must never leave a face with the same vertex twice.
//! A coarse cell can pull two non-adjacent corners of a concave face into one
//! bucket; the old consecutive-only dedup kept the repeat and produced a
//! non-simple polygon. Regression test for the full-dedup fix.

use scripts_rs::mesh::{walsy_decimate, Face, PolyMesh, Vec3};

#[test]
fn decimate_drops_non_consecutive_duplicate_vertices() {
    let mut mesh = PolyMesh::new();
    // L-shaped concave face whose corners 1/2 and 0/3 share a 1.5-unit cell.
    for p in [
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ] {
        mesh.add_vertex(Vec3::new(p.0, p.1, 0.0));
    }
    mesh.add_face(Face::new(vec![0, 1, 2, 3, 4, 5], 0, 1));

    let out = walsy_decimate(&mesh, 1.5);
    assert!(!out.faces.is_empty(), "decimate dropped every face");
    for face in &out.faces {
        assert!(face.verts.len() >= 3, "short face: {:?}", face.verts);
        let mut seen = face.verts.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(
            seen.len(),
            face.verts.len(),
            "face repeats a vertex: {:?}",
            face.verts
        );
    }
}
