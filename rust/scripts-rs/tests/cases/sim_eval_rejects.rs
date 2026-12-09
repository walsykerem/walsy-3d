//! Deterministic rejection and bounded-fuzz checks for the mesh3d JSON surface.

use scripts_rs::mesh3d::eval;
use serde_json::{Value, json};

#[test]
fn eval_rejects_non_finite_and_unbounded_payloads_with_exact_errors() {
    let mut cases: Vec<(Value, &str)> = vec![
        (json!({"op": "sphere", "radius": "NaN"}), "radius must be a finite number"),
        (json!({"op": "sphere", "radius": null}), "radius must be a finite number"),
        (json!({"op": "box", "size": [1.0, 2.0, "Infinity"]}), "size[2] must be a finite number"),
        (json!({"op": "box", "size": [1.0, 2.0]}), "size must be [x, y, z]"),
        (json!({"op": "box", "size": [1.0, 2.0, 3.0, 4.0]}), "size must be [x, y, z]"),
        (json!({"op": "cylinder", "height": [[1.0]]}), "height must be a finite number"),
        (json!({"op": "sphere", "segs": -1}), "segs must be a non-negative integer"),
        (json!({"op": "sphere", "segs": 1.5}), "segs must be a non-negative integer"),
        (json!({"op": "sphere", "rings": -2}), "rings must be a non-negative integer"),
        (json!({"op": "tube", "path": [[0.0, 0.0, 0.0], [0.0, 0.0, "x"]]}), "coordinate must be a finite number"),
        (json!({"op": "tube", "path": [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]}), "point needs 3 coordinates"),
        (json!({"op": "extrude", "polygon": [[0.0, 0.0], [1.0, "y"], [2.0, 2.0]]}), "value must be a finite number"),
        (json!({"op": "extrude", "polygon": [[0.0, 0.0], [1.0, 1.0, 1.0]]}), "pair needs 2 values"),
        (json!({"op": "spin"}), "unsupported op spin"),
        (json!({"op": "fuzz", "count": 0}), "count must be 1..=10000"),
        (json!({"op": "fuzz", "count": 10001}), "count must be 1..=10000"),
        (json!({"op": "union", "b": {"op": "box"}}), "missing a"),
        (json!({"op": "union", "a": {"op": "box"}, "b": {"op": "nope"}}), "unsupported mesh op nope"),
        (json!({"op": "union", "a": null, "b": {"op": "box"}}), "mesh must be an object"),
        (json!({"op": "union", "a": {"op": "box"}, "b": null}), "mesh must be an object"),
        (json!({"op": "taper", "mesh": {"op": "box"}, "axis": "x", "factor": "inf"}), "factor must be a finite number"),
        (json!({"op": "taper", "mesh": {"op": "box"}, "axis": "x", "factor": null}), "factor must be a finite number"),
        (json!({"op": "shear", "mesh": {"op": "box"}, "amount": true}), "amount must be a finite number"),
        (json!({"op": "bend", "mesh": {"op": "box"}, "angle": null}), "angle must be a finite number"),
        (json!({"op": "twist", "mesh": {"op": "box"}, "angle": "NaN"}), "angle must be a finite number"),
        (json!({"op": "decimate", "mesh": {"op": "box"}, "cell": "NaN"}), "cell must be a finite number"),
        (json!({"op": "bevel", "mesh": {"op": "box"}, "distance": null}), "distance must be a finite number"),
        (json!({"op": "nearest", "mesh": {"op": "box"}, "point": [1.0, 2.0]}), "point must be [x, y, z]"),
        (json!({"op": "nearest", "mesh": {"op": "box"}, "point": [1.0, 2.0, 3.0, 4.0]}), "point must be [x, y, z]"),
        (json!({"op": "raycast", "mesh": {"op": "box"}, "origin": [0.0, 0.0, "NaN"]}), "origin[2] must be a finite number"),
        (json!({"op": "raycast", "mesh": {"op": "box"}, "origin": "here"}), "origin must be [x, y, z]"),
    ];

    let many_points: Vec<Value> = (0..1025).map(|i| json!([i as f64, 0.0, 0.0])).collect();
    cases.push((
        json!({"op": "tube", "path": many_points}),
        "path must hold 2..=1024 points",
    ));
    let many_pairs: Vec<Value> = (0..1025).map(|i| json!([i as f64, 0.0])).collect();
    cases.push((
        json!({"op": "revolve", "profile": many_pairs}),
        "profile must hold 2..=1024 pairs",
    ));
    let many_rings: Vec<Value> = (0..257)
        .map(|i| json!([[0.0, 0.0, i as f64], [1.0, 0.0, i as f64], [0.0, 1.0, i as f64]]))
        .collect();
    cases.push((
        json!({"op": "loft", "rings": many_rings}),
        "rings must hold 2..=256 rings",
    ));

    for (index, (payload, expected)) in cases.iter().enumerate() {
        let err = eval(payload).expect_err(&format!("case {index} should reject {payload}"));
        assert_eq!(err, *expected, "case {index} payload {payload}");
    }
}

#[test]
fn eval_accepts_unseen_fuzz_seed_deterministically() {
    let spec = json!({
        "op": "fuzz",
        "seed": 0xA5A5_5A5A_C3C3_3C3C_u64,
        "count": 48,
    });
    let first = eval(&spec).unwrap();
    let second = eval(&spec).unwrap();
    assert_eq!(first, second, "fuzz must be deterministic for unseen seed");
    assert_eq!(first["ok"], json!(true));
    assert_eq!(first["seed"], json!(0xA5A5_5A5A_C3C3_3C3C_u64));
    assert_eq!(first["count"], json!(48));
}
