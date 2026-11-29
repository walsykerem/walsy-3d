use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a2-one-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn carve(dir: &Path, count: &'static str) -> (Vec<u8>, Value) {
    let strip = dir.join("slices.png");
    let html = dir.join("viewer.html");
    let out = Command::new(BIN)
        .args([
            Path::new("--walsy-compose"),
            Path::new("apple"),
            &strip,
            Path::new("--walsy-slices"),
            Path::new(count),
            Path::new("--walsy-html"),
            &html,
        ])
        .output()
        .expect("carve binary must run");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let bytes = fs::read(&strip).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR", "IHDR chunk");
    let html = fs::read_to_string(&html).unwrap();
    let line = html
        .lines()
        .find(|line| line.starts_with("const EMBEDDED = "))
        .expect("embedded payload line");
    let payload: Value = serde_json::from_str(
        line.trim_start_matches("const EMBEDDED = ").trim_end_matches(';'),
    )
    .expect("payload JSON");
    (bytes, payload)
}

#[test]
fn global_a2_one_slice_contract() {
    let dir = temp_dir("positive");
    let (bytes, payload) = carve(&dir, "1");
    assert_eq!(payload["slices"], 1);
    assert_eq!(payload["sliceWidth"], 4);
    assert_eq!(payload["sliceHeight"], 4);
    assert_eq!(
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        4,
        "strip width = slices * sliceWidth"
    );
    assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 4);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_one_slice_is_not_the_native_stack() {
    let dir = temp_dir("negative");
    let (one, one_payload) = carve(&dir.join("one"), "1");
    let (native, native_payload) = carve(&dir.join("native"), "0");
    assert_ne!(one_payload["slices"], native_payload["slices"]);
    assert_ne!(one, native, "one slice must collapse the full stack");
    fs::remove_dir_all(&dir).unwrap();
}
