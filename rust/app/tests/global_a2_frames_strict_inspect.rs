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

fn carve(dir: &Path, name: &str, body: &str) -> std::process::Output {
    let spec = dir.join(format!("{name}.shape"));
    fs::write(&spec, body).unwrap();
    let strip = dir.join(format!("{name}.png"));
    Command::new(BIN)
        .args([Path::new("--walsy-shape"), &spec, strip.as_path()])
        .arg("--walsy-verdict")
        .output()
        .expect("carve binary must run")
}

#[test]
fn global_a2_malformed_specs_fail_without_a_panic() {
    let dir = temp_dir("adversarial");
    let four = "\
view 40 40
rect 4,4 36,36 fill=#92a0b2 edge=#18181e
view 40 40
rect 4,4 36,36 fill=#be8724 edge=#18181e
view 40 40
rect 4,4 36,36 fill=#92a0b2 edge=#18181e
view 40 40
rect 4,4 36,36 fill=#7a4c2a edge=#18181e
";
    let thousand: String = (0..10_000)
        .map(|i| format!("{},{}", i % 40, (i / 40) % 40))
        .collect::<Vec<_>>()
        .join(" ");
    let cases = [
        ("unknown-op", "view 40 40\nblob 4,4 fill=#101018\n".to_owned()),
        ("unclosed-poly", "view 40 40\npoly 4,4 20,20 fill=#101018\n".to_owned()),
        ("nan-coords", "view 40 40\nrect NaN,0 10,10 fill=#101018\n".to_owned()),
        ("zero-view", "view 0 0\nrect 0,0 1,1 fill=#101018\n".to_owned()),
        (
            "huge-gon",
            format!("view 40 40\npoly {thousand} fill=#101018\n"),
        ),
        (
            "negative-rect",
            four.replace("rect 4,4 36,36", "rect -20,-20 -2,-2"),
        ),
        // The grammar has no view names, so a duplicated view block is the
        // duplicate-name case: it must be refused, not silently merged.
        ("duplicate-view", format!("view 40 40\n{four}")),
    ];
    for (name, body) in cases {
        let out = carve(&dir, name, &body);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name} stderr: {stderr}");
        assert!(
            stderr.lines().last().unwrap_or("").trim().len() > 0,
            "{name} must name the problem"
        );
        assert!(!stderr.contains("panicked"), "{name} panicked: {stderr}");
        assert!(
            !dir.join(format!("{name}.png")).exists(),
            "{name} must not write a strip"
        );
    }
    fs::remove_dir_all(&dir).unwrap();
}

fn lcg(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *seed >> 33
}

fn random_spec(seed: &mut u64) -> String {
    let palette = ["#3050a0", "#b07020", "#6a3a1a", "#207a4a"];
    let mut spec = String::new();
    for view in 0..4 {
        let size = 40 + lcg(seed) % 57; // 40..=96 keeps the derived carve readable
        let a = (size / 5) as i32;
        let b = (size - a as u64) as i32;
        let fill = palette[(lcg(seed) % 4) as usize];
        let edge = palette[(lcg(seed) % 4) as usize];
        spec.push_str(&format!("view {size} {size}\n"));
        match lcg(seed) % 3 {
            0 => spec.push_str(&format!("rect {a},{a} {b},{b} fill={fill} edge={edge}\n")),
            1 => spec.push_str(&format!(
                "circle {},{} {} fill={fill} edge={edge}\n",
                size / 2,
                size / 2,
                size / 3
            )),
            _ => {
                let mid = (size / 2) as i32;
                let top = (size / 6) as i32;
                let bottom = (size * 5 / 6) as i32;
                spec.push_str(&format!(
                    "poly {mid},{top} {a},{bottom} {b},{bottom} fill={fill} edge={edge}\n"
                ));
            }
        }
        // A one-pixel line keeps a plain filled block from being the only shape.
        if view == 3 {
            spec.push_str(&format!("line {a},{a} {b},{b} stroke=#101018\n"));
        }
    }
    spec
}

/// One property case: carve the spec twice and prove the strip invariant.
/// Returns the failure text instead of panicking so a worker cannot hide the
/// other cases behind its own unwind.
fn check_spec(dir: &Path, iter: usize, spec: &str) -> Result<(), String> {
    let mut bytes = Vec::new();
    let mut verdict = Value::Null;
    for run in ["a", "b"] {
        let out = carve(dir, &format!("spec-{iter}-{run}"), spec);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            return Err(format!("iter {iter}: {stderr}\n{spec}"));
        }
        verdict = last_json(&out);
        let png = dir.join(format!("spec-{iter}-{run}.png"));
        bytes.push(fs::read(&png).map_err(|e| format!("iter {iter}: {e}"))?);
    }
    let slices = verdict["slices"].as_u64().unwrap_or(0);
    let slice_w = verdict["sliceW"].as_u64().unwrap_or(0);
    let slice_h = verdict["sliceH"].as_u64().unwrap_or(0);
    let w = verdict["w"].as_u64().unwrap_or(0);
    if !(slices > 0 && slice_w > 0 && slice_h > 0) {
        return Err(format!("iter {iter}: {verdict}"));
    }
    if w % slices != 0 {
        return Err(format!("iter {iter}: {verdict}"));
    }
    if w != slices * slice_w {
        return Err(format!("iter {iter}: {verdict}"));
    }
    if bytes[0] != bytes[1] {
        return Err(format!("iter {iter}: strip bytes differ\n{spec}"));
    }
    fs::remove_file(dir.join(format!("spec-{iter}-a.png"))).unwrap();
    fs::remove_file(dir.join(format!("spec-{iter}-b.png"))).unwrap();
    for run in ["a", "b"] {
        let _ = fs::remove_file(dir.join(format!("spec-{iter}-{run}.shape")));
    }
    Ok(())
}

#[test]
fn global_a2_random_valid_specs_keep_the_strip_invariant() {
    let dir = temp_dir("property");
    let mut seed = 0x5eed_1234_abcd_ef01u64;
    // The 200 specs come from one sequential seed stream, so the cases are the
    // same on every run; only the carves fan out (each case owns its files).
    let specs: Vec<String> = (0..200).map(|_| random_spec(&mut seed)).collect();
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, 4);
    let chunk = specs.len().div_ceil(workers);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        let dir = dir.as_path();
        for (offset, group) in specs.chunks(chunk).enumerate() {
            let failures = &failures;
            scope.spawn(move || {
                for (index, spec) in group.iter().enumerate() {
                    if let Err(problem) = check_spec(dir, offset * chunk + index, spec) {
                        failures.lock().unwrap().push(problem);
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
