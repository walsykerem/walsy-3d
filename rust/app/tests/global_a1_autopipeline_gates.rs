use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source() -> String {
    fs::read_to_string(root().join("rust/app/src/units/scripts.rs")).expect("read scripts.rs")
}

fn global_rs_tests() -> Vec<String> {
    let mut out = Vec::new();
    let rust_dir = root().join("rust");
    for crate_dir in fs::read_dir(&rust_dir).expect("rust dir").flatten() {
        let tests = crate_dir.path().join("tests");
        let Ok(entries) = fs::read_dir(tests) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("global_t") && name.ends_with(".rs") {
                out.push(name.trim_end_matches(".rs").to_string());
            }
        }
    }
    out.sort();
    out
}

fn missing_entries(src: &str, names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|n| !src.contains(&format!("\"{n}\"")))
        .cloned()
        .collect()
}

const A6_HARNESSES: &[&str] = &["global_a6_gesture.html"];

fn before(src: &str, a: &str, b: &str) -> bool {
    match (src.find(a), src.find(b)) {
        (Some(x), Some(y)) => x < y,
        _ => false,
    }
}

fn missing_a6(src: &str) -> Vec<&'static str> {
    let glob = src.contains("global_a6_*");
    A6_HARNESSES
        .iter()
        .copied()
        .filter(|name| {
            !glob
                && !src.contains(name)
                && !src.contains(name.trim_end_matches(".html"))
        })
        .collect()
}

#[test]
fn drift_autopipeline_runs_check_and_verify_gates() {
    let src = source();
    assert!(src.contains("fn lint_gate("));
    // Both modes still run; they now overlap the angle renders inside one scoped thread.
    assert!(src.contains("[\"check\", \"verify\"]"));
    assert!(src.contains("let lint = scope.spawn("));
    assert!(src.contains("lint-{mode}.log"));
    assert!(src.contains("µs/check"));
    let lint_rows = "for (mode, result, spawns, started_us) in linted";
    assert!(
        before(&src, "match negative_control(", lint_rows),
        "negative control row is reported before the lint rows"
    );
    assert!(
        before(&src, "match pipeline_tests(&dir, &mut spawns)", lint_rows),
        "pipeline tests row is reported before the lint rows"
    );
}

#[test]
fn drift_autopipeline_records_negative_control_and_tests() {
    let src = source();
    assert!(src.contains("match negative_control("));
    assert!(src.contains("pipeline_tests(&dir, &mut spawns)"));
    // spawns are measured now: pipeline_tests/lint_gate bump the counter, the rows print it.
    assert!(src.contains("*spawns += suites.len()"));
    assert!(src.contains("let total_spawns: usize = rows.iter().map(|row| row.spawns).sum()"));
    assert!(!src.contains("pipeline_test_count"));
    assert!(!src.contains("× 12"));
}

#[test]
fn drift_mcp_global_test_is_in_the_chain() {
    let src = source();
    assert!(src.contains("global_t11_mcp_protocol"));
    assert!(src.contains("rust/mcp/Cargo.toml"));
    assert!(src.contains("MCP_PIPELINE_TESTS"));
    assert!(src.contains("global_t09_lint_negative"));
    assert!(src.contains("rust/lint-skill/Cargo.toml"));
}

#[test]
fn drift_every_global_rs_test_is_in_the_chain() {
    let names = global_rs_tests();
    assert!(names.len() >= 12);
    assert!(missing_entries(&source(), &names).is_empty());
    let skill = fs::read_to_string(root().join("SKILL.md")).expect("read SKILL.md");
    assert!(skill.contains("tests/global/*.html"));
    assert!(skill.contains("rust/*/tests/global_t*.rs"));
    assert!(skill.contains("negatif kontrol"));
}

#[test]
fn autopipeline_actually_runs_and_writes_artifacts() {
    // The pipeline runs this test in its own cargo-test phase; a second level would
    // spawn a third and never settle, so the nested run stops here.
    if std::env::var_os("WALSY_PIPELINE_DEPTH").is_some() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("walsy-autopipeline-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let err_path = std::env::temp_dir().join(format!("walsy-autopipeline-{}.err", std::process::id()));
    let err_file = fs::File::create(&err_path).expect("pipeline log");
    let mut child = Command::new(env!("CARGO_BIN_EXE_views_to_slices"))
        .args(["--walsy-autopipeline", "pear", "--walsy-autorun"])
        .arg(&dir)
        .env("WALSY_PIPELINE_DEPTH", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(err_file))
        // Own process group: kill_tree signals -pid, and without this the group is
        // the harness's own, so only the direct child dies and the cargo-test/Chrome
        // grandchildren keep writing into the directory deleted on the next line.
        .process_group(0)
        .spawn()
        .expect("spawn views_to_slices");
    // Stop at the carve/preview/viewer artifacts: the test phase would need the cargo
    // target-dir lock this very `cargo test` process holds, so waiting for tests.log
    // here can only deadlock until the deadline.
    let wanted = ["slices.png", "check.png", "viewer.html"];
    // 300 s, not 120: `--walsy-gates` runs this target beside the full app suite and the
    // cli/scripts-rs unit tests, which roughly triples the wall time of the spawned pipeline.
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut missing = wanted.to_vec();
    let mut exited = None;
    while Instant::now() < deadline {
        missing = wanted
            .iter()
            .filter(|name| !dir.join(name).exists())
            .copied()
            .collect();
        if missing.is_empty() {
            break;
        }
        // A child that died early would otherwise burn the whole deadline: the
        // files can never appear, so report its own failure instead of a stall.
        if let Some(status) = child.try_wait().expect("wait views_to_slices") {
            exited = Some(status);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    scripts_rs::runner::kill_tree(&mut child);
    let _ = child.wait();
    let log = fs::read_to_string(&err_path).unwrap_or_default();
    let _ = fs::remove_file(&err_path);
    let _ = fs::remove_dir_all(&dir);
    if let Some(status) = exited {
        let tail: String = log.lines().rev().take(8).collect::<Vec<_>>().join(" / ");
        panic!("pipeline exited early ({status}) before writing {missing:?}: {tail}");
    }
    assert!(missing.is_empty(), "pipeline never wrote {missing:?}");
}

#[test]
fn chain_check_has_negative_control() {
    let names = vec!["present".to_string(), "absent".to_string()];
    assert_eq!(missing_entries("\"present\"", &names), vec!["absent"]);
    assert_eq!(missing_entries("\"\"", &names), names);
}

#[test]
fn drift_cli_gate_runs_global_tests_before_check() {
    let cli = fs::read_to_string(root().join("rust/cli/src/main.rs")).expect("CLI source");
    // The verdict is part of the needle: `let _ = run(...)` (lint failure swallowed)
    // must not satisfy this test.
    let check = "run(\"lint check\", command).map(|_| ())";
    assert!(cli.contains(check), "lint check verdict dropped from CLI gate");
    for suite in ["app_test_executables(workspace, target)?;", "run(\"global test\", cmd)"] {
        assert!(cli.contains(suite), "missing {suite:?}");
        assert!(before(&cli, suite, check), "{suite:?} runs after lint check");
    }
    let html = "html_harnesses(workspace)?;";
    assert!(cli.contains(html), "missing A6 html gate");
    assert!(before(&cli, html, check), "A6 html gate runs after lint check");
}

#[test]
fn test_order_check_has_negative_control() {
    assert!(before("run tests; run check", "run tests", "run check"));
    assert!(!before("run check; run tests", "run tests", "run check"));
    assert!(!before("run tests", "run tests", "run check"));
}

#[test]
fn drift_a6_harnesses_are_wired_into_gate_paths() {
    // Each gate file must name every A6 harness it drives, invoke the harness with
    // explicit positive/negative arguments, and consume its verdict; a filename
    // mention alone would let a dropped or argument-less call pass unnoticed.
    let names: Vec<String> = A6_HARNESSES
        .iter()
        .map(|name| name.trim_end_matches(".html").to_string())
        .collect();
    for (path, label, calls) in [
        (
            "rust/app/src/units/scripts.rs",
            "app pipeline",
            ["a6_chrome(root, false, &dir.0)", "a6_chrome(root, true, &dir.0)"],
        ),
        (
            "rust/cli/src/main.rs",
            "cli gate",
            [
                "a6_chrome(workspace, &chrome, false, &dir.0)",
                "a6_chrome(workspace, &chrome, true, &dir.0)",
            ],
        ),
    ] {
        let src = fs::read_to_string(root().join(path)).expect("gate source");
        let missing = missing_entries(&src, &names);
        assert!(
            missing.is_empty(),
            "{label} ({path}) missing A6 harness refs: {missing:?}"
        );
        let unwired = missing_a6_wiring(&src, &calls);
        assert!(unwired.is_empty(), "{label} ({path}) not wired: {unwired:?}");
    }
    for name in A6_HARNESSES {
        let harness = fs::read_to_string(root().join("tests/global").join(name))
            .unwrap_or_else(|e| panic!("read {name}: {e}"));
        let missing = missing_a6_wiring(&harness, &[]);
        assert!(missing.is_empty(), "{name} cannot produce a verdict: {missing:?}");
    }
}

const A6_VERDICT_KEYS: &[&str] = &[
    "loaded",
    "linked",
    "drag_ok",
    "sun_ok",
    "key_ok",
    "zoom_changed",
    "clamp_ok",
];

/// A gate must invoke the harness with both polarities and parse the verdict;
/// the harness itself must emit one parseable verdict object with every flag.
fn missing_a6_wiring(src: &str, calls: &[&str]) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for call in calls {
        if !src.contains(call) {
            missing.push((*call).to_string());
        }
    }
    // The harness serialises the verdict into the DOM; the gate reads it back out.
    let written = src.contains("JSON.stringify");
    let read_back =
        src.contains("</pre>") && (src.contains("serde_json::from_str") || src.contains("a6_flag("));
    if !written && !read_back {
        missing.push("parseable verdict".to_string());
    }
    if !src.contains("const NEGATIVE = false;") {
        missing.push("negative switch".to_string());
    }
    // The harness declares `key:` and the caller reads `"key"`; either proves the flag.
    for key in A6_VERDICT_KEYS {
        if !src.contains(&format!("\"{key}\"")) && !src.contains(&format!("{key}:")) {
            missing.push(key.to_string());
        }
    }
    missing
}

#[test]
fn a6_harnesses_are_wired_into_gate_paths_has_negative_control() {
    let calls = ["a6_chrome(root, false, &dir.0)", "a6_chrome(root, true, &dir.0)"];
    let empty = missing_a6_wiring("", &calls);
    assert!(!empty.is_empty());
    assert!(empty.contains(&"negative switch".to_string()));
    assert!(empty.contains(&"clamp_ok".to_string()));
    // A call with the wrong polarity arguments is not a wiring.
    assert!(!missing_a6_wiring(&source(), &["a6_chrome(root, &dir.0)"]).is_empty());
    let harness = fs::read_to_string(root().join("tests/global/global_a6_gesture.html"))
        .expect("harness source");
    assert!(missing_a6_wiring(&harness, &[]).is_empty());
}

#[test]
fn a6_wiring_check_has_negative_control() {
    assert_eq!(missing_a6(""), A6_HARNESSES);
    assert_eq!(missing_a6("gesture.html"), A6_HARNESSES);
    assert!(missing_a6("tests/global/global_a6_gesture.html").is_empty());
    assert!(missing_a6("glob tests/global/global_a6_*.html").is_empty());
}
