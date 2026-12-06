//! The 3D modules are reachable through the carve action: mesh export,
//! mesh readout, turntable and the two colour passes all run on the carved volume.

use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

const SPEC: &str = "\
view 28 28
rect 4,4 24,24 fill=#92a0b2 edge=#18181e
view 28 28
rect 4,8 24,20 fill=#be8724 edge=#18181e
view 28 28
rect 8,4 20,24 fill=#92a0b2 edge=#18181e
view 28 28
rect 10,6 18,22 fill=#7a4c2a edge=#18181e
";

fn temp_dir() -> PathBuf {
    // A clock alone is not unique: libtest runs the tests of this binary in
    // parallel, and two tests that share a dir delete each other's outputs.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "walsy-a3-mesh-{}-{nanos}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn last_json(out: &std::process::Output) -> Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().last().unwrap_or("").trim();
    serde_json::from_str(line).unwrap_or_else(|e| panic!("json line {line:?}: {e}"))
}

#[test]
fn global_a3_mesh_bridge_exports_reads_and_colours() {
    let dir = temp_dir();
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let strip = dir.join("slices.png");
    let mesh = dir.join("carved.obj");
    let turntable = dir.join("carved-turn.png");

    let out = Command::new(BIN)
        .arg("--walsy-shape")
        .arg(&spec)
        .arg(&strip)
        .args(["--walsy-posterize", "8", "--walsy-quantize", "12"])
        .arg("--walsy-export")
        .arg(&mesh)
        .arg("--walsy-turntable")
        .arg(&turntable)
        .arg("--walsy-verdict")
        .output()
        .expect("carve binary must run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let verdict = last_json(&out);
    assert!(verdict["mesh_bytes"].as_u64().unwrap_or(0) > 0, "{verdict}");
    assert!(
        verdict["turntable_bytes"].as_u64().unwrap_or(0) > 0,
        "{verdict}"
    );

    let obj = fs::read_to_string(&mesh).expect("OBJ export");
    assert!(obj.contains("v ") && obj.contains("f "), "OBJ has vertices and faces");

    let out = Command::new(BIN)
        .arg("--walsy-inspect")
        .arg(&mesh)
        .output()
        .expect("inspect binary must run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = last_json(&out);
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(report["kind"], "obj", "{report}");
    assert!(report["triangles"].as_u64().unwrap_or(0) > 0, "{report}");

    let bytes = fs::read(&turntable).expect("turntable PNG");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as u64;
    let slice_w = verdict["sliceW"].as_u64().unwrap();
    assert!(
        width >= slice_w * 7,
        "seven frames must be at least seven slices wide: {width} vs {slice_w}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a3_autorun_four_up_view() {
    // Autorun supplies check.png as the preview, so --walsy-view must accept
    // that derived path and write a 2x2 four-up sheet there.
    let dir = temp_dir();
    let spec = dir.join("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let out = Command::new(BIN)
        .arg("--walsy-shape")
        .arg(&spec)
        .arg("--walsy-autorun")
        .arg(&dir)
        .args(["--walsy-view", "--walsy-size", "64"])
        .output()
        .expect("carve binary must run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let check = dir.join("check.png");
    let bytes = fs::read(&check).expect("four-up check.png");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!((width, height), (128, 128), "two 64px cells per axis");
    assert!(dir.join("viewer.html").is_file(), "autorun viewer");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a3_mesh_json_mode_evaluates_stdin() {
    let mut child = Command::new(BIN)
        .arg("--walsy-mesh")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("mesh binary must run");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"op":"box","size":[2,2,2]}"#)
        .unwrap();
    let out = child.wait_with_output().expect("mesh must exit");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = last_json(&out);
    assert_eq!(report["op"], "box", "{report}");
    assert_eq!(report["ok"], true, "{report}");
    assert!(report["triangles"].as_u64().unwrap_or(0) > 0, "{report}");
}
