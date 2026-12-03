//! `--walsy-shape -` reads a plain-text spec from stdin, and `--walsy-verdict`
//! turns the whole carve into one JSON line, so an agent never needs a vision
//! turn on check.png to know the carve worked.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

// Four equal 40x40 views: the 14% area gate must keep every view.
const SPEC: &str = "\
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
    let dir = std::env::temp_dir().join(format!("walsy-a2-stdin-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn global_a2_shape_stdin_verdict_carves_and_reports_one_json_line() {
    let dir = temp_dir("verdict");
    let strip = dir.join("slices.png");
    let check = dir.join("check.png");
    let viewer = dir.join("viewer.html");

    let mut child = Command::new(BIN)
        .args([
            "--walsy-shape",
            "-",
            strip.to_str().unwrap(),
            "--walsy-preview",
            check.to_str().unwrap(),
            "--walsy-html",
            viewer.to_str().unwrap(),
            "--walsy-verdict",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("stdin carve binary must spawn");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(SPEC.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "verdict must be one line, got: {stdout:?}");
    let verdict: serde_json::Value = serde_json::from_str(lines[0]).expect("verdict JSON");

    assert_eq!(verdict["ok"], true, "verdict: {verdict}");
    assert!(verdict["slices"].as_u64().unwrap() > 1, "verdict: {verdict}");
    assert_eq!(verdict["views"].as_u64(), Some(4), "verdict: {verdict}");
    assert!(verdict["w"].as_u64().unwrap() > 0, "verdict: {verdict}");
    assert!(verdict["h"].as_u64().unwrap() > 0, "verdict: {verdict}");
    assert!(verdict["strip_bytes"].as_u64().unwrap() > 0, "verdict: {verdict}");
    assert!(verdict["preview_bytes"].as_u64().unwrap() > 0, "verdict: {verdict}");
    assert!(verdict["viewer_bytes"].as_u64().unwrap() > 0, "verdict: {verdict}");
    let agreement = verdict["agreement"].as_f64().unwrap();
    assert!((0.0..=1.0).contains(&agreement), "verdict: {verdict}");

    for path in [&strip, &check, &viewer] {
        assert!(!fs::read(path).expect("artifact").is_empty(), "{}", path.display());
    }
    assert_eq!(&fs::read(&strip).unwrap()[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_shape_stdin_spec_writes_generated_truth() {
    let dir = temp_dir("spec");
    let strip = dir.join("slices.png");
    let check = dir.join("check.png");
    let viewer = dir.join("viewer.html");
    let spec_path = dir.join("specs.json");

    let mut child = Command::new(BIN)
        .args([
            "--walsy-shape",
            "-",
            strip.to_str().unwrap(),
            "--walsy-spec",
            spec_path.to_str().unwrap(),
            "--walsy-preview",
            check.to_str().unwrap(),
            "--walsy-html",
            viewer.to_str().unwrap(),
            "--walsy-verdict",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("stdin carve binary must spawn");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(SPEC.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));

    let text = fs::read_to_string(&spec_path).expect("carve writes specs.json");
    let spec: serde_json::Value = serde_json::from_str(&text).expect("specs.json parses");
    let slices = spec["slices"].as_u64().expect("slices");
    let slice_w = spec["sliceWidth"].as_u64().expect("sliceWidth");
    let png = fs::read(&strip).unwrap();
    let strip_w = u32::from_be_bytes(png[16..20].try_into().unwrap()) as u64;
    assert_eq!(slices * slice_w, strip_w, "slices * sliceWidth = strip width: {spec}");
    assert!(spec["sliceHeight"].as_u64().unwrap() > 0, "sliceHeight: {spec}");
    assert_eq!(spec["sheet"], spec["top"], "one generated sheet holds all views");
    for key in ["sheet", "strip", "check", "viewer"] {
        let path = spec[key].as_str().unwrap_or_else(|| panic!("{key}: {spec}"));
        assert!(!fs::read(path).expect(key).is_empty(), "{key}: {path}");
    }
    let verdict: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).expect("verdict JSON");
    assert_eq!(verdict["spec"], spec_path.to_str().unwrap(), "verdict: {verdict}");
    assert_eq!(verdict["sliceW"], spec["sliceWidth"], "verdict: {verdict}");
    assert_eq!(verdict["sliceH"], spec["sliceHeight"], "verdict: {verdict}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_shape_stdin_verdict_ok_is_false_without_preview() {
    let dir = temp_dir("no-preview");
    let strip = dir.join("slices.png");
    let mut child = Command::new(BIN)
        .args([
            "--walsy-shape",
            "-",
            strip.to_str().unwrap(),
            "--walsy-verdict",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("stdin carve binary must spawn");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(SPEC.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let verdict: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).expect("verdict JSON");
    assert_eq!(verdict["ok"], true, "strip alone is still ok: {verdict}");
    assert_eq!(verdict["preview_bytes"], serde_json::Value::Null);
    fs::remove_dir_all(&dir).unwrap();
}
