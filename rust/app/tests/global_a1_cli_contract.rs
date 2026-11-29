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
    assert!(!text.contains("--walsy-nope"), "bogus flag advertised in help");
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
