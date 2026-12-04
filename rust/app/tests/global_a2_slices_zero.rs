use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a2-zero-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&Path]) -> Output {
    Command::new(BIN).args(args).output().expect("carve binary must run")
}

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR", "IHDR chunk");
    (
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
    )
}

fn payload(path: &Path) -> Value {
    let html = fs::read_to_string(path).unwrap();
    let line = html
        .lines()
        .find(|line| line.starts_with("const EMBEDDED = "))
        .expect("embedded payload line");
    serde_json::from_str(line.trim_start_matches("const EMBEDDED = ").trim_end_matches(';'))
        .expect("payload JSON")
}

fn carve(dir: &Path, preset: &'static str) -> Value {
    let strip = dir.join("slices.png");
    let html = dir.join("viewer.html");
    let out = run(&[
        Path::new("--walsy-compose"),
        Path::new(preset),
        &strip,
        Path::new("--walsy-slices"),
        Path::new("0"),
        Path::new("--walsy-html"),
        &html,
    ]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let payload = payload(&html);
    let count = payload["slices"].as_u64().unwrap() as usize;
    let slice_w = payload["sliceWidth"].as_u64().unwrap() as usize;
    let slice_h = payload["sliceHeight"].as_u64().unwrap() as usize;
    assert_eq!(png_size(&strip), ((count * slice_w) as u32, slice_h as u32));
    payload
}

#[test]
fn global_a2_zero_keeps_native_slice_count() {
    let dir = temp_dir("positive");
    let payload = carve(&dir, "apple");
    assert_eq!(payload["slices"], 40);
    assert_eq!(payload["sliceWidth"], 37);
    assert_eq!(payload["sliceHeight"], 39);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_zero_follows_the_preset_not_a_fixed_number() {
    let dir = temp_dir("negative");
    let apple = carve(&dir.join("apple"), "apple");
    let banana = carve(&dir.join("banana"), "banana");
    assert_ne!(apple["slices"], banana["slices"], "zero must mean native height");
    assert_eq!(banana["slices"], 11);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_zero_carve_is_byte_deterministic() {
    let dir = temp_dir("determinism");
    let a = dir.join("a");
    let b = dir.join("b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let payload_a = carve(&a, "apple");
    let payload_b = carve(&b, "apple");
    assert_eq!(payload_a, payload_b, "payload differs across runs");
    assert_eq!(
        fs::read(a.join("slices.png")).unwrap(),
        fs::read(b.join("slices.png")).unwrap(),
        "slices.png differs across runs"
    );
    assert_eq!(
        fs::read(a.join("viewer.html")).unwrap(),
        fs::read(b.join("viewer.html")).unwrap(),
        "viewer.html differs across runs"
    );
    fs::remove_dir_all(&dir).unwrap();
}
