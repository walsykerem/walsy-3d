//! Drives tests/global/t12-viewer-keys.html against the shipped viewer and, as a
//! negative control, against a copy with the keydown modifier guard removed —
//! proving the harness actually detects the bug it guards.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

/// The exact guard line inside the viewer's `<script>` (leading two spaces).
const MODIFIER_GUARD: &str = "  if (e.metaKey || e.ctrlKey || e.altKey) return;\n";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

fn harness() -> PathBuf {
    root().join("tests/global/t12-viewer-keys.html")
}

fn viewer() -> PathBuf {
    root().join("examples/dancing-dog/viewer.html")
}

fn node_ready() {
    let out = Command::new("node")
        .arg("--version")
        .output()
        .expect("BLOCKER: node unavailable; t12-viewer-keys harness not executed");
    assert!(
        out.status.success(),
        "node --version failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn json_line(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.trim_start().starts_with('{'))
        .map(|l| l.trim().to_string())
        .unwrap_or_default()
}

fn run(viewer_path: &Path) -> (bool, String) {
    let out = Command::new("node")
        .arg(harness())
        .arg(viewer_path)
        .current_dir(root())
        .output()
        .expect("run t12 harness");
    let line = json_line(&out);
    assert!(
        line.contains("\"test\":\"t12-viewer-keys\""),
        "harness did not emit the t12 JSON line: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), line)
}

#[test]
fn global_t12_viewer_keys_harness_passes() {
    node_ready();
    let (ok, line) = run(&viewer());
    assert!(ok, "harness nonzero for shipped viewer: {line}");
    assert!(line.contains("\"ok\":true"), "expected ok:true, got {line}");
}

#[test]
fn global_t12_viewer_keys_negative_control_without_guard_fails() {
    node_ready();
    let source = fs::read_to_string(viewer()).expect("shipped viewer readable");
    assert!(
        source.contains(MODIFIER_GUARD),
        "modifier guard line missing from shipped viewer: {MODIFIER_GUARD:?}"
    );
    let mutated = source.replacen(MODIFIER_GUARD, "", 1);
    assert_ne!(mutated, source, "negative control did not mutate viewer");

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-t12-neg-{}-{unique}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp control dir");
    let copy = dir.join("viewer.html");
    fs::write(&copy, mutated).expect("temp control viewer");

    let (ok, line) = run(&copy);
    fs::remove_dir_all(&dir).ok();

    assert!(!ok, "unguarded viewer unexpectedly passed: {line}");
    assert!(
        line.contains("\"ok\":false"),
        "negative control should report ok:false, got {line}"
    );
}
