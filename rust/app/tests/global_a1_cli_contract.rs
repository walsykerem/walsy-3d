use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
