use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_walsy-cli"))
}

#[test]
fn the_binary_prints_its_flag_reference() {
    // The real binary runs here: a flag that only exists in the source cannot pass.
    let out = cli().arg("--walsy-flags").output().expect("run walsy-cli");
    assert!(out.status.success(), "exit {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    for flag in [
        "--walsy-flags",
        "--walsy-gates",
        "--walsy-verify",
        "--walsy-pipeline",
        "--walsy-shape-spec",
        "--walsy-inspect",
    ] {
        assert!(text.contains(flag), "missing {flag} in the printed reference");
    }
}

#[test]
fn inspect_takes_exactly_one_path() {
    // The app refuses inspect beside other work; the CLI must not drop the extra
    // tokens and quietly read the first one.
    let out = cli()
        .args(["--walsy-inspect", "a.png", "b.png"])
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("usage: --walsy-inspect <strip.png>"), "stderr was {text:?}");
}

#[test]
fn an_unknown_mode_fails_loudly() {
    let out = cli().arg("--walsy-nope").output().expect("run walsy-cli");
    assert!(!out.status.success(), "an unknown mode must not exit 0");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("unknown mode: --walsy-nope"),
        "stderr was {text:?}"
    );
}

#[test]
fn verify_mode_reaches_the_helper_and_rejects_a_wrong_one() {
    // A bogus helper fails before any build, so the verify mode is proven to run
    // without paying for a cold cargo target.
    let out = cli()
        .arg("--walsy-verify")
        .env("WALSY_LINT", "/nonexistent/lint-skill")
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success(), "a wrong helper path must fail");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("WALSY_LINT is set but is not a file"),
        "stderr was {text:?}"
    );
}

#[test]
fn gates_mode_dispatches_and_reports_a_broken_workspace() {
    // An empty root has no cargo manifests, so gates reaches its first step and
    // reports the failure instead of printing help and calling it a success.
    let dir: PathBuf = std::env::temp_dir().join(format!("walsy-cli-gates-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp root");
    let out = cli()
        .arg("--walsy-gates")
        .env("WALSY_ROOT", &dir)
        .output()
        .expect("run walsy-cli");
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "an empty workspace must fail the gates");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("global app tests"),
        "stderr was {text:?}"
    );
}
