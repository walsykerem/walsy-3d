use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
        "--list-presets",
        "--walsy-gates",
        "--walsy-verify",
        "--walsy-pipeline",
        "--walsy-shape-spec",
        "--walsy-inspect",
        "--walsy-mesh",
    ] {
        assert!(text.contains(flag), "missing {flag} in the printed reference");
    }
}

#[test]
fn argless_modes_reject_trailing_tokens() {
    // These modes print a reference or run a fixed chain; an extra token used
    // to be dropped silently, turning a typo into an apparent success.
    for flag in [
        "--walsy-flags",
        "--walsy-shape-spec",
        "--walsy-gbnf",
        "--walsy-gates",
        "--walsy-verify",
    ] {
        let out = cli()
            .args([flag, "garbage"])
            .output()
            .expect("run walsy-cli");
        assert_eq!(out.status.code(), Some(2), "{flag} exit {:?}", out.status);
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(
            text.contains("unexpected argument: garbage"),
            "{flag} stderr was {text:?}"
        );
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
    assert!(text.contains("usage: --walsy-inspect <png|mesh>"), "stderr was {text:?}");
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

#[test]
fn pipeline_mode_needs_a_preset_and_an_autorun_dir() {
    // Argument checking runs before any helper lookup, so a bare pipeline call
    // must name the missing --walsy-autorun instead of reaching for a binary.
    let out = cli()
        .args(["--walsy-pipeline", "koltuk"])
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success(), "a pipeline without a dir must fail");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("--walsy-autorun <dir> required"),
        "stderr was {text:?}"
    );

    // A flag where the value belongs is a mistake, not a directory name.
    let out = cli()
        .args(["--walsy-pipeline", "koltuk", "--walsy-autorun", "--walsy-gates"])
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("invalid --walsy-autorun value: --walsy-gates"),
        "stderr was {text:?}"
    );

    // With both arguments present dispatch reaches the app helper; a selected
    // but missing one is rejected loudly rather than silently skipped.
    let out = cli()
        .args(["--walsy-pipeline", "koltuk", "--walsy-autorun=out/a"])
        .env("WALSY_CLI", "/nonexistent/views_to_slices")
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("WALSY_CLI is set but is not a file"),
        "stderr was {text:?}"
    );
}

#[test]
fn shape_spec_mode_prints_the_embedded_grammar() {
    // Both spellings are one mode. The text is printed by the binary, so a
    // grammar that only exists on disk cannot pass.
    let spellings = ["--walsy-shape-spec", "--walsy-gbnf"];
    let mut printed = Vec::new();
    for flag in spellings {
        let out = cli().arg(flag).output().expect("run walsy-cli");
        assert!(out.status.success(), "{flag} exit {:?}", out.status);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(!text.trim().is_empty(), "{flag} printed nothing");
        printed.push(text);
    }
    assert_eq!(printed[0], printed[1], "both spellings print one grammar");
    // The grammar teaches the real app flag, so a rename shows up here.
    assert!(
        printed[0].contains("--walsy-shape"),
        "grammar does not mention --walsy-shape"
    );
}

#[test]
fn the_app_option_table_still_has_the_shape_and_spec_flags() {
    // The CLI forwards to the app; the shape spec flow is only real when the
    // app table carries the same flag names the grammar teaches.
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/src/units/scripts.rs"),
    )
    .expect("app option table");
    assert!(source.contains("(\"--walsy-shape\""), "app lost --walsy-shape");
    assert!(source.contains("(\"--walsy-spec\""), "app lost --walsy-spec");
}

#[test]
fn inspect_forwards_the_resolved_path_and_prints_the_json() {
    // A stand-in helper proves the forwarded argv and stdout without a decode.
    let dir = std::env::temp_dir().join(format!("walsy-cli-inspect-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    // The CLI resolves against its cwd, which the OS reports through any symlink.
    let dir = fs::canonicalize(&dir).expect("canonical temp dir");
    let helper = dir.join("views_to_slices");
    fs::write(&helper, "#!/bin/sh\nprintf 'ARGV:%s\\n' \"$*\"\n").expect("helper");
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).expect("exec bit");
    let out = cli()
        .args(["--walsy-inspect", "strip.png"])
        .env("WALSY_CLI", &helper)
        .current_dir(&dir)
        .output()
        .expect("run walsy-cli");
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "exit {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    let expected = format!("ARGV:--walsy-inspect {}", dir.join("strip.png").display());
    assert!(text.contains(&expected), "stdout was {text:?}");
}

#[test]
fn mesh_forwards_the_json_spec_to_the_app() {
    // The mesh mode is a thin bridge; a stand-in helper proves the exact argv.
    let dir = std::env::temp_dir().join(format!("walsy-cli-mesh-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let helper = dir.join("views_to_slices");
    fs::write(&helper, "#!/bin/sh\nprintf 'ARGV:%s\\n' \"$*\"\n").expect("helper");
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).expect("exec bit");
    let out = cli()
        .args(["--walsy-mesh", "{\"op\":\"box\"}"])
        .env("WALSY_CLI", &helper)
        .output()
        .expect("run walsy-cli");
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "exit {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("ARGV:--walsy-mesh {\"op\":\"box\"}"),
        "stdout was {text:?}"
    );
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("walsy-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    // The OS reports the canonical path; macOS /var is a symlink to /private/var.
    fs::canonicalize(&dir).expect("canonical temp dir")
}

fn stub(dir: &Path, script: &str) -> PathBuf {
    let helper = dir.join("views_to_slices");
    fs::write(&helper, script).expect("helper");
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).expect("exec bit");
    helper
}

#[test]
fn mesh_forwards_stdin_when_spec_is_dash() {
    let dir = scratch("mesh-stdin");
    let helper = stub(&dir, "#!/bin/sh\ncat\n");
    let mut child = cli()
        .args(["--walsy-mesh", "-"])
        .env("WALSY_CLI", &helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn walsy-cli");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(br#"{"op":"box"}"#)
        .expect("write spec");
    let out = child.wait_with_output().expect("wait walsy-cli");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "exit {:?}; stderr {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), r#"{"op":"box"}"#);
}

#[test]
fn pipeline_resolves_relative_dir_against_caller_cwd() {
    let workspace = scratch("pipeline-workspace");
    let caller = workspace.join("caller");
    fs::create_dir_all(&caller).expect("caller cwd");
    let helper = stub(&workspace, "#!/bin/sh\nprintf 'ARGV:%s\\n' \"$*\"\n");
    let out = cli()
        .args(["--walsy-pipeline", "koltuk", "--walsy-autorun", "run"])
        .env("WALSY_CLI", &helper)
        .env("WALSY_ROOT", &workspace)
        .current_dir(&caller)
        .output()
        .expect("run walsy-cli");
    let _ = fs::remove_dir_all(&workspace);
    assert!(
        out.status.success(),
        "exit {:?}; stderr {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains(&format!(
            "report -> {}",
            caller.join("run").join("autopipeline-report.md").display()
        )),
        "stdout was {text:?}"
    );
}

#[test]
fn equals_forms_reach_the_helper() {
    let dir = scratch("equals");
    let helper = stub(&dir, "#!/bin/sh\nprintf 'ARGV:%s\\n' \"$*\"\n");
    let inspect = cli()
        .arg("--walsy-inspect=strip.png")
        .env("WALSY_CLI", &helper)
        .current_dir(&dir)
        .output()
        .expect("run inspect");
    assert!(inspect.status.success(), "exit {:?}", inspect.status);
    let text = String::from_utf8_lossy(&inspect.stdout);
    assert!(
        text.contains(&format!("ARGV:--walsy-inspect {}", dir.join("strip.png").display())),
        "stdout was {text:?}"
    );
    let mesh = cli()
        .arg(r#"--walsy-mesh={"op":"box"}"#)
        .env("WALSY_CLI", &helper)
        .output()
        .expect("run mesh");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        mesh.status.success(),
        "exit {:?}; stderr {}",
        mesh.status,
        String::from_utf8_lossy(&mesh.stderr)
    );
    let text = String::from_utf8_lossy(&mesh.stdout);
    assert!(
        text.contains(r#"ARGV:--walsy-mesh {"op":"box"}"#),
        "stdout was {text:?}"
    );
}

#[test]
fn invalid_utf8_argument_does_not_panic() {
    let out = cli()
        .arg(OsString::from_vec(vec![0xff]))
        .output()
        .expect("run walsy-cli");
    assert_ne!(out.status.code(), Some(101), "the CLI must not panic");
    assert!(!out.status.success(), "a bad mode must not exit 0");
}

#[test]
fn mesh_requires_a_spec_before_resolving_the_helper() {
    let out = cli()
        .arg("--walsy-mesh")
        .env("WALSY_CLI", "/nonexistent/helper")
        .output()
        .expect("run walsy-cli");
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("usage: --walsy-mesh <json|->"), "stderr was {text:?}");
    assert!(!text.contains("WALSY_CLI is set"), "stderr was {text:?}");
}

#[test]
fn list_presets_prints_the_single_source_in_order() {
    let out = cli().arg("--list-presets").output().expect("run walsy-cli");
    assert!(out.status.success(), "exit {:?}", out.status);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{}\n", scripts_rs::compose::PRESETS.join("\n"))
    );
    assert!(out.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    for name in ["canta", "fener", "kule"] {
        assert!(
            !String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|line| line == name),
            "retired preset still discoverable: {name}"
        );
    }
}

#[test]
fn coldstart_is_an_alias_of_the_canonical_pipeline_flag() {
    for hd in [false, true] {
        let mut canonical = cli();
        canonical
            .args(["--walsy-pipeline", "koltuk", "--walsy-autorun", "out/a"])
            .env("WALSY_CLI", "/nonexistent/views_to_slices");
        let mut alias = cli();
        alias
            .args(["--walsy-coldstart", "koltuk", "--walsy-autorun", "out/a"])
            .env("WALSY_CLI", "/nonexistent/views_to_slices");
        if hd {
            canonical.arg("--walsy-hd");
            alias.arg("--walsy-hd");
        }
        let a = canonical.output().expect("run canonical pipeline");
        let b = alias.output().expect("run alias pipeline");
        assert!(!a.status.success(), "canonical pipeline must reach the helper");
        assert_eq!(a.status.code(), b.status.code(), "alias exit differs");
        assert_eq!(
            String::from_utf8_lossy(&a.stdout),
            String::from_utf8_lossy(&b.stdout),
            "alias stdout differs"
        );
        assert_eq!(
            String::from_utf8_lossy(&a.stderr),
            String::from_utf8_lossy(&b.stderr),
            "alias stderr differs"
        );
        assert!(
            String::from_utf8_lossy(&a.stderr).contains("WALSY_CLI is set but is not a file"),
            "pipeline did not reach dispatch: {}",
            String::from_utf8_lossy(&a.stderr)
        );
    }
}
