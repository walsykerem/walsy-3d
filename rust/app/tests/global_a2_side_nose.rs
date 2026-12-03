use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a2-side-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn carve(dir: &PathBuf, side: &str) -> Output {
    Command::new(BIN)
        .args([
            "--walsy-compose",
            "apple",
            dir.join("slices.png").to_str().unwrap(),
            "--walsy-slices",
            "8",
            "--walsy-side-nose",
            side,
        ])
        .output()
        .expect("carve binary must run")
}

#[test]
fn global_a2_side_nose_left_and_right_both_carve() {
    let dir = temp_dir("positive");
    let left = carve(&dir.join("left"), "left");
    let right = carve(&dir.join("right"), "right");
    assert!(left.status.success(), "stderr: {}", String::from_utf8_lossy(&left.stderr));
    assert!(right.status.success(), "stderr: {}", String::from_utf8_lossy(&right.stderr));
    let left_stdout = String::from_utf8_lossy(&left.stdout).into_owned();
    let right_stdout = String::from_utf8_lossy(&right.stdout).into_owned();
    let left_prefix = left_stdout.split(" -> ").next().unwrap();
    let right_prefix = right_stdout.split(" -> ").next().unwrap();
    assert_eq!(left_prefix, right_prefix, "left/right carve geometry differs");
    assert!(
        left_prefix.starts_with("8 slices of "),
        "unexpected stdout: {left_stdout}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_side_nose_flips_the_visible_shading() {
    let dir = temp_dir("negative");
    carve(&dir.join("left"), "left");
    carve(&dir.join("right"), "right");
    let left = fs::read(dir.join("left/slices.png")).unwrap();
    let right = fs::read(dir.join("right/slices.png")).unwrap();
    assert_eq!(&left[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    assert_eq!(&right[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    let left_dims = &left[16..24];
    let right_dims = &right[16..24];
    assert_eq!(left_dims, right_dims, "mirroring must not change dimensions");
    assert_ne!(left, right, "SIDE nose must flip the carved shading");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_side_nose_rejects_unknown_choice() {
    let dir = temp_dir("invalid");
    let out = carve(&dir, "auto");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).ends_with(
            "views_to_slices: error: argument --walsy-side-nose: invalid choice: 'auto' (choose from 'left', 'right')\n"
        )
    );
    fs::remove_dir_all(&dir).unwrap();
}
