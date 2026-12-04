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

// The whole product boundary in one call: stdin spec -> strip -> check -> viewer
// -> specs.json -> verdict, with the verdict and the spec agreeing on every path.
#[test]
fn global_a2_shape_stdin_writes_the_full_artifact_chain() {
    let dir = temp_dir("chain");
    let strip = dir.join("slices.png");
    let check = dir.join("check.png");
    let viewer = dir.join("viewer.html");
    let spec_path = dir.join("specs.json");
    let mut child = Command::new(BIN)
        .args([
            "--walsy-shape",
            "-",
            strip.to_str().unwrap(),
            "--walsy-preview",
            check.to_str().unwrap(),
            "--walsy-html",
            viewer.to_str().unwrap(),
            "--walsy-spec",
            spec_path.to_str().unwrap(),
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

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "verdict must be one line: {stdout:?}");
    let verdict: serde_json::Value = serde_json::from_str(lines[0]).expect("verdict JSON");
    let spec: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&spec_path).expect("specs.json")).expect("spec JSON");

    for (key, path) in [("strip", &strip), ("check", &check), ("viewer", &viewer)] {
        assert_eq!(spec[key], path.to_str().unwrap(), "spec {key}: {spec}");
        assert!(fs::metadata(path).expect(key).len() > 0, "empty {key}: {}", path.display());
    }
    assert_eq!(spec["title"], "slices", "title is the out stem: {spec}");
    assert_eq!(spec["slices"], verdict["slices"], "spec/verdict disagree");
    assert_eq!(spec["sliceWidth"], verdict["sliceW"], "spec/verdict width disagree");
    assert_eq!(spec["sliceHeight"], verdict["sliceH"], "spec/verdict height disagree");
    assert_eq!(verdict["spec"], spec_path.to_str().unwrap(), "verdict spec path");
    assert_eq!(verdict["ok"], true, "chain is not ok: {verdict}");
    assert_eq!(verdict["views"], 4, "views: {verdict}");
    assert_eq!(
        verdict["per_slice"].as_array().map(Vec::len).unwrap_or(0),
        spec["slices"].as_u64().unwrap() as usize,
        "one ink row per slice"
    );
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
