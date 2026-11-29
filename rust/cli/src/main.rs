use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

const HELP: &str = "walsy-cli: one entry point for the walsy gate chain

  walsy-cli                                  this reference
  walsy-cli --walsy-flags                    flag and gate reference
  walsy-cli --walsy-gates                    global tests + lint check
  walsy-cli --walsy-verify                   lint verify on a pinned, warm target
  walsy-cli --walsy-pipeline <preset> --walsy-autorun <dir>
                                             carve + render + negative control + report

Every long flag uses the --walsy- prefix. Global tests run before check/verify.
The pipeline report lands in <dir>/autopipeline-report.md.
";

const TESTS: [&str; 26] = [
    "global_a1_cli_contract",
    "global_a1_pipeline_index",
    "global_a1_global_html",
    "global_a1_skill_gate",
    "global_a1_autopipeline_gates",
    "global_a2_front_back_mirror",
    "global_a2_side_nose",
    "global_a2_slices_max",
    "global_a2_slices_one",
    "global_a2_slices_zero",
    "global_t01_payload_contract",
    "global_t02_slice_contract",
    "global_t03_dog_parity",
    "global_t04_turntable",
    "global_t05_zoom_anchor",
    "global_t06_slide_scan",
    "global_t07_projection",
    "global_t08_html_links",
    "global_t10_gate_chain",
    "global_t_apple_sheet",
    "global_t_grape",
    "global_t_pear",
    "global_f01_slide_scan_regression",
    "global_f02_zoom_anchor_regression",
    "global_f03_projection_regression",
    "global_f04_html_links_regression",
];

fn root() -> PathBuf {
    if let Some(value) = env::var_os("WALSY_ROOT") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    option_env!("CARGO_MANIFEST_DIR")
        .map(Path::new)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("crate lives under the workspace")
        .to_path_buf()
}

fn helper(workspace: &Path, key: &str, shipped: &str, source: &str) -> Result<PathBuf, String> {
    if let Some(value) = env::var_os(key) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
    }
    for relative in [source, shipped] {
        let path = workspace.join(relative);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!("missing helper {key}: {source}"))
}

fn target_dir(workspace: &Path) -> PathBuf {
    if let Some(value) = env::var_os("CARGO_TARGET_DIR") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    workspace.join("env/walsy-cli-target")
}

fn run(label: &str, mut command: Command) -> Result<u128, String> {
    let started = Instant::now();
    let output = command.output().map_err(|e| format!("{label}: {e}"))?;
    let elapsed = started.elapsed().as_micros();
    if !output.status.success() {
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        let tail = |text: &str| text.lines().rev().take(4).collect::<Vec<_>>().join(" | ");
        return Err(format!(
            "{label}: exit {}; out={} err={}",
            output.status.code().unwrap_or(-1),
            tail(&out),
            tail(&err)
        ));
    }
    println!("{label}: PASS {elapsed} µs");
    Ok(elapsed)
}

fn gates(workspace: &Path, target: &Path) -> Result<(), String> {
    let mut command = Command::new("cargo");
    command
        .args(["test", "--offline", "-q", "--manifest-path"])
        .arg(workspace.join("rust/app/Cargo.toml"));
    for test in TESTS {
        command.arg("--test").arg(test);
    }
    command.env("CARGO_TARGET_DIR", target).current_dir(workspace);
    run("global app tests", command)?;

    for (manifest, test) in [
        ("rust/mcp/Cargo.toml", "global_t11_mcp_protocol"),
        ("rust/lint-skill/Cargo.toml", "global_t09_lint_negative"),
    ] {
        let mut command = Command::new("cargo");
        command
            .args(["test", "--offline", "-q", "--manifest-path"])
            .arg(workspace.join(manifest))
            .args(["--test", test])
            .env("CARGO_TARGET_DIR", target)
            .current_dir(workspace);
        run("global test", command)?;
    }

    html_harnesses(workspace)?;

    let lint = helper(
        workspace,
        "WALSY_LINT",
        "env/skill-builds/lint-skill/target/release/lint-skill",
        "rust/lint-skill/target/release/lint-skill",
    )?;
    let mut command = Command::new(lint);
    command.arg("check").current_dir(workspace);
    run("lint check", command)?;
    Ok(())
}

fn verify(workspace: &Path, target: &Path) -> Result<(), String> {
    let lint = helper(
        workspace,
        "WALSY_LINT",
        "env/skill-builds/lint-skill/target/release/lint-skill",
        "rust/lint-skill/target/release/lint-skill",
    )?;
    let mut command = Command::new(lint);
    command
        .arg("verify")
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
    run("lint verify", command)?;
    Ok(())
}

fn pipeline_args(rest: &[String]) -> Result<(String, String), String> {
    let preset = rest
        .first()
        .filter(|value| !value.starts_with("--"))
        .ok_or("usage: --walsy-pipeline <preset> --walsy-autorun <dir>")?
        .clone();
    let mut dir = None;
    let mut at = 1;
    while at < rest.len() {
        if rest[at] == "--walsy-autorun" {
            dir = rest.get(at + 1).cloned();
            at += 2;
        } else if let Some(value) = rest[at].strip_prefix("--walsy-autorun=") {
            dir = Some(value.to_owned());
            at += 1;
        } else {
            return Err(format!("unknown flag: {}", rest[at]));
        }
    }
    let dir = dir.ok_or("--walsy-autorun <dir> required")?;
    Ok((preset, dir))
}

fn pipeline(workspace: &Path, target: &Path, rest: &[String]) -> Result<(), String> {
    let (preset, dir) = pipeline_args(rest)?;
    let app = helper(
        workspace,
        "WALSY_CLI",
        "env/skill-builds/app/target/release/views_to_slices",
        "rust/app/target/release/views_to_slices",
    )?;
    let mut command = Command::new(app);
    command
        .args(["--walsy-autopipeline", &preset, "--walsy-autorun", &dir])
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
    run("autopipeline", command)?;
    println!("report -> {}", Path::new(&dir).join("autopipeline-report.md").display());
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let workspace = root();
    let target = target_dir(&workspace);
    let mode = argv.first().map(String::as_str).unwrap_or("--walsy-flags");
    let result = match mode {
        "--walsy-flags" => {
            print!("{HELP}");
            Ok(())
        }
        "--walsy-gates" => gates(&workspace, &target),
        "--walsy-verify" => verify(&workspace, &target),
        "--walsy-pipeline" => pipeline(&workspace, &target, &argv[1..]),
        other => Err(format!("unknown mode: {other}; try --walsy-flags")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("walsy-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_lists_every_mode() {
        for mode in [
            "--walsy-flags",
            "--walsy-gates",
            "--walsy-verify",
            "--walsy-pipeline",
            "--walsy-autorun",
        ] {
            assert!(HELP.contains(mode), "missing {mode}");
        }
        assert!(HELP.contains("--walsy-"));
    }

    #[test]
    fn global_test_list_is_unique_sixteen() {
        assert_eq!(TESTS.len(), 26);
        let mut seen = std::collections::BTreeSet::new();
        for test in TESTS {
            assert!(test.starts_with("global_"), "bad name {test}");
            assert!(seen.insert(test), "duplicate {test}");
        }
    }

    #[test]
    fn pipeline_args_require_autorun() {
        let args = vec!["grape".to_owned()];
        assert_eq!(
            pipeline_args(&args).unwrap_err(),
            "--walsy-autorun <dir> required"
        );
        let args = vec!["--walsy-gates".to_owned()];
        assert!(pipeline_args(&args).is_err());
    }

    #[test]
    fn pipeline_args_accept_split_and_inline_forms() {
        let split = vec![
            "koltuk".to_owned(),
            "--walsy-autorun".to_owned(),
            "out/a".to_owned(),
        ];
        assert_eq!(
            pipeline_args(&split).unwrap(),
            ("koltuk".to_owned(), "out/a".to_owned())
        );
        let inline = vec!["pear".to_owned(), "--walsy-autorun=out/b".to_owned()];
        assert_eq!(
            pipeline_args(&inline).unwrap(),
            ("pear".to_owned(), "out/b".to_owned())
        );
        let bad = vec!["pear".to_owned(), "--other".to_owned()];
        assert_eq!(pipeline_args(&bad).unwrap_err(), "unknown flag: --other");
    }
}
orkspace, &target),
        "--walsy-verify" => verify(&workspace, &target),
        "--walsy-pipeline" => pipeline(&workspace, &target, &argv[1..]),
        other => Err(format!("unknown mode: {other}; try --walsy-flags")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("walsy-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_lists_every_mode() {
        for mode in [
            "--walsy-flags",
            "--walsy-gates",
            "--walsy-verify",
            "--walsy-pipeline",
            "--walsy-autorun",
        ] {
            assert!(HELP.contains(mode), "missing {mode}");
        }
        assert!(HELP.contains("--walsy-"));
    }

    #[test]
    fn global_test_list_is_unique_sixteen() {
        assert_eq!(TESTS.len(), 26);
        let mut seen = std::collections::BTreeSet::new();
        for test in TESTS {
            assert!(test.starts_with("global_"), "bad name {test}");
            assert!(seen.insert(test), "duplicate {test}");
        }
    }

    #[test]
    fn pipeline_args_require_autorun() {
        let args = vec!["grape".to_owned()];
        assert_eq!(
            pipeline_args(&args).unwrap_err(),
            "--walsy-autorun <dir> required"
        );
        let args = vec!["--walsy-gates".to_owned()];
        assert!(pipeline_args(&args).is_err());
    }

    #[test]
    fn pipeline_args_accept_split_and_inline_forms() {
        let split = vec![
            "koltuk".to_owned(),
            "--walsy-autorun".to_owned(),
            "out/a".to_owned(),
        ];
        assert_eq!(
            pipeline_args(&split).unwrap(),
            ("koltuk".to_owned(), "out/a".to_owned())
        );
        let inline = vec!["pear".to_owned(), "--walsy-autorun=out/b".to_owned()];
        assert_eq!(
            pipeline_args(&inline).unwrap(),
            ("pear".to_owned(), "out/b".to_owned())
        );
        let bad = vec!["pear".to_owned(), "--other".to_owned()];
        assert_eq!(pipeline_args(&bad).unwrap_err(), "unknown flag: --other");
    }
}
