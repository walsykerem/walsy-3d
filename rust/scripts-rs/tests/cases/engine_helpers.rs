//! Public engine helpers the CLI reaches but no unit test covered.

use serde_json::{json, Value};
use scripts_rs::engine::{
    build_four_up, build_svg, compute_normals, detect_emissive, frames_sheet, thin_runs,
};

fn cell(r: u8, g: u8, b: u8, a: u8) -> Value {
    json!([r, g, b, a])
}

fn solid_plane(rows: usize, cols: usize) -> Value {
    Value::Array(
        (0..rows)
            .map(|_| Value::Array((0..cols).map(|_| cell(10, 20, 30, 255)).collect()))
            .collect(),
    )
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("walsy-helpers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn plain_view(rows: usize, cols: usize) -> Value {
    Value::Array(
        (0..rows)
            .map(|_| Value::Array((0..cols).map(|_| json!([10, 20, 30])).collect()))
            .collect(),
    )
}

#[test]
fn thin_runs_reports_only_fragile_slice_runs() {
    // Two sturdy 3x3 slices then one single-cell slice: only the last is fragile.
    let mut block = Value::Array(vec![solid_plane(3, 3), solid_plane(3, 3)]);
    block.as_array_mut().unwrap().push(json!([
        [cell(0, 0, 0, 0), cell(0, 0, 0, 0), cell(0, 0, 0, 0)],
        [cell(0, 0, 0, 0), cell(1, 2, 3, 255), cell(0, 0, 0, 0)],
        [cell(0, 0, 0, 0), cell(0, 0, 0, 0), cell(0, 0, 0, 0)]
    ]));
    assert_eq!(thin_runs(&block, 1).unwrap(), vec![json!([2, 2])]);
    assert!(thin_runs(&block, 2).unwrap().is_empty());
    assert!(thin_runs(&json!([]), 1).is_err());
}

#[test]
fn compute_normals_keeps_shape_and_marks_solid_cells() {
    let block = Value::Array(vec![solid_plane(2, 2)]);
    let out = compute_normals(&block).unwrap();
    let planes = out.as_array().unwrap();
    assert_eq!(planes.len(), 1);
    let rows = planes[0].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].as_array().unwrap().len(), 2);
    for row in rows {
        for px in row.as_array().unwrap() {
            assert_eq!(px.as_array().unwrap()[3], 255);
        }
    }
    assert!(compute_normals(&json!({})).is_err());
}

#[test]
fn detect_emissive_copies_rare_bright_colour_only() {
    // Ten bright surface cells: the common colour covers 90% of the surface,
    // over the 14% cap, so it is dropped; the rare one is copied through.
    let mut row = vec![cell(255, 120, 0, 255); 9];
    row.push(cell(0, 255, 0, 255));
    let block = json!([[row]]);
    let out = detect_emissive(&block).unwrap();
    let px = |x: usize| out[0][0][x].as_array().unwrap().clone();
    assert_eq!(px(0), vec![json!(0), json!(0), json!(0), json!(0)]);
    assert_eq!(px(9), vec![json!(0), json!(255), json!(0), json!(255)]);
}

#[test]
fn frames_sheet_writes_png_for_each_yaw_step() {
    let block = Value::Array(vec![solid_plane(2, 2), solid_plane(2, 2)]);
    let out = temp("frames.png");
    frames_sheet(&block, 3, &json!(out.to_string_lossy())).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
    assert!(frames_sheet(&json!([]), 1, &json!(out.to_string_lossy())).is_err());
}

#[test]
fn build_four_up_needs_four_views_and_writes_png() {
    let views = Value::Array((0..4).map(|_| plain_view(4, 4)).collect());
    let block = Value::Array(vec![solid_plane(2, 2)]);
    let out = temp("four-up.png");
    build_four_up(&block, &views, &json!(out.to_string_lossy()), 64).unwrap();
    assert!(std::fs::read(&out).unwrap().starts_with(b"\x89PNG"));

    let three = Value::Array((0..3).map(|_| plain_view(4, 4)).collect());
    let err = build_four_up(&block, &three, &json!(out.to_string_lossy()), 64).unwrap_err();
    assert!(err.contains("need four views"), "{err}");
}

#[test]
fn build_svg_lays_views_side_by_side() {
    let views = Value::Array(vec![plain_view(2, 2), plain_view(2, 2)]);
    let out = temp("views.svg");
    build_svg(&views, &json!(out.to_string_lossy())).unwrap();
    let svg = std::fs::read_to_string(&out).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("width=\"12\""), "{svg}");
    assert!(svg.contains("<rect"));
    assert!(build_svg(&json!([]), &json!(out.to_string_lossy())).is_err());
}
