use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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

const TESTS: [&str; 28] = [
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
    "global_t12_viewer_keys",
    "global_t12_viewer_script_drift",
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

const A6_LINKEDIN: &str = "my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/";
const A6_GITHUB: &str = "github star me → https://github.com/walsykerem/walsy-3d";
const A6_MARKER: &str = "/*__EMBEDDED_STACK__*/null";

fn a6_flag(json: &str, key: &str) -> bool {
    json.contains(&format!("\"{key}\":true"))
}

fn a6_number(json: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\":");
    let rest = json.split_once(&needle)?.1;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn a6_contract(workspace: &Path) -> Result<(), String> {
    for name in ["global_a6_links", "global_a6_payload", "global_a6_gesture"] {
        let path = workspace.join("tests/global").join(format!("{name}.html"));
        let source = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        for pair in [A6_LINKEDIN, A6_GITHUB] {
            if !source.contains(pair) {
                return Err(format!("{name} missing exact pair: {pair}"));
            }
        }
    }
    let template = workspace.join("rust/scripts-rs/src/viewer.html");
    let source = fs::read_to_string(&template)
        .map_err(|e| format!("cannot read {}: {e}", template.display()))?;
    if source.matches(A6_MARKER).count() != 1 {
        return Err("viewer template payload marker count != 1".into());
    }
    Ok(())
}

fn a6_node(workspace: &Path, name: &str) -> Result<String, String> {
    let harness = workspace.join("tests/global").join(format!("{name}.html"));
    let output = Command::new("node")
        .arg(&harness)
        .current_dir(workspace)
        .output()
        .map_err(|e| format!("{name}: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || !a6_flag(&text, "ok") || !a6_flag(&text, "negativeControl") {
        return Err(format!(
            "{name}: exit {}; out={text}",
            output.status.code().unwrap_or(-1)
        ));
    }
    Ok(text)
}

fn a6_chrome_bin() -> Result<PathBuf, String> {
    if let Some(value) = env::var_os("WALSY_CHROME") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }
    [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|candidate| candidate.exists())
    .or_else(|| {
        ["google-chrome", "chromium"]
            .iter()
            .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
            .map(PathBuf::from)
    })
    .ok_or_else(|| "no Chrome binary found: set WALSY_CHROME to Chrome or Chromium".into())
}

fn a6_file_url(path: &Path) -> String {
    // Headless Chrome truncates file URLs at '#'/'?' and misreads '%'; encode so a checkout
    // path with those bytes still loads the harness the gate built.
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut url = String::from("file://");
    for &byte in path.to_string_lossy().as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            url.push(byte as char);
        } else {
            url.push('%');
            url.push(HEX[(byte >> 4) as usize] as char);
            url.push(HEX[(byte & 0xf) as usize] as char);
        }
    }
    url
}

fn a6_chrome(
    workspace: &Path,
    chrome: &Path,
    negative: bool,
    dir: &Path,
) -> Result<String, String> {
    let (harness, profile) = if negative {
        let original = workspace.join("tests/global/global_a6_gesture.html");
        let source = fs::read_to_string(&original)
            .map_err(|e| format!("cannot read {}: {e}", original.display()))?;
        let shipped = a6_file_url(&workspace.join("examples/dancing-dog/dancing-dog.html"));
        let mutated = source
            .replace("const NEGATIVE = false;", "const NEGATIVE = true;")
            .replace(
                "src=\"../../examples/dancing-dog/dancing-dog.html\"",
                &format!("src=\"{shipped}\""),
            );
        let path = dir.join("global_a6_gesture_negative.html");
        fs::write(&path, mutated).map_err(|e| format!("cannot write negative harness: {e}"))?;
        (path, dir.join("negative"))
    } else {
        (
            workspace.join("tests/global/global_a6_gesture.html"),
            dir.join("positive"),
        )
    };
    fs::create_dir_all(&profile)
        .map_err(|e| format!("cannot create {}: {e}", profile.display()))?;
    let output = Command::new(chrome)
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--allow-file-access-from-files",
            "--virtual-time-budget=4000",
            "--window-size=900,700",
            "--dump-dom",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(a6_file_url(&harness))
        .output()
        .map_err(|e| format!("chrome spawn failed: {e}"))?;
    let dom = String::from_utf8_lossy(&output.stdout);
    dom.split_once("<pre id=\"result\">")
        .and_then(|(_, rest)| rest.split_once("</pre>"))
        .map(|(json, _)| json.to_string())
        .ok_or_else(|| {
            format!(
                "gesture harness did not emit result: {}",
                String::from_utf8_lossy(&output.stderr)
            )
        })
}

fn html_harnesses(workspace: &Path) -> Result<(), String> {
    a6_contract(workspace)?;
    let (links, payload) = std::thread::scope(|scope| {
        let links = scope.spawn(|| a6_node(workspace, "global_a6_links"));
        let payload = scope.spawn(|| a6_node(workspace, "global_a6_payload"));
        (
            links
                .join()
                .unwrap_or_else(|_| Err("global_a6_links: harness thread panicked".into())),
            payload
                .join()
                .unwrap_or_else(|_| Err("global_a6_payload: harness thread panicked".into())),
        )
    });
    let links = links?;
    let payload = payload?;
    println!("global_a6_links: PASS {links}");
    println!("global_a6_payload: PASS {payload}");
    let dir = env::temp_dir().join(format!(
        "walsy-a6-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let chrome = a6_chrome_bin()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (positive, negative) = std::thread::scope(|scope| {
        let positive = scope.spawn(|| a6_chrome(workspace, &chrome, false, &dir));
        let negative = scope.spawn(|| a6_chrome(workspace, &chrome, true, &dir));
        (
            positive
                .join()
                .unwrap_or_else(|_| Err("gesture positive: harness thread panicked".into())),
            negative
                .join()
                .unwrap_or_else(|_| Err("gesture negative: harness thread panicked".into())),
        )
    });
    let positive = positive?;
    for key in [
        "loaded",
        "linked",
        "drag_ok",
        "sun_ok",
        "key_ok",
        "zoom_changed",
        "clamp_ok",
    ] {
        if !a6_flag(&positive, key) {
            return Err(format!("gesture positive {key} false: {positive}"));
        }
    }
    if a6_flag(&positive, "negative")
        || a6_number(&positive, "max_drift_px").unwrap_or(f64::INFINITY) > 1.0
    {
        return Err(format!("gesture positive failed: {positive}"));
    }
    let negative = negative?;
    if a6_flag(&negative, "ok") || !a6_flag(&negative, "negative") {
        return Err(format!("gesture negative control failed: {negative}"));
    }
    let drift = a6_number(&negative, "max_drift_px").unwrap_or(0.0);
    if drift <= 1.0 {
        return Err(format!("gesture negative control did not drift: {drift}px"));
    }
    let _ = fs::remove_dir_all(&dir);
    println!("global_a6_gesture: PASS {positive}");
    println!("global_a6: negative control PASS (links/payload built in; gesture NEGATIVE=true -> ok=false, drift {drift}px)");
    Ok(())
}

fn gates(workspace: &Path, target: &Path) -> Result<(), String> {
    let mut command = Command::new("cargo");
    command
        .args(["test", "--offline", "-q", "--manifest-path"])
        .arg(workspace.join("rust/app/Cargo.toml"));
    for test in TESTS {
        command.arg("--test").arg(test);
    }
    command
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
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
    command
        .arg("check")
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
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
        if let Some(value) = &dir {
            if value.is_empty() || value.starts_with("--") {
                return Err(format!("invalid --walsy-autorun value: {value}"));
            }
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
    println!(
        "report -> {}",
        Path::new(&dir).join("autopipeline-report.md").display()
    );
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
        assert_eq!(TESTS.len(), 28);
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
        let flag_as_value = vec![
            "pear".to_owned(),
            "--walsy-autorun".to_owned(),
            "--walsy-gates".to_owned(),
        ];
        assert_eq!(
            pipeline_args(&flag_as_value).unwrap_err(),
            "invalid --walsy-autorun value: --walsy-gates"
        );
        let empty = vec!["pear".to_owned(), "--walsy-autorun=".to_owned()];
        assert_eq!(
            pipeline_args(&empty).unwrap_err(),
            "invalid --walsy-autorun value: "
        );
    }

    #[test]
    fn a6_result_flags_and_drift_readout() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        a6_contract(&root).expect("a6 contract");
        let positive = r#"{"ok":true,"negative":false,"max_drift_px":0.024605,"clamp_ok":true}"#;
        let negative = r#"{"ok":false,"negative":true,"max_drift_px":20.024605}"#;
        assert!(a6_flag(positive, "ok"));
        assert!(!a6_flag(positive, "negative"));
        assert!(!a6_flag(negative, "ok"));
        assert!(a6_flag(negative, "negative"));
        assert!(a6_number(positive, "max_drift_px").unwrap() <= 1.0);
        assert!(a6_number(negative, "max_drift_px").unwrap() > 1.0);
    }

    #[test]
    fn a6_file_url_percent_encodes_reserved_bytes() {
        assert_eq!(
            a6_file_url(Path::new("/tmp/gate#pct%test/a b.html")),
            "file:///tmp/gate%23pct%25test/a%20b.html"
        );
    }
}
