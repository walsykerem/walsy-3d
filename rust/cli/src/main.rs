use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HELP: &str = "walsy-cli: one entry point for the walsy gate chain

  walsy-cli                                  this reference
  walsy-cli --version | -V | version         print walsy-cli and crate version
  walsy-cli --list-presets                   print preset names, one per line
  walsy-cli --walsy-flags                    flag and gate reference
  walsy-cli --walsy-shape-spec               sheet-spec grammar (references/walsy_shape.gbnf)
  walsy-cli --walsy-gbnf                     the same grammar, raw and unabridged
  walsy-cli --walsy-gates                    global tests + unit suites + lint check
  walsy-cli --walsy-verify                   lint verify on a pinned, warm target
  walsy-cli --walsy-inspect <png|mesh>       read a strip or mesh back as one JSON line
  walsy-cli --walsy-mesh <json|->            evaluate one mesh spec (stdin with -)
  walsy-cli --walsy-pipeline <preset> --walsy-autorun <dir>
  walsy-cli --walsy-coldstart <preset> --walsy-autorun <dir>
                                             carve + render + negative control + report
  walsy-cli --walsy-coldstart <preset> --walsy-hd --walsy-autorun <dir>
                                             same, both angle PNGs at 1440x1080

Gate flags use the --walsy- prefix; --list-presets prints the preset names.
--walsy-gates runs the app tests
alongside the smaller suites, so lint check may finish first; an app failure
still fails the gate. --walsy-verify runs lint verify only, no tests.
The pipeline report lands in <dir>/autopipeline-report.md.
";

/// The sheet-spec grammar ships inside the binary, so a reader can print it
/// without a checkout and the shipped tree needs no path lookup.
const SHAPE_GRAMMAR: &str = include_str!("../../../references/walsy_shape.gbnf");

const TESTS: [&str; 27] = [
    "global_t_presets",
    "global",
    "global_a2_front_back_mirror",
    "global_a2_slices_zero",
    "global_a3_mesh_bridge",
    "global_a1_skill_gate",
    "global_a1_pipeline_index",
    "global_a2_frames_strict_inspect",
    "global_t03_dog_parity",
    "global_t10_gate_chain",
    "global_a2_shape_spec",
    "global_a1_autopipeline_gates",
    "global_t12_viewer_keys",
    "global_a1_global_html",
    "global_a2_slices_max",
    "global_t06_slide_scan",
    "global_t04_turntable",
    "global_t07_projection",
    "global_t01_payload_contract",
    "global_t08_html_links",
    "global_t12_viewer_script_drift",
    "global_t05_zoom_anchor",
    "global_a2_side_nose",
    "global_a2_shape_stdin_verdict",
    "global_t02_slice_contract",
    "global_a2_slices_one",
    "global_a1_cli_contract",
];

fn root() -> PathBuf {
    if let Some(value) = env::var_os("WALSY_ROOT") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    if let Some(root) = exe_skill_root() {
        return root;
    }
    option_env!("CARGO_MANIFEST_DIR")
        .map(Path::new)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("crate lives under the workspace")
        .to_path_buf()
}

/// The installed layout keeps SKILL.md beside the shipped `bin/` directory.
fn exe_skill_root() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let start = exe.parent()?;
    start
        .ancestors()
        .find(|dir| dir.join("SKILL.md").is_file())
        .map(Path::to_path_buf)
}

/// A shipped tree keeps its helpers in the same `bin/` as the running binary.
/// The exec bit is the only cheap proof of "this is a program", and it is what
/// keeps a stray file dropped into `bin/` from being run as the gate.
fn sibling_helper(exe: &Path, shipped: &str) -> Option<PathBuf> {
    let path = exe.parent()?.join(Path::new(shipped).file_name()?);
    let ok = fs::metadata(&path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    ok.then_some(path)
}

fn helper(workspace: &Path, key: &str, shipped: &str, source: &str) -> Result<PathBuf, String> {
    if let Some(value) = env::var_os(key) {
        // A set-but-wrong path must fail loudly; falling back to the build tree
        // would run a binary the operator never selected.
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("{key} is set but is not a file: {}", path.display()));
    }
    // Shipped tree first: a binary installed next to this one is the matching
    // helper; only fall back to a checkout's build tree when no sibling exists.
    if let Some(path) = env::current_exe()
        .ok()
        .and_then(|exe| sibling_helper(&exe, shipped))
    {
        return Ok(path);
    }
    for relative in [source, shipped] {
        let path = workspace.join(relative);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!("missing helper {key}: {source}"))
}

fn target_dir(workspace: &Path) -> Result<PathBuf, String> {
    if let Some(value) = env::var_os("CARGO_TARGET_DIR") {
        if !value.is_empty() {
            let path = PathBuf::from(value);
            // Child cargo commands run from the workspace, so a relative value
            // must be resolved there before the checks see it.
            let path = if path.is_absolute() { path } else { workspace.join(path) };
            safe_target_dir(&path, workspace)?;
            return Ok(path);
        }
    }
    Ok(workspace.join("env/walsy-cli-target"))
}

/// Reject traversal segments and any symlink beneath the workspace so a
/// `CARGO_TARGET_DIR` cannot escape the intended build tree. Absolute target
/// directories chosen by the operator are outside that tree by definition.
fn safe_target_dir(path: &Path, workspace: &Path) -> Result<(), String> {
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                return Err(format!(
                    "CARGO_TARGET_DIR must not contain '..': {}",
                    path.display()
                ));
            }
            std::path::Component::Normal(name) if name.is_empty() => {
                return Err(format!("CARGO_TARGET_DIR has an empty component: {}", path.display()));
            }
            _ => {}
        }
    }
    let Ok(rest) = path.strip_prefix(workspace) else {
        return Ok(());
    };
    for ancestor in rest.ancestors().filter(|part| !part.as_os_str().is_empty()) {
        let component = workspace.join(ancestor);
        if fs::symlink_metadata(&component).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(format!(
                "CARGO_TARGET_DIR must not use a symlink component: {} (at {})",
                path.display(),
                component.display()
            ));
        }
    }
    Ok(())
}

fn run(label: &str, command: Command) -> Result<u128, String> {
    let started = Instant::now();
    let limit = step_timeout();
    let (status, out, err) = bounded(command, limit, Stdio::null()).map_err(|e| format!("{label}: {e}"))?;
    let elapsed = started.elapsed().as_micros();
    if !status.success() {
        let tail = |text: &str| text.lines().rev().take(4).collect::<Vec<_>>().join(" | ");
        return Err(format!(
            "{label}: exit {}; out={} err={}",
            status.code().unwrap_or(-1),
            tail(&out),
            tail(&err)
        ));
    }
    println!("{label}: PASS {elapsed} µs");
    Ok(elapsed)
}

/// One step may build a cold crate, so the default leaves room for that; the point is
/// that a wedged child cannot hold the gate open forever.
fn step_timeout() -> Duration {
    const MIN_MS: u64 = 1_000;
    const MAX_MS: u64 = 3_600_000;
    let raw = env::var("WALSY_STEP_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1_800_000);
    Duration::from_millis(raw.clamp(MIN_MS, MAX_MS))
}

/// Spawn and reap under a deadline. Pipes are drained by threads so a child that
/// writes more than the 64 KiB buffer cannot stall into a bogus timeout, and a
/// grandchild that keeps the pipe open only costs a short grace on teardown.
fn bounded(
    mut command: Command,
    limit: Duration,
    stdin: Stdio,
) -> Result<(ExitStatus, String, String), String> {
    // Gate helpers pin stdin to null so a stray read cannot block on the TTY;
    // mesh inherits it because its documented `-` mode reads a JSON spec.
    // Own process group so the deadline kill reaches cargo->rustc and
    // Chrome->renderer grandchildren holding the pipes.
    command.stdin(stdin).process_group(0);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (out_tx, out_rx) = mpsc::channel();
    let stdout = child.stdout.take().expect("stdout piped");
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::BufReader::new(stdout).read_to_end(&mut buf);
        let _ = out_tx.send(String::from_utf8_lossy(&buf).into_owned());
    });
    let (err_tx, err_rx) = mpsc::channel();
    let stderr = child.stderr.take().expect("stderr piped");
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::BufReader::new(stderr).read_to_end(&mut buf);
        let _ = err_tx.send(String::from_utf8_lossy(&buf).into_owned());
    });
    let deadline = Instant::now() + limit;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                timed_out = true;
                kill_tree(&mut child);
                break child.wait().map_err(|e| format!("wait failed: {e}"))?;
            }
            Err(e) => {
                kill_tree(&mut child);
                let _ = child.wait();
                return Err(format!("wait failed: {e}"));
            }
        }
    };
    let grace = Duration::from_secs(2);
    let out = out_rx.recv_timeout(grace).unwrap_or_default();
    let err = err_rx.recv_timeout(grace).unwrap_or_default();
    if timed_out {
        return Err(format!(
            "timed out after {}ms; killed\nstdout:\n{out}\nstderr:\n{err}",
            limit.as_millis()
        ));
    }
    Ok((status, out, err))
}

/// Kill the child's whole process group; `Child::kill` alone leaves the grandchildren
/// (rustc, Chrome renderers) alive and holding the drain pipes.
fn kill_tree(child: &mut std::process::Child) {
    // SAFETY: plain kill(2) on a pid we spawned; the group id is that pid.
    unsafe { kill(-(child.id() as i32), 9) };
    let _ = child.kill();
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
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
    for name in ["global_a6_gesture"] {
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
    let mut command = Command::new(chrome);
    command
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
        .arg(a6_file_url(&harness));
    // Nothing may hang the gate: a stalled renderer is killed at Chrome's limit.
    let (_, dom, err) =
        bounded(command, CHROME_LIMIT, Stdio::null()).map_err(|e| format!("chrome spawn failed: {e}"))?;
    dom.split_once("<pre id=\"result\">")
        .and_then(|(_, rest)| rest.split_once("</pre>"))
        .map(|(json, _)| json.to_string())
        .ok_or_else(|| format!("gesture harness did not emit result: {err}"))
}

/// A headless Chrome run gets its own, much shorter budget than a build step.
const CHROME_LIMIT: Duration = Duration::from_secs(60);

fn html_harnesses(workspace: &Path) -> Result<String, String> {
    a6_contract(workspace)?;
    let dir = TempDir(env::temp_dir().join(format!(
        "walsy-a6-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )));
    let chrome = a6_chrome_bin()?;
    fs::create_dir_all(&dir.0)
        .map_err(|e| format!("cannot create {}: {e}", dir.0.display()))?;
    let (positive, negative) = std::thread::scope(|scope| {
        let positive = scope.spawn(|| a6_chrome(workspace, &chrome, false, &dir.0));
        let negative = scope.spawn(|| a6_chrome(workspace, &chrome, true, &dir.0));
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
    println!("global_a6_gesture: PASS {positive}");
    println!("global_a6: negative control PASS (gesture NEGATIVE=true -> ok=false, drift {drift}px)");
    Ok(format!("gesture NEGATIVE=true -> ok=false, drift {drift}px"))
}

/// Removes its directory on drop, so a failing harness cannot leak the copy and the
/// two Chrome profiles inside it.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Build every app test binary once, then run the executables directly in four
/// parallel groups. Concurrent `cargo test` arms sharing one target dir each
/// re-uplift `release/views_to_slices` (remove+copy) on every invocation, so a
/// sibling arm's test can spawn a missing binary. One build removes that race.
fn app_test_executables(workspace: &Path, target: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["test", "--offline", "--release", "--manifest-path"])
        .arg(workspace.join("rust/app/Cargo.toml"))
        .args(["--bins", "--no-run", "--message-format=json"]);
    for test in &TESTS {
        cmd.arg("--test").arg(test);
    }
    cmd.env("CARGO_TARGET_DIR", target).current_dir(workspace);
    let (status, out, err) = bounded(cmd, step_timeout(), Stdio::null())?;
    if !status.success() {
        return Err(format!(
            "global app tests: app test build exit {}; out={} err={}",
            status.code().unwrap_or(-1),
            out.lines().rev().take(4).collect::<Vec<_>>().join(" | "),
            err.lines().rev().take(4).collect::<Vec<_>>().join(" | ")
        ));
    }
    println!("global app tests build: PASS");
    let mut exes: Vec<(String, PathBuf)> = Vec::new();
    for line in out.lines() {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let target_kind = json.get("target").and_then(|t| t.get("kind"));
        let executable = json.get("executable").and_then(|e| e.as_str());
        let (Some(kind), Some(exe)) = (target_kind, executable) else {
            continue;
        };
        // `profile.test` separates the runnable test harness from the plain
        // binary cargo also reports for `--bins` (same name, needs real argv).
        let is_test = json["profile"]["test"] == serde_json::Value::Bool(true);
        if !is_test {
            continue;
        }
        if kind.as_array().is_some_and(|k| k.iter().any(|v| v.as_str() == Some("test"))) {
            let name = json["target"]["name"]
                .as_str()
                .ok_or("global app tests: test target without a name")?;
            exes.push((name.to_string(), PathBuf::from(exe)));
        } else if kind.as_array().is_some_and(|k| k.iter().any(|v| v.as_str() == Some("bin"))) {
            exes.push(("views_to_slices (unit tests)".into(), PathBuf::from(exe)));
        }
    }
    let missing: Vec<&str> = TESTS
        .iter()
        .copied()
        .filter(|t| !exes.iter().any(|(n, _)| n == t))
        .collect();
    if !missing.is_empty() || !exes.iter().any(|(n, _)| n == "views_to_slices (unit tests)") {
        return Err(format!(
            "global app tests: missing executables {missing:?} (unit binary present: {})",
            exes.iter().any(|(n, _)| n == "views_to_slices (unit tests)")
        ));
    }
    Ok(exes)
}

fn gates(workspace: &Path, target: &Path) -> Result<(), String> {
    // The 27 app test binaries plus the unit binary share no state, so four
    // groups run them side by side; within a group they share one CARGO_TARGET_DIR.
    const GROUPS: usize = 4;
    let exes = app_test_executables(workspace, target)?;
    std::thread::scope(|scope| {
        let apps: Vec<_> = exes
            .chunks(exes.len().div_ceil(GROUPS))
            .map(|chunk| {
                let chunk: Vec<(String, PathBuf)> = chunk.to_vec();
                scope.spawn(move || -> Result<(), String> {
                    for (name, exe) in &chunk {
                        let mut command = Command::new(exe);
                        command
                            .current_dir(workspace.join("rust/app"))
                            .env("CARGO_TARGET_DIR", target);
                        run(&format!("app tests: {name}"), command).map_err(|e| {
                            format!("{e}")
                        })?;
                    }
                    Ok(())
                })
            })
            .collect();
        let small = small_suites(workspace, target);
        let mut results: Vec<Result<(), String>> = apps
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("global app tests: thread panicked".into())))
            .collect();
        // Report every half: with `and` the small-suite error vanished whenever the
        // app suite failed too, so a broken gate looked single-cause.
        results.push(small.as_ref().map(|_| ()).map_err(Clone::clone));
        collect_failures(results)?;
        // Both halves passed on this exact fingerprint: hand the verdict to the
        // autopipeline `tests` row so a delivery in the same tree does not pay for the
        // same suites twice. Any source change moves the key and forces the rerun.
        let controls = small.unwrap_or_default();
        let chrome = scripts_rs::gate::chrome_path().unwrap_or_default();
        scripts_rs::gate::write(
            workspace,
            &scripts_rs::gate::key(workspace, &chrome),
            &format!("walsy-cli --walsy-gates: PASS (all gate arms)\n{controls}\n"),
            &controls,
        );
        Ok(())
    })
}

fn test_threads_args(manifest: &str) -> Vec<String> {
    if manifest.starts_with("rust/scripts-rs/") {
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        vec!["--".into(), format!("--test-threads={n}")]
    } else {
        Vec::new()
    }
}

/// Collect every failure across parallel gate arms; a single `?` would hide
/// later errors once an earlier arm failed.
fn collect_failures(results: Vec<Result<(), String>>) -> Result<(), String> {
    let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

fn small_suites(workspace: &Path, target: &Path) -> Result<String, String> {
    // Eight independent arms plus the gesture harness share one scope: two sequential
    // scopes added the shorter block to the wall instead of hiding it.
    let (arms, controls) = std::thread::scope(|scope| {
        let cli = scope.spawn(|| {
            let mut cmd = Command::new("cargo");
            cmd.args(["test", "--offline", "-q", "--release", "--manifest-path"])
                .arg(workspace.join("rust/cli/Cargo.toml"))
                .env("CARGO_TARGET_DIR", target)
                .current_dir(workspace);
            run("cli unit tests", cmd)
        });
        let mcp_test = scope.spawn(|| {
            let mut cmd = Command::new("cargo");
            cmd.args(["test", "--offline", "-q", "--release", "--manifest-path"])
                .arg(workspace.join("rust/mcp/Cargo.toml"))
                .args(["--test", "global_t11_mcp_protocol"])
                .env("CARGO_TARGET_DIR", target)
                .current_dir(workspace);
            run("global test", cmd)
        });
        let lint_test = scope.spawn(|| {
            let mut cmd = Command::new("cargo");
            cmd.args(["test", "--offline", "-q", "--release", "--manifest-path"])
                .arg(workspace.join("rust/lint-skill/Cargo.toml"))
                .args(["--test", "global_t09_lint_negative"])
                .env("CARGO_TARGET_DIR", target)
                .current_dir(workspace);
            run("global test", cmd)
        });
        let units: Vec<_> = [
            ("rust/scripts-rs/Cargo.toml", "--tests", "scripts-rs integration tests"),
            ("rust/mcp/Cargo.toml", "--bins", "mcp unit tests"),
            ("rust/lint-skill/Cargo.toml", "--bins", "lint-skill unit tests"),
        ]
        .iter()
        .map(|(manifest, kind, label)| {
            let (manifest, kind, label) = (*manifest, *kind, *label);
            scope.spawn(move || {
                let mut cmd = Command::new("cargo");
                cmd.args(["test", "--offline", "-q", "--release", "--manifest-path"])
                    .arg(workspace.join(manifest))
                    .arg(kind)
                    .args(test_threads_args(manifest))
                    .env("CARGO_TARGET_DIR", target)
                    .current_dir(workspace);
                run(label, cmd)
            })
        })
        .collect();
        // The harness drives two headless Chromes and shares no state with cargo, so it
        // runs beside the suites instead of after them.
        let controls = html_harnesses(workspace)?;
        let mut results: Vec<Result<(), String>> = [cli, mcp_test, lint_test]
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("integration/cli thread panicked".into()))
                    .map(|_| ())
            })
            .collect();
        results.extend(units.into_iter().map(|h| {
            h.join()
                .unwrap_or_else(|_| Err("unit thread panicked".into()))
                .map(|_| ())
        }));
        Ok::<_, String>((results, controls))
    })?;
    collect_failures(arms)?;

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
    run("lint check", command).map(|_| ())?;
    Ok(controls)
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

fn pipeline_args(rest: &[String]) -> Result<(String, String, bool), String> {
    let preset = rest
        .first()
        .filter(|value| !value.starts_with("--"))
        .ok_or("usage: --walsy-pipeline <preset> --walsy-autorun <dir>")?
        .clone();
    let mut dir = None;
    let mut hd = false;
    let mut at = 1;
    while at < rest.len() {
        if rest[at] == "--walsy-autorun" {
            dir = rest.get(at + 1).cloned();
            at += 2;
        } else if let Some(value) = rest[at].strip_prefix("--walsy-autorun=") {
            dir = Some(value.to_owned());
            at += 1;
        } else if rest[at] == "--walsy-hd" {
            hd = true;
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
    Ok((preset, dir, hd))
}

/// Helper processes run from the workspace root, so a caller's relative path
/// must be resolved against the caller's cwd before it is forwarded.
fn caller_path(path: &str) -> Result<PathBuf, String> {
    if Path::new(path).is_absolute() {
        Ok(PathBuf::from(path))
    } else {
        Ok(env::current_dir()
            .map_err(|e| format!("cwd: {e}"))?
            .join(path))
    }
}

fn pipeline(workspace: &Path, target: &Path, rest: &[String]) -> Result<(), String> {
    let (preset, dir, hd) = pipeline_args(rest)?;
    let dir = caller_path(&dir)?;
    let app = helper(
        workspace,
        "WALSY_CLI",
        "env/skill-builds/app/target/release/views_to_slices",
        "rust/app/target/release/views_to_slices",
    )?;
    let mut command = Command::new(app);
    command
        .arg("--walsy-autopipeline")
        .arg(&preset)
        .arg("--walsy-autorun")
        .arg(&dir)
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
    if hd {
        command.arg("--walsy-hd");
    }
    run("autopipeline", command)?;
    println!(
        "report -> {}",
        dir.join("autopipeline-report.md").display()
    );
    Ok(())
}

/// Reading a strip back is the app's job (it owns the decoder); the CLI only
/// forwards the path and reports the helper's exit.
fn inspect(workspace: &Path, target: &Path, rest: &[String]) -> Result<(), String> {
    // Exactly one path: the app refuses inspect beside other work, so dropping
    // extra flags here would quietly turn a mistake into a read.
    let rest = match rest.first().map(String::as_str) {
        Some("--") => &rest[1..],
        _ => rest,
    };
    let [path] = rest else {
        return Err("usage: --walsy-inspect <png|mesh>".into());
    };
    let app = helper(
        workspace,
        "WALSY_CLI",
        "env/skill-builds/app/target/release/views_to_slices",
        "rust/app/target/release/views_to_slices",
    )?;
    let resolved = caller_path(path)?;
    let mut command = Command::new(app);
    command
        .arg("--walsy-inspect")
        .arg(resolved)
        .env("CARGO_TARGET_DIR", target)
        .current_dir(workspace);
    // The JSON line is the result: forwarding it is the whole mode.
    let (status, out, err) =
        bounded(command, step_timeout(), Stdio::null()).map_err(|e| format!("inspect: {e}"))?;
    print!("{out}");
    if !status.success() {
        return Err(format!("inspect: exit {}; {err}", status.code().unwrap_or(-1)));
    }
    Ok(())
}

fn mesh(workspace: &Path, target: &Path, rest: &[String]) -> Result<(), String> {
    let rest = match rest.first().map(String::as_str) {
        Some("--") => &rest[1..],
        _ => rest,
    };
    let [spec] = rest else {
        return Err("usage: --walsy-mesh <json|->".into());
    };
    let app = helper(
        workspace,
        "WALSY_CLI",
        "env/skill-builds/app/target/release/views_to_slices",
        "rust/app/target/release/views_to_slices",
    )?;
    let mut cmd = Command::new(app);
    cmd.arg("--walsy-mesh").arg(spec);
    cmd.env("CARGO_TARGET_DIR", target).current_dir(workspace);
    let (status, out, err) =
        bounded(cmd, step_timeout(), Stdio::inherit()).map_err(|e| format!("mesh: {e}"))?;
    print!("{out}");
    if !status.success() {
        return Err(format!("mesh: exit {}; {err}", status.code().unwrap_or(-1)));
    }
    Ok(())
}

/// The mode a run dispatches on. Parsing it separately keeps the dispatch
/// exhaustive: a renamed handler cannot slip past an unused arm.
#[derive(Debug)]
enum Mode {
    Flags,
    ListPresets,
    ShapeSpec,
    Gates,
    Verify,
    Inspect,
    Mesh,
    Pipeline,
}

fn mode_of(arg: Option<&str>) -> Result<Mode, String> {
    match arg.unwrap_or("--walsy-flags") {
        "--walsy-flags" | "-h" | "--help" => Ok(Mode::Flags),
        "--list-presets" => Ok(Mode::ListPresets),
        "--walsy-shape-spec" | "--walsy-gbnf" => Ok(Mode::ShapeSpec),
        "--walsy-gates" => Ok(Mode::Gates),
        "--walsy-verify" => Ok(Mode::Verify),
        "--walsy-inspect" => Ok(Mode::Inspect),
        "--walsy-mesh" => Ok(Mode::Mesh),
        "--walsy-pipeline" | "--walsy-coldstart" => Ok(Mode::Pipeline),
        other => Err(format!("unknown mode: {other}; try --walsy-flags")),
    }
}

fn main() -> ExitCode {
    // Lossy decoding keeps an invalid argv byte from panicking before dispatch;
    // the app reports the replacement character as a normal argument error.
    let argv: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // Version answers without a checkout, a helper or a mode.
    if let Some(arg) = argv.first() {
        if matches!(arg.as_str(), "--version" | "-V" | "version") {
            println!("walsy-cli {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
    }
    let workspace = root();
    let target = match target_dir(&workspace) {
        Ok(target) => target,
        Err(message) => {
            eprintln!("walsy-cli: {message}");
            return ExitCode::FAILURE;
        }
    };
    let first = argv.first().map(String::as_str).unwrap_or("--walsy-flags");
    let (flag, inline) = first.split_once('=').unwrap_or((first, ""));
    let mode = match mode_of(Some(flag)) {
        Ok(mode) => mode,
        Err(message) => {
            eprintln!("walsy-cli: {message}");
            return ExitCode::from(2);
        }
    };
    // The app accepts `--flag=value`; the CLI must hand that value to the mode.
    let rest: Vec<String> = if inline.is_empty() {
        argv[1..].to_vec()
    } else {
        std::iter::once(inline.to_owned())
            .chain(argv[1..].iter().cloned())
            .collect()
    };
    // The reference, grammar, gates and verify modes take no arguments; a
    // trailing token is a typo that must not be dropped on the floor.
    if matches!(
        &mode,
        Mode::Flags | Mode::ListPresets | Mode::ShapeSpec | Mode::Gates | Mode::Verify
    ) {
        if let Some(extra) = rest.first() {
            eprintln!("walsy-cli: unexpected argument: {extra}");
            return ExitCode::from(2);
        }
    }
    let result = match mode {
        Mode::Flags => {
            print!("{HELP}");
            Ok(())
        }
        Mode::ListPresets => {
            println!("{}", scripts_rs::compose::PRESETS.join("\n"));
            Ok(())
        }
        Mode::ShapeSpec => {
            print!("{SHAPE_GRAMMAR}");
            Ok(())
        }
        Mode::Gates => gates(&workspace, &target),
        Mode::Verify => verify(&workspace, &target),
        Mode::Inspect => inspect(&workspace, &target, &rest),
        Mode::Mesh => mesh(&workspace, &target, &rest),
        Mode::Pipeline => pipeline(&workspace, &target, &rest),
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
    fn helper_fails_loudly_on_a_set_but_wrong_path() {
        // The env override is validated, not silently ignored: a typo must not
        // fall back to a binary the operator never selected.
        unsafe { env::set_var("WALSY_TEST_HELPER", "/nonexistent/helper") };
        let workspace = PathBuf::from("/tmp");
        assert_eq!(
            helper(&workspace, "WALSY_TEST_HELPER", "shipped", "source").unwrap_err(),
            "WALSY_TEST_HELPER is set but is not a file: /nonexistent/helper"
        );
        unsafe { env::remove_var("WALSY_TEST_HELPER") };
        assert_eq!(
            helper(&workspace, "WALSY_TEST_HELPER", "shipped", "source").unwrap_err(),
            "missing helper WALSY_TEST_HELPER: source"
        );
    }

    #[test]
    fn shipped_helper_resolves_beside_the_running_binary() {
        // A shipped tree keeps the helper in the same `bin/` as walsy-cli.
        let dir = env::temp_dir().join(format!("walsy-cli-sibling-{}", std::process::id()));
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).expect("temp bin");
        let helper = bin.join("lint-skill");
        fs::write(&helper, b"").expect("helper file");
        let exe = bin.join("walsy-cli");
        // A stray file in bin/ must not become the gate: the exec bit decides.
        assert_eq!(
            sibling_helper(&exe, "env/skill-builds/lint-skill/target/release/lint-skill"),
            None
        );
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).expect("exec bit");
        let shipped = "env/skill-builds/lint-skill/target/release/lint-skill";
        assert_eq!(sibling_helper(&exe, shipped), Some(helper));
        assert_eq!(sibling_helper(&exe, "shipped"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_mode_dispatches_and_an_unknown_one_fails() {
        // The dispatcher is executed here, so a flag that only exists in the
        // help text cannot pass as a working mode.
        assert!(matches!(mode_of(Some("--walsy-flags")), Ok(Mode::Flags)));
        assert!(matches!(mode_of(Some("--list-presets")), Ok(Mode::ListPresets)));
        assert!(matches!(mode_of(Some("--walsy-gates")), Ok(Mode::Gates)));
        assert!(matches!(mode_of(Some("--walsy-verify")), Ok(Mode::Verify)));
        assert!(matches!(mode_of(Some("--walsy-pipeline")), Ok(Mode::Pipeline)));
        assert!(matches!(mode_of(Some("--walsy-coldstart")), Ok(Mode::Pipeline)));
        assert!(matches!(mode_of(Some("--walsy-mesh")), Ok(Mode::Mesh)));
        assert!(matches!(mode_of(Some("--walsy-gbnf")), Ok(Mode::ShapeSpec)));
        assert!(matches!(mode_of(None), Ok(Mode::Flags)));
        // The unknown mode deliberately does not use the --walsy- prefix: the app
        // contract test reads the flag literals out of this file.
        assert_eq!(
            mode_of(Some("--nope")).unwrap_err(),
            "unknown mode: --nope; try --walsy-flags"
        );
    }

    #[test]
    fn reference_lists_every_mode() {
        for mode in [
            "--walsy-flags",
            "--list-presets",
            "--walsy-gates",
            "--walsy-verify",
            "--walsy-pipeline",
            "--walsy-coldstart",
            "--walsy-hd",
            "--walsy-autorun",
            "--walsy-mesh",
            "--walsy-shape-spec",
            "--walsy-gbnf",
            "--walsy-inspect",
        ] {
            assert!(HELP.contains(mode), "missing {mode}");
        }
        assert!(HELP.contains("--walsy-"));
    }

    #[test]
    fn global_test_list_matches_the_app_targets() {
        // A stale name is a silent skip: `--test <missing>` fails only because the
        // gate names it, so the list must equal the real files in rust/app/tests.
        let tests_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/tests");
        let mut on_disk = std::collections::BTreeSet::new();
        for entry in fs::read_dir(&tests_dir).expect("app tests dir") {
            let entry = entry.expect("dir entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                if entry.path().join("main.rs").is_file() {
                    on_disk.insert(name);
                }
            } else if let Some(stem) = name.strip_suffix(".rs") {
                on_disk.insert(stem.to_owned());
            }
        }
        let listed: std::collections::BTreeSet<String> =
            TESTS.iter().map(|test| (*test).to_owned()).collect();
        assert_eq!(listed.len(), TESTS.len(), "duplicate in TESTS");
        for test in TESTS {
            assert!(
                test == "global" || test.starts_with("global_"),
                "bad name {test}"
            );
        }
        assert_eq!(listed, on_disk, "TESTS drifted from rust/app/tests");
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
            ("koltuk".to_owned(), "out/a".to_owned(), false)
        );
        let inline = vec!["pear".to_owned(), "--walsy-autorun=out/b".to_owned()];
        assert_eq!(
            pipeline_args(&inline).unwrap(),
            ("pear".to_owned(), "out/b".to_owned(), false)
        );
        let hd = vec![
            "pear".to_owned(),
            "--walsy-hd".to_owned(),
            "--walsy-autorun".to_owned(),
            "out/c".to_owned(),
        ];
        assert_eq!(
            pipeline_args(&hd).unwrap(),
            ("pear".to_owned(), "out/c".to_owned(), true)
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

    #[test]
    fn scripts_suites_run_tests_in_parallel() {
        let args = test_threads_args("rust/scripts-rs/Cargo.toml");
        assert_eq!(args[0], "--");
        assert!(args[1].starts_with("--test-threads="), "{args:?}");
        assert!(test_threads_args("rust/app/Cargo.toml").is_empty());
    }

    #[test]
    fn small_suites_reports_all_failures_not_only_the_first() {
        // Failure collection must not short-circuit: with `?` a later suite's
        // failure vanished whenever an earlier one failed, hiding a broken gate.
        let failures: Vec<String> = [
            Err("cli".into()),
            Ok(1u128),
            Err("mcp".into()),
        ]
        .into_iter()
        .filter_map(Result::err)
        .collect();
        assert_eq!(failures, vec!["cli", "mcp"]);
    }

    #[test]
    fn step_timeout_clamps_extremes() {
        unsafe { env::set_var("WALSY_STEP_TIMEOUT_MS", "1"); }
        assert_eq!(step_timeout(), Duration::from_millis(1_000));
        unsafe { env::set_var("WALSY_STEP_TIMEOUT_MS", "999999999"); }
        assert_eq!(step_timeout(), Duration::from_millis(3_600_000));
        unsafe { env::remove_var("WALSY_STEP_TIMEOUT_MS"); }
        assert_eq!(step_timeout(), Duration::from_millis(1_800_000));
    }

    #[test]
    fn target_dir_rejects_symlink_components() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = env::temp_dir().join(format!("walsy-target-link-{}-{nanos}", std::process::id()));
        let real = base.join("real");
        let link = base.join("link");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = safe_target_dir(&link.join("nested"), &base).unwrap_err();
        assert!(err.contains("symlink component"), "{err}");
        assert!(safe_target_dir(&real.join("nested"), &base).is_ok());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn target_dir_rejects_traversal() {
        unsafe { env::set_var("CARGO_TARGET_DIR", "../escape"); }
        let ws = PathBuf::from("/tmp");
        assert!(target_dir(&ws).is_err());
        unsafe { env::set_var("CARGO_TARGET_DIR", "/tmp"); }
        assert_eq!(target_dir(&ws).unwrap(), PathBuf::from("/tmp"));
        unsafe { env::set_var("CARGO_TARGET_DIR", "target"); }
        assert_eq!(target_dir(&ws).unwrap(), ws.join("target"));
        unsafe { env::remove_var("CARGO_TARGET_DIR"); }
    }
}
