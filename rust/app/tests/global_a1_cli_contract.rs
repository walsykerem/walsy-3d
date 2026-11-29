use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_views_to_slices"))
        .args(args)
        .output()
        .expect("spawn views_to_slices")
}

fn assert_fails(args: &[&str], needle: &str) {
    let out = run(args);
    assert!(!out.status.success(), "expected failure: {args:?}");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains(needle), "missing {needle:?} in {text:?}");
}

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
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--walsy-autopipeline"));
    assert!(text.contains("usage: views_to_slices"));
    assert_fails(&["--walsy-nope"], "unrecognized arguments");
}
