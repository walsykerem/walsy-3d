use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_views_to_slices"))
        .args(args)
        .output()
        .expect("spawn views_to_slices")
}

fn output_text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// The parser's OPTIONS table is the source of truth for which long flags exist.
fn parser_flags() -> Vec<String> {
    let src = fs::read_to_string(root().join("rust/app/src/units/scripts.rs")).expect("read scripts.rs");
    let start = src.find("const OPTIONS").expect("OPTIONS table");
    let open = start + src[start..].find('[').expect("OPTIONS open");
    let close = open + src[open..].find("];").expect("OPTIONS close");
    src[open + 1..close]
        .split("(\"")
        .skip(1)
        .filter_map(|chunk| chunk.split('"').next())
        .map(str::to_string)
        .collect()
}

fn assert_fails(args: &[&str], needle: &str) {
    let out = run(args);
    assert!(!out.status.success(), "expected failure: {args:?}");
    let text = output_text(&out);
    assert!(text.contains(needle), "missing {needle:?} in {text:?}");
}

const FLAGS: &[&str] = &[
    "--help",
    "--walsy-slices",
    "--walsy-top-nose",
    "--walsy-side-nose",
    "--walsy-order",
    "--walsy-colours",
    "--walsy-compose",
    "--walsy-shape",
    "--walsy-autorun",
    "--walsy-autopipeline",
    "--walsy-hd",
    "--walsy-shade",
    "--walsy-round",
    "--walsy-dark-thresh",
    "--walsy-bg-tol",
    "--walsy-preview",
    "--walsy-html",
    "--walsy-normals",
    "--walsy-emissive",
    "--walsy-spec",
    "--walsy-verdict",
    "--walsy-frames",
    "--walsy-inspect",
    "--walsy-mesh",
    "--walsy-export",
    "--walsy-turntable",
    "--walsy-posterize",
    "--walsy-quantize",
    "--walsy-strict",
 "--walsy-mm-per-px",
 "--walsy-view",
 "--walsy-size",
 "--walsy-svg",
 "--version",
];

#[test]
fn numeric_flags_reject_out_of_range() {
    for (flag, value) in [
        ("--walsy-colours", "-1"),
        ("--walsy-colours", "300"),
        ("--walsy-shade", "-0.2"),
        ("--walsy-shade", "NaN"),
        ("--walsy-dark-thresh", "300"),
        ("--walsy-bg-tol", "-1"),
    ] {
        assert_fails(&[flag, value], "out of range");
    }
}

#[test]
fn compose_conflicts_with_autopipeline_preset() {
    assert_fails(
        &[
            "--walsy-autopipeline",
            "grape",
            "--walsy-compose",
            "apple",
            "--walsy-autorun",
            "out",
        ],
        "conflicts with --walsy-autopipeline",
    );
}

// --walsy-autorun alone implies the three artifacts and their names inside the dir.
#[test]
fn autorun_implies_slices_check_and_viewer_paths() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a1-autorun-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = run(&[
        "--walsy-compose",
        "apple",
        "--walsy-autorun",
        dir.to_str().unwrap(),
    ]);
    let text = output_text(&out);
    assert!(out.status.success(), "{text:?}");
    for name in ["slices.png", "check.png", "viewer.html"] {
        let path = dir.join(name);
        assert!(path.is_file(), "autorun did not write {name}: {text:?}");
        assert!(std::fs::metadata(&path).unwrap().len() > 0, "empty {name}");
    }
    assert!(
        text.contains(&dir.join("slices.png").to_string_lossy().into_owned())
            && text.contains(&dir.join("check.png").to_string_lossy().into_owned())
            && text.contains(&dir.join("viewer.html").to_string_lossy().into_owned()),
        "stdout must name every implied path: {text:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

// With a composing preset, autorun owns the out path: a positional out is a conflict.
#[test]
fn autorun_rejects_a_positional_out_beside_a_preset() {
    assert_fails(
        &["--walsy-compose", "apple", "slices.png", "--walsy-autorun", "out"],
        "unrecognized arguments: positional out with --walsy-autorun",
    );
}

#[test]
fn autopipeline_requires_autorun() {
    assert_fails(
        &["--walsy-autopipeline", "pear"],
        "the following arguments are required: --walsy-autorun",
    );
}

#[test]
fn extra_positionals_after_separator_rejected() {
    assert_fails(&["--", "a", "b", "c"], "unrecognized arguments: c");
}

#[test]
fn help_works_and_unknown_flag_fails() {
    let out = run(&["-h"]);
    assert!(out.status.success());
    let text = output_text(&out);
    assert!(text.contains("usage: views_to_slices"));
    assert_fails(&["--walsy-nope"], "unrecognized arguments");
}

#[test]
fn help_lists_every_long_flag_and_no_bogus_flag() {
    let out = run(&["-h"]);
    assert!(out.status.success());
    let text = output_text(&out);
    for flag in FLAGS {
        assert!(text.contains(flag), "help missing {flag:?}");
    }
    let known = parser_flags();
    for flag in &known {
        assert!(text.contains(flag), "help missing parser flag {flag:?}");
    }
    for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        if token.starts_with("--walsy-") {
            assert!(
                known.iter().any(|f| f == token),
                "help advertises unknown flag {token:?}"
            );
        }
    }
    assert!(!text.contains("--walsy-nope"), "bogus flag advertised in help");
}

#[test]
fn flag_derivation_has_negative_control() {
    let flags = parser_flags();
    assert_eq!(flags.len(), FLAGS.len(), "parser flag table not fully parsed");
    assert!(flags.iter().any(|f| f == "--walsy-autopipeline"));
    assert!(!flags.iter().any(|f| f == "--walsy-nope"));
}

#[test]
fn valid_numeric_boundaries_are_accepted() {
    let out = run(&[
        "--walsy-colours",
        "256",
        "--walsy-shade",
        "1",
        "--walsy-dark-thresh",
        "255",
        "--walsy-bg-tol",
        "255",
    ]);
    let text = output_text(&out);
    assert!(
        text.contains("the following arguments are required: sheet, out"),
        "{text:?}"
    );
    assert!(!text.contains("out of range"), "{text:?}");

    let bad = run(&["--walsy-colours", "257"]);
    assert!(
        output_text(&bad).contains("out of range"),
        "boundary check lost its negative control"
    );
}

// Long flags the cli orchestrator accepts, read off its own string literals.
fn cli_flags() -> Vec<String> {
    let src = fs::read_to_string(root().join("rust/cli/src/main.rs")).expect("read cli/main.rs");
    let mut out = Vec::new();
    for (i, _) in src.match_indices("\"--walsy-") {
        let rest = &src[i + 1..];
        if let Some(k) = rest.find('"') {
            out.push(rest[..k].to_string());
        }
    }
    // Drop message literals like "--walsy-autorun <dir> required" or "...=value".
    out.retain(|f| {
        f.len() > 8
            && f[2..]
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    });
    out.sort();
    out.dedup();
    let all = out.clone();
    // Drop truncated literals like "--walsy-"/"--walsy-s" used as prefixes.
    out.retain(|f| !all.iter().any(|g| g != f && g.starts_with(f.as_str())));
    out
}

fn skill_flags() -> Vec<String> {
    let md = fs::read_to_string(root().join("SKILL.md")).expect("read SKILL.md");
    let mut out: Vec<String> = md
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|t| t.starts_with("--walsy-") && t.len() > 8)
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn skill_documented_flags_are_accepted_by_some_binary() {
    let known: Vec<String> = parser_flags().into_iter().chain(cli_flags()).collect();
    let documented = skill_flags();
    assert!(
        documented.len() >= 15,
        "SKILL.md flag table not parsed: {documented:?}"
    );
    for flag in &documented {
        assert!(
            known.iter().any(|k| k == flag),
            "SKILL.md documents {flag:?} which no binary accepts; known: {known:?}"
        );
    }
    // Negative control: the extraction is not simply "everything".
    assert!(!known.iter().any(|k| k == "--walsy-nope"));
    assert!(documented.iter().any(|f| f == "--walsy-slices"));
    assert!(documented.iter().any(|f| f == "--walsy-gates"));
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "walsy-a1-flags-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn as_str(path: &Path) -> &str {
    path.to_str().expect("utf8 path")
}

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "{}: not a PNG",
        path.display()
    );
    let width = u32::from_be_bytes(bytes[16..20].try_into().expect("png width"));
    let height = u32::from_be_bytes(bytes[20..24].try_into().expect("png height"));
    (width, height)
}

#[test]
fn svg_flag_writes_real_vector_output() {
    let dir = temp_dir("svg");
    let out = dir.join("slices.png");
    let svg = dir.join("views.svg");
    let result = run(&[
        "--walsy-compose",
        "apple",
        as_str(&out),
        "--walsy-svg",
        as_str(&svg),
    ]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert!(out.is_file(), "strip missing next to SVG");
    let text = fs::read_to_string(&svg).expect("read svg");
    assert!(text.starts_with("<svg "), "svg does not open with <svg>: {text:.80}");
    assert!(text.contains("<rect "), "svg carries no carved rects");
    assert_eq!(text.matches("</svg>").count(), 1, "svg not closed once");
    assert!(
        fs::metadata(&svg).expect("svg metadata").len() > 1000,
        "svg is a stub"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn view_and_size_flags_write_four_up_sheet_at_requested_cell_size() {
    let dir = temp_dir("view");
    let out = dir.join("slices.png");
    let check = dir.join("check.png");
    let result = run(&[
        "--walsy-compose",
        "apple",
        as_str(&out),
        "--walsy-preview",
        as_str(&check),
        "--walsy-view",
        "--walsy-size",
        "96",
    ]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert_eq!(png_size(&check), (192, 192), "four-up cell edge not honoured");

    // Negative control: --walsy-view without --walsy-preview is rejected, not ignored.
    let bad = run(&[
        "--walsy-compose",
        "apple",
        as_str(&dir.join("n.png")),
        "--walsy-view",
    ]);
    assert!(!bad.status.success(), "view without preview should fail");
    assert!(
        output_text(&bad).contains("requires --walsy-preview"),
        "{:?}",
        output_text(&bad)
    );

    // Out-of-range cell edge is rejected at the boundary the help advertises.
    let bad = run(&[
        "--walsy-compose",
        "apple",
        as_str(&dir.join("m.png")),
        "--walsy-preview",
        as_str(&dir.join("m-check.png")),
        "--walsy-view",
        "--walsy-size",
        "63",
    ]);
    assert!(!bad.status.success(), "size 63 should fail");
    assert!(output_text(&bad).contains("out of range"), "{:?}", output_text(&bad));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn mm_per_px_flag_scales_spec_measurements() {
    let dir = temp_dir("mm");
    let out = dir.join("slices.png");
    let spec = dir.join("specs.json");
    let result = run(&[
        "--walsy-compose",
        "apple",
        as_str(&out),
        "--walsy-spec",
        as_str(&spec),
        "--walsy-mm-per-px",
        "2.5",
    ]);
    assert!(result.status.success(), "{}", output_text(&result));
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&spec).expect("read spec")).expect("spec json");
    assert_eq!(value["mmPerPx"].as_f64(), Some(2.5));
    let height = value["sliceHeight"].as_f64().expect("sliceHeight");
    let expected = (height * 2.5 * 1000.0).round() / 1000.0;
    assert_eq!(value["sliceHeightMm"].as_f64(), Some(expected));
    assert_eq!(
        value["sliceWidthMm"].as_f64(),
        Some((value["sliceWidth"].as_f64().expect("sliceWidth") * 2.5 * 1000.0).round() / 1000.0)
    );

    // Negative control: the default run records 1.0, so the flag actually reaches output.
    let default_spec = dir.join("default.json");
    let default = run(&[
        "--walsy-compose",
        "apple",
        as_str(&dir.join("default.png")),
        "--walsy-spec",
        as_str(&default_spec),
    ]);
    assert!(default.status.success(), "{}", output_text(&default));
    let default_value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&default_spec).expect("read default spec"))
            .expect("default json");
    assert_eq!(default_value["mmPerPx"].as_f64(), Some(1.0));
    assert_ne!(default_value["sliceHeightMm"], value["sliceHeightMm"]);
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn autorun_flag_writes_slices_check_and_viewer() {
    let dir = temp_dir("autorun");
    let out = dir.join("run");
    let result = run(&["--walsy-compose", "apple", "--walsy-autorun", as_str(&out)]);
    assert!(result.status.success(), "{}", output_text(&result));
    for name in ["slices.png", "check.png", "viewer.html"] {
        let path = out.join(name);
        let len = fs::metadata(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .len();
        assert!(len > 0, "{} is empty", path.display());
    }
    png_size(&out.join("slices.png"));
    png_size(&out.join("check.png"));
    let viewer = fs::read_to_string(out.join("viewer.html")).expect("read viewer");
    assert!(viewer.contains("const EMBEDDED = "), "viewer has no embedded payload");
    fs::remove_dir_all(&dir).expect("cleanup");
}
