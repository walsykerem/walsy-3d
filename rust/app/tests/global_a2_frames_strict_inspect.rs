//! `--walsy-frames` writes a motion frames sheet, `--walsy-inspect` reads a PNG
//! back as JSON, and `--walsy-strict` refuses a carve it can prove is wrong.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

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
    let dir = std::env::temp_dir().join(format!("walsy-a2-frames-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn last_json(out: &std::process::Output) -> Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().last().unwrap_or("").trim().to_owned();
    serde_json::from_str(&line).unwrap_or_else(|e| panic!("json line {line:?}: {e}"))
}

#[test]
fn global_a2_frames_strict_and_inspect_report_their_artifacts() {
    let dir = temp_dir("artifacts");
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let strip = dir.join("slices.png");
    let frames = dir.join("slices-frames.png");

    let out = Command::new(BIN)
        .args([Path::new("--walsy-shape"), &spec, &strip])
        .args(["--walsy-frames", "6", "--walsy-strict", "--walsy-verdict"])
        .output()
        .expect("carve binary must run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let verdict = last_json(&out);
    assert!(
        verdict["frames_bytes"].as_u64().unwrap_or(0) > 0,
        "verdict: {verdict}"
    );
    let bytes = fs::read(&frames).expect("frames sheet");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    let sheet_w = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as u64;
    let slice_w = verdict["sliceW"].as_u64().unwrap();
    assert!(
        sheet_w > slice_w * 4,
        "6 frames must be wider than 5 slices: {sheet_w} vs {slice_w}"
    );

    let out = Command::new(BIN)
        .args([Path::new("--walsy-inspect"), &frames])
        .output()
        .expect("inspect binary must run");
    assert!(out.status.success(), "inspect failed");
    let report = last_json(&out);
    assert_eq!(report["ok"], true, "report: {report}");
    assert_eq!(report["w"].as_u64(), Some(sheet_w), "report: {report}");
    assert_eq!(report["bytes"].as_u64(), Some(bytes.len() as u64));
    assert!(report["colours"].as_u64().unwrap_or(0) > 1, "{report}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_strict_exits_three_on_a_single_slice_strip() {
    let dir = temp_dir("strict");
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let strip = dir.join("slices.png");
    let out = Command::new(BIN)
        .args([Path::new("--walsy-shape"), &spec, &strip])
        .args(["--walsy-slices", "1", "--walsy-strict"])
        .output()
        .expect("strict binary must run");
    assert_eq!(out.status.code(), Some(3));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .last()
            .unwrap_or("")
            .starts_with("views_to_slices: ERR: strict: "),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_same_spec_carves_byte_identical_output() {
    let dir = temp_dir("determinism");
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let mut carried = Vec::new();
    for run in ["a", "b"] {
        let strip = dir.join(format!("{run}.png"));
        let out = Command::new(BIN)
            .args([Path::new("--walsy-shape"), &spec, &strip])
            .args(["--walsy-frames", "4"])
            .output()
            .expect("carve binary must run");
        assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
        carried.push((
            fs::read(&strip).unwrap(),
            fs::read(dir.join(format!("{run}-frames.png"))).unwrap(),
        ));
    }
    assert_eq!(carried[0].0, carried[1].0, "strip bytes differ between runs");
    assert_eq!(carried[0].1, carried[1].1, "frames bytes differ between runs");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_frames_reject_a_count_outside_the_range() {
    let out = Command::new(BIN)
        .args(["a.png", "b.png", "--walsy-frames", "33"])
        .output()
        .expect("guard binary must run");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .last()
            .unwrap_or("")
            .contains("--walsy-frames: out of range: '33' (1..32)"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
