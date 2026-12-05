//! Deterministic property/simulation checks for mesh invariants, CSG, BVH and deformers.
//! Std-only: SplitMix64 PRNG, no external test framework or deps.

use scripts_rs::mesh::{
    Bvh, CsgOp, Face, PolyMesh, Vec3, walsy_bend, walsy_bevel, walsy_box, walsy_csg,
    walsy_cone, walsy_cylinder, walsy_decimate, walsy_extrude, walsy_inset, walsy_pipe,
    walsy_shear, walsy_sphere, walsy_taper, walsy_torus, walsy_translate, walsy_twist,
};

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn f64(&mut self, lo: f64, hi: f64) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * unit
    }

    fn usize(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next_u64() % ((hi - lo + 1) as u64)) as usize
    }
}

fn regular_prism(rng: &mut Rng) -> PolyMesh {
    let n = rng.usize(3, 9);
    let radius = rng.f64(0.4, 1.8);
    let rot = rng.f64(0.0, std::f64::consts::TAU);
    let height = rng.f64(0.3, 2.5);
    let polygon: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let a = rot + std::f64::consts::TAU * i as f64 / n as f64;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect();
    walsy_extrude(&polygon, height)
}

fn assert_invariants(mesh: &PolyMesh, label: &str, genus: i64) {
    let inv = mesh.invariants();
    assert!(inv.watertight, "{label}: not watertight {inv:?}");
    assert!(inv.consistent_winding, "{label}: winding {inv:?}");
    assert_eq!(inv.nan_verts, 0, "{label}: NaN verts {inv:?}");
    assert_eq!(inv.boundary_edges, 0, "{label}: boundary {inv:?}");
    assert_eq!(inv.non_manifold_edges, 0, "{label}: non-manifold {inv:?}");
    assert_eq!(inv.components, 1, "{label}: components {inv:?}");
    assert_eq!(inv.genus, genus, "{label}: genus {inv:?}");
    assert_eq!(inv.euler, 2 - 2 * genus, "{label}: euler {inv:?}");
    assert!(inv.volume > 0.0, "{label}: non-positive volume {inv:?}");
}

#[test]
fn random_closed_primitives_are_watertight_with_expected_genus() {
    let seeds = [
        0xA5A5_5A5A_C3C3_3C3C,
        0x9E37_79B9_7F4A_7C15,
        0xD1CE_BA5E_F00D_CAFE,
        0x51ED_270B_2A1B_3C4D,
    ];
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let delta = Vec3::new(rng.f64(-3.0, 3.0), rng.f64(-3.0, 3.0), rng.f64(-3.0, 3.0));

        let sphere = walsy_translate(
            &walsy_sphere(
                rng.f64(0.3, 2.5),
                rng.usize(3, 20),
                rng.usize(3, 14),
            ),
            delta,
        );
        let cylinder = walsy_translate(
            &walsy_cylinder(
                rng.f64(0.3, 2.0),
                rng.f64(0.3, 3.0),
                rng.usize(3, 20),
            ),
            delta,
        );
        let cone = walsy_translate(
            &walsy_cone(
                rng.f64(0.3, 2.0),
                rng.f64(0.3, 3.0),
                rng.usize(3, 20),
            ),
            delta,
        );
        let torus = walsy_translate(
            &walsy_torus(
                rng.f64(0.8, 2.5),
                rng.f64(0.1, 0.5),
                rng.usize(3, 20),
                rng.usize(3, 14),
            ),
            delta,
        );
        let outer = rng.f64(1.0, 2.0);
        let pipe = walsy_translate(
            &walsy_pipe(
                outer,
                outer * rng.f64(0.1, 0.8),
                rng.f64(0.5, 2.5),
                rng.usize(3, 20),
            ),
            delta,
        );
        let prism = walsy_translate(&regular_prism(&mut rng), delta);

        assert_invariants(&sphere, &format!("sphere seed {seed:#x}"), 0);
        assert_invariants(&cylinder, &format!("cylinder seed {seed:#x}"), 0);
        assert_invariants(&cone, &format!("cone seed {seed:#x}"), 0);
        assert_invariants(&torus, &format!("torus seed {seed:#x}"), 1);
        assert_invariants(&pipe, &format!("pipe seed {seed:#x}"), 1);
        assert_invariants(&prism, &format!("prism seed {seed:#x}"), 0);
    }
}

fn assert_volume_close(actual: f64, expected: f64, label: &str) {
    let tol = expected.abs() * 1e-6 + 1e-9;
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: volume {actual} expected {expected} tol {tol}"
    );
}

#[test]
fn concentric_inverted_boxes_are_rewound_by_nesting_parity() {
    let outer = walsy_box(Vec3::new(2.0, 2.0, 2.0));
    let inner = walsy_box(Vec3::new(1.0, 1.0, 1.0));
    let mut both = PolyMesh::new();
    for shell in [&outer, &inner] {
        let offset = both.verts.len();
        both.verts.extend_from_slice(&shell.verts);
        for face in &shell.faces {
            let mut verts: Vec<usize> = face.verts.iter().map(|&v| v + offset).collect();
            // Fully invert each shell.
            verts.reverse();
            both.add_face(Face::new(verts, face.lineage.clone(), face.op_id));
        }
    }
    assert!(both.signed_volume() < 0.0);
    let n = outer.faces.len();
    scripts_rs::mesh::walsy_repair_winding(&mut both);
    // Outer solid must be positive; inner cavity must be negative.
    let outer_only = {
        let mut m = PolyMesh::new();
        m.verts = both.verts.clone();
        m.faces = both.faces[..n].to_vec();
        m.signed_volume()
    };
    let cavity_only = {
        let mut m = PolyMesh::new();
        m.verts = both.verts.clone();
        m.faces = both.faces[n..].to_vec();
        m.signed_volume()
    };
    assert!(outer_only > 0.0, "outer shell volume {outer_only}");
    assert!(cavity_only < 0.0, "cavity shell volume {cavity_only}");
}

#[test]
fn random_csg_nested_and_offset_boxes_keep_exact_volumes() {
    let seeds = [
        0x1234_5678_9ABC_DEF0,
        0xFEDC_BA98_7654_3210,
        0x0F1E_2D3C_4B5A_6978,
        0x8877_6655_4433_2211,
    ];
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let sx = rng.f64(0.6, 2.4);
        let sy = rng.f64(0.6, 2.4);
        let sz = rng.f64(0.6, 2.4);
        let outer = walsy_box(Vec3::new(sx, sy, sz));
        let v = sx * sy * sz;

        let fx = rng.f64(0.2, 0.6);
        let fy = rng.f64(0.2, 0.6);
        let fz = rng.f64(0.2, 0.6);
        let inside = walsy_box(Vec3::new(sx * fx, sy * fy, sz * fz));
        let vi = (sx * fx) * (sy * fy) * (sz * fz);

        let union = walsy_csg(&outer, &inside, CsgOp::Union);
        assert_volume_close(union.signed_volume(), v, &format!("nested union {seed:#x}"));
        assert!(union.invariants().consistent_winding);

        let subtract = walsy_csg(&outer, &inside, CsgOp::Subtract);
        let sinv = subtract.invariants();
        // walsy_repair_winding winds the enclosed cavity negative (odd nesting
        // depth), so signed_volume is V-vi. Geometry is asserted here.
        assert_eq!(sinv.components, 2, "nested subtract {seed:#x}: {sinv:?}");
        assert!(sinv.consistent_winding, "nested subtract {seed:#x}: {sinv:?}");
        // BSP output keeps T-junction boundary edges (same as offset CSG test).
        assert_eq!(sinv.non_manifold_edges, 0, "nested subtract {seed:#x}: {sinv:?}");
        let outer_area = 2.0 * (sx * sy + sy * sz + sx * sz);
        let inner_area = 2.0
            * ((sx * fx) * (sy * fy) + (sy * fy) * (sz * fz) + (sx * fx) * (sz * fz));
        assert_volume_close(
            sinv.surface_area,
            outer_area + inner_area,
            &format!("nested subtract area {seed:#x}"),
        );

        let intersect = walsy_csg(&outer, &inside, CsgOp::Intersect);
        assert_volume_close(intersect.signed_volume(), vi, &format!("nested intersect {seed:#x}"));
        assert!(intersect.invariants().consistent_winding);

        let ox = sx * rng.f64(0.1, 0.5);
        let oy = sy * rng.f64(0.1, 0.5);
        let oz = sz * rng.f64(0.1, 0.5);
        let shifted = walsy_translate(&walsy_box(Vec3::new(sx, sy, sz)), Vec3::new(ox, oy, oz));
        let overlap = (sx - ox) * (sy - oy) * (sz - oz);

        let union = walsy_csg(&outer, &shifted, CsgOp::Union);
        assert_volume_close(union.signed_volume(), 2.0 * v - overlap, &format!("offset union {seed:#x}"));
        assert!(union.invariants().consistent_winding);

        let subtract = walsy_csg(&outer, &shifted, CsgOp::Subtract);
        assert_volume_close(
            subtract.signed_volume(),
            v - overlap,
            &format!("offset subtract {seed:#x}"),
        );
        assert!(subtract.invariants().consistent_winding);

        let intersect = walsy_csg(&outer, &shifted, CsgOp::Intersect);
        assert_volume_close(
            intersect.signed_volume(),
            overlap,
            &format!("offset intersect {seed:#x}"),
        );
        assert!(intersect.invariants().consistent_winding);
    }
}

#[test]
fn nested_subtract_reports_material_volume_not_shell_sum() {
    let seed = 0x1234_5678_9ABC_DEF0;
    let mut rng = Rng::new(seed);
    let (sx, sy, sz) = (rng.f64(0.6, 2.4), rng.f64(0.6, 2.4), rng.f64(0.6, 2.4));
    let outer = walsy_box(Vec3::new(sx, sy, sz));
    let (fx, fy, fz) = (rng.f64(0.2, 0.6), rng.f64(0.2, 0.6), rng.f64(0.2, 0.6));
    let inside = walsy_box(Vec3::new(sx * fx, sy * fy, sz * fz));
    let diff = walsy_csg(&outer, &inside, CsgOp::Subtract);
    let expected = sx * sy * sz - (sx * fx) * (sy * fy) * (sz * fz);
    assert_eq!(diff.invariants().components, 2);
    assert_volume_close(diff.signed_volume(), expected, &format!("material volume {seed:#x}"));
}

#[test]
fn bvh_raycast_and_nearest_match_analytic_boxes() {
    let seeds = [
        0xC001_D00D_DEAD_BEEF,
        0x0BADC0DE_1234_5678,
        0xAAAA_BBBB_CCCC_DDDD,
        0x1357_9BDF_2468_ACE0,
    ];
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let size = Vec3::new(rng.f64(0.5, 3.0), rng.f64(0.5, 3.0), rng.f64(0.5, 3.0));
        let center = Vec3::new(rng.f64(-5.0, 5.0), rng.f64(-5.0, 5.0), rng.f64(-5.0, 5.0));
        let mesh = walsy_translate(&walsy_box(size), center);
        let bvh = Bvh::build(&mesh);

        let origin = Vec3::new(center.x - size.x / 2.0 - 5.0, center.y, center.z);
        let hit = bvh.raycast(origin, Vec3::new(1.0, 0.0, 0.0)).expect("axis ray hits");
        let expected_t = (center.x - size.x / 2.0) - origin.x;
        assert!((hit.t - expected_t).abs() < 1e-9, "axis t {} vs {expected_t}", hit.t);

        let top = center.z + size.z / 2.0;
        let above = rng.f64(0.1, 3.0);
        let nearest = bvh
            .nearest(Vec3::new(center.x, center.y, top + above))
            .expect("nearest point");
        assert!((nearest.t - above).abs() < 1e-9, "nearest t {} vs {above}", nearest.t);

        let miss = bvh.raycast(Vec3::new(center.x, center.y + size.y / 2.0 + 10.0, center.z), Vec3::new(1.0, 0.0, 0.0));
        assert!(miss.is_none(), "ray above box must miss");

        let dir = Vec3::new(rng.f64(-1.0, 1.0), rng.f64(-1.0, 1.0), rng.f64(-1.0, 1.0));
        assert!(dir.length() > 0.1, "degenerate random direction");
        let dir = dir.normalized();
        let diagonal = size.length();
        let origin = center.sub(dir.mul(diagonal * 3.0));
        let hit = bvh.raycast(origin, dir).expect("oblique ray hits");
        assert!(hit.t > 0.0);
        assert!(hit.point.is_finite());
        let back = bvh.nearest(hit.point).expect("surface point");
        assert!(back.t < 1e-6, "surface point distance {}", back.t);
    }
}

fn assert_valid_mesh(mesh: &PolyMesh, label: &str) {
    for (i, v) in mesh.verts.iter().enumerate() {
        assert!(v.is_finite(), "{label}: vertex {i} not finite: {v:?}");
    }
    for (fi, f) in mesh.faces.iter().enumerate() {
        assert!(f.verts.len() >= 3, "{label}: face {fi} has {} verts", f.verts.len());
        for &vi in &f.verts {
            assert!(vi < mesh.verts.len(), "{label}: face {fi} index {vi} out of range");
        }
    }
}

fn assert_same_topology(a: &PolyMesh, b: &PolyMesh, label: &str) {
    assert_eq!(a.verts.len(), b.verts.len(), "{label}: vert count");
    assert_eq!(a.faces.len(), b.faces.len(), "{label}: face count");
    for (i, (fa, fb)) in a.faces.iter().zip(&b.faces).enumerate() {
        assert_eq!(fa.verts.len(), fb.verts.len(), "{label}: face {i} arity");
    }
}

#[test]
fn deformers_survive_degenerate_and_near_finite_inputs() {
    let mut rng = Rng::new(0xDEAD_10CC_5EED_0001);
    let solid = regular_prism(&mut rng);
    let flat_poly = [[0.0f64, 0.0], [1.0, 0.0], [0.5, 1.0]];
    let flat = walsy_extrude(&flat_poly, 0.0);

    for angle in [1e-13, f64::MAX] {
        let out = walsy_twist(&solid, angle);
        assert_same_topology(&solid, &out, "twist");
        assert_valid_mesh(&out, "twist");
        let out = walsy_bend(&solid, angle);
        assert_same_topology(&solid, &out, "bend");
        assert_valid_mesh(&out, "bend");
    }
    for angle in [0.0, 1e-14, -1e-14] {
        let out = walsy_twist(&flat, angle);
        assert_same_topology(&flat, &out, "flat twist");
        assert_valid_mesh(&out, "flat twist");
        let out = walsy_bend(&flat, angle);
        assert_same_topology(&flat, &out, "flat bend");
        assert_valid_mesh(&out, "flat bend");
    }
    for factor in [0.0, -1e300, 1e300] {
        let out = walsy_taper(&solid, 1, factor);
        assert_same_topology(&solid, &out, "taper");
        assert_valid_mesh(&out, "taper");
    }
    for amount in [0.0, 1e300, -1e300] {
        let out = walsy_shear(&solid, 0, amount);
        assert_same_topology(&solid, &out, "shear");
        assert_valid_mesh(&out, "shear");
    }
    for distance in [0.0, 1e300] {
        assert_valid_mesh(&walsy_bevel(&solid, distance), "bevel");
    }
    for distance in [1e300, f64::MAX] {
        assert_valid_mesh(&walsy_inset(&solid, distance), "inset");
    }
    for cell in [1e-300, 1e300] {
        assert_valid_mesh(&walsy_decimate(&solid, cell), "decimate");
    }
}

#[test]
fn known_non_box_shapes_have_exact_genus_and_components() {
    let torus = walsy_torus(2.5, 0.4, 24, 12);
    assert_invariants(&torus, "torus", 1);

    let pipe = walsy_pipe(1.4, 0.6, 2.2, 20);
    assert_invariants(&pipe, "pipe", 1);

    let a = walsy_sphere(1.0, 12, 8);
    let b = walsy_translate(&walsy_sphere(0.7, 10, 6), Vec3::new(4.0, 0.0, 0.0));
    let mut two = a.clone();
    let offset = two.verts.len();
    two.verts.extend_from_slice(&b.verts);
    for face in &b.faces {
        two.add_face(Face::new(
            face.verts.iter().map(|&v| v + offset).collect(),
            face.lineage.clone(),
            face.op_id,
        ));
    }
    let inv = two.invariants();
    assert!(inv.watertight, "two spheres: {inv:?}");
    assert_eq!(inv.components, 2);
    assert_eq!(inv.euler, 4);
    assert_eq!(inv.genus, 0);
    assert_eq!(inv.boundary_edges, 0);
    assert_eq!(inv.non_manifold_edges, 0);
    assert_eq!(inv.nan_verts, 0);
}
