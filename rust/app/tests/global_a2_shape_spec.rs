//! A plain-text shape spec draws the four-view sheet and then carves it in one
//! call, so no rasteriser is needed to get a strip plus check sheet plus viewer.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

// Equal 40x40 views, so the 14% area gate cannot drop the small front and back.
const SPEC: &str = "\
// a four-view cross: same silhouette sizes, drawn left to right.
view 40 40
poly 20,2 12,14 12,26 28,26 28,14 fill=#92a0b2 edge=#18181e
view 40 40
rect 4,14 36,26 fill=#be8724 edge=#18181e
view 40 40
rect 12,4 28,36 fill=#92a0b2 edge=#18181e
view 40 40
rect 14,6 26,34 fill=#7a4c2a edge=#18181e
";

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a2-shape-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn global_a2_shape_spec_carves_strip_check_and_viewer_in_one_call() {
    let dir = temp_dir("one-call");
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let strip = dir.join("slices.png");
    let check = dir.join("check.png");
    let viewer = dir.join("viewer.html");
    let out = Command::new(BIN)
        .args([
            Path::new("--walsy-shape"),
            &spec,
            &strip,
            Path::new("--walsy-preview"),
            &check,
            Path::new("--walsy-html"),
            &viewer,
        ])
        .output()
        .expect("shape carve binary must run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(" slices of "), "stdout: {stdout}");
    for path in [&strip, &check, &viewer] {
        let bytes = fs::read(path).expect("artifact");
        assert!(bytes.is_empty() == false, "empty {}", path.display());
    }
    let strip_bytes = fs::read(&strip).unwrap();
    assert_eq!(&strip_bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    let viewer = fs::read_to_string(&viewer).unwrap();
    let line = viewer
        .lines()
        .find(|line| line.starts_with("const EMBEDDED = "))
        .expect("embedded payload line");
    let payload: Value = serde_json::from_str(
        line.trim_start_matches("const EMBEDDED = ").trim_end_matches(';'),
    )
    .expect("payload JSON");
    // The derived count follows the sheet, so assert the strip is consistent.
    let slices = payload["slices"].as_u64().expect("slices");
    let slice_w = payload["sliceWidth"].as_u64().expect("sliceWidth");
    let slice_h = payload["sliceHeight"].as_u64().expect("sliceHeight");
    assert!(slices > 1 && slice_w > 0 && slice_h > 0, "payload: {payload}");
    let strip_w = u32::from_be_bytes(strip_bytes[16..20].try_into().unwrap()) as u64;
    let strip_h = u32::from_be_bytes(strip_bytes[20..24].try_into().unwrap()) as u64;
    assert_eq!(strip_w, slices * slice_w, "strip width = slices * sliceWidth");
    assert_eq!(strip_h, slice_h, "strip height = sliceHeight");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_shape_spec_errors_name_the_problem_line() {
    let dir = temp_dir("guard");
    let good = dir.join("views.shape");
    fs::write(&good, SPEC).unwrap();
    let bad = dir.join("broken.shape");
    fs::write(&bad, "view 40 40\npoly 10,10 20,20 fill=#92a0b2\n").unwrap();
    let strip = dir.join("slices.png");

    let out = Command::new(BIN)
        .args([Path::new("--walsy-shape"), &good, &strip])
        .arg(Path::new("--walsy-compose"))
        .arg("apple")
        .output()
        .expect("guard binary must run");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.lines().last().unwrap_or("").starts_with(
            "views_to_slices: error: argument --walsy-shape: conflicts with --walsy-compose"
        ),
        "stderr: {stderr}"
    );

    let out = Command::new(BIN)
        .args([Path::new("--walsy-shape"), &bad, &strip])
        .output()
        .expect("spec error binary must run");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.lines().last().unwrap_or("").contains("broken.shape:2:"),
        "stderr: {stderr}"
    );
    assert!(strip.exists() == false, "no strip may be written");
    fs::remove_dir_all(&dir).unwrap();
}
