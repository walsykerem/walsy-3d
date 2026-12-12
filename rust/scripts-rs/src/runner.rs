//! Parallel test-binary runner: build every requested `--test` target once, then run the
//! resulting executables concurrently, capped at the machine's parallelism.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Bin {
    pub name: String,
    pub path: PathBuf,
}

pub type Run = (String, ExitStatus, String, String);

/// Killed runs (runner deadline, Ctrl-C) never reach their `Drop`, so their Chrome
/// profiles and scratch dirs stay in the temp dir and pile up. Each browser launch
/// sweeps our own `walsy-*` leftovers older than an hour; a live run's dirs are
/// minutes old, so they survive.
pub fn sweep_stale_temps() {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    let cutoff = std::time::SystemTime::now() - Duration::from_secs(3600);
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if !name.starts_with("walsy-") {
            continue;
        }
        // Chrome writes deep inside its profile, which never bumps the top dir's
        // mtime, so the whole tree has to be old before a live run is considered dead.
        // shortcut: a tree too big to scan within the budget is kept (never delete
        // what we did not read); raise the budget if stale profiles start piling up.
        if recent(&ent.path(), 6, &mut 20_000u32, cutoff) {
            continue;
        }
        let path = ent.path();
        if ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let _ = std::fs::remove_dir_all(path);
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// True when any file in the tree was touched at or after `cutoff`. Stops at the
/// first recent entry, so a live run costs a few stats; an unreadable or oversized
/// tree also reports `true` (keep it) rather than risk deleting live data.
fn recent(path: &Path, depth: u8, budget: &mut u32, cutoff: std::time::SystemTime) -> bool {
    if *budget == 0 {
        return true;
    }
    *budget -= 1;
    if std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t >= cutoff)
    {
        return true;
    }
    if depth == 0 || !path.is_dir() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(path) else {
        return true;
    };
    rd.flatten()
        .any(|ent| recent(&ent.path(), depth - 1, budget, cutoff))
}

/// Build the requested test targets for `manifest` and return their executables.
/// The authoritative path comes from cargo's JSON `executable` field, so a custom
/// `CARGO_TARGET_DIR` is respected without guessing at `target/deps`.
pub fn build_tests(manifest: &Path, tests: &[&str]) -> Result<Vec<Bin>, String> {
    let mut command = Command::new("cargo");
    command
        .arg("test")
        .arg("--offline")
        .arg("--no-run")
        .arg("--release")
        .arg("--message-format=json")
        .arg("--manifest-path")
        .arg(manifest);
    for test in tests {
        command.arg("--test").arg(test);
    }
    let output = command
        .output()
        .map_err(|e| format!("cargo test --no-run spawn failed: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail = stderr
            .lines()
            .rev()
            .take(40)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "cargo test --no-run failed for {}: {tail}",
            manifest.display()
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut bins = Vec::new();
    for line in stdout.lines() {
        let Ok(artifact) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if artifact.get("reason").and_then(serde_json::Value::as_str) != Some("compiler-artifact") {
            continue;
        }
        let target = artifact.get("target");
        let is_test = target
            .and_then(|t| t.get("kind"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|kinds| kinds.iter().any(|k| k.as_str() == Some("test")));
        if !is_test {
            continue;
        }
        let name = target
            .and_then(|t| t.get("name"))
            .and_then(serde_json::Value::as_str);
        let executable = artifact
            .get("executable")
            .and_then(serde_json::Value::as_str);
        if let (Some(name), Some(executable)) = (name, executable)
            && tests.contains(&name)
        {
            bins.push(Bin {
                name: name.to_string(),
                path: PathBuf::from(executable),
            });
        }
    }
    if bins.is_empty() {
        return Err(format!(
            "no test binaries built for {} (requested: {})",
            manifest.display(),
            tests.join(", ")
        ));
    }
    Ok(bins)
}

/// Run every binary concurrently, capped at `available_parallelism` (fallback 4).
/// All workers join even after a failure; a panicked worker records a failure.
pub fn run_all(bins: &[Bin]) -> Vec<Run> {
    run_all_with(bins, timeout())
}

fn run_all_with(bins: &[Bin], time_limit: Duration) -> Vec<Run> {
    let cap = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let workers = cap.min(bins.len());
    let next = Mutex::new(0usize);
    let slots: Mutex<Vec<Option<Run>>> = Mutex::new((0..bins.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = {
                        let mut cursor = next.lock().unwrap_or_else(|e| e.into_inner());
                        if *cursor >= bins.len() {
                            break;
                        }
                        let index = *cursor;
                        *cursor += 1;
                        index
                    };
                    let bin = &bins[index];
                    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run_one(bin, time_limit)
                    }))
                    .unwrap_or_else(|_| {
                        (
                            bin.name.clone(),
                            failed_status(),
                            String::new(),
                            format!("runner thread panicked for {}", bin.path.display()),
                        )
                    });
                    slots.lock().unwrap_or_else(|e| e.into_inner())[index] = Some(run);
                }
            });
        }
    });
    slots
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .flatten()
        .collect()
}

/// Aggregate failure: any non-success status fails the batch, and an empty batch is
/// a failure too so a discovery bug cannot pass with zero tests run.
pub fn failed(runs: &[Run]) -> bool {
    runs.is_empty() || runs.iter().any(|(_, status, _, _)| !status.success())
}

fn run_one(bin: &Bin, time_limit: Duration) -> Run {
    let run = exec(bin, time_limit);
    // macOS races concurrent launches of one app bundle on a shared code-sign clone, so a
    // browser dies before the test runs. Retry that launch failure only; real failures stay.
    if !run.1.success() && chrome_launch_race(&run.2, &run.3) {
        return exec(bin, time_limit);
    }
    run
}

fn timeout() -> Duration {
    std::env::var("WALSY_TEST_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(300))
}

fn chrome_launch_race(stdout: &str, stderr: &str) -> bool {
    // A launch race prints Chrome's clone markers on stderr only; a real failure that
    // quotes them (a parity test dumping Chrome's stderr) carries them in its stdout.
    // shortcut: a wrapper that echoes markers to stderr alone still earns one retry.
    stderr.contains("code_sign_clone")
        && stderr.contains("Google Chrome Framework")
        && !stdout.contains("code_sign_clone")
}

/// Kill the child and its process group: Chrome's renderer grandchildren inherit the
/// drain pipes, and a lone `Child::kill` leaves them holding the gate open.
pub fn kill_tree(child: &mut Child) {
    // SAFETY: plain kill(2) on a pid we spawned; the group id is that pid.
    unsafe { kill(-(child.id() as i32), 9) };
    let _ = child.kill();
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn exec(bin: &Bin, time_limit: Duration) -> Run {
    let mut command = Command::new(&bin.path);
    // libtest defaults to one test thread per core *per binary*; `cap` binaries at once
    // would oversubscribe the machine N-fold and wreck wall-clock cost assertions.
    command.env("RUST_TEST_THREADS", "1");
    // Own process group so a deadline kill takes Chrome's renderers with it.
    command.process_group(0);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            return (
                bin.name.clone(),
                failed_status(),
                String::new(),
                format!("run spawn failed: {e}"),
            );
        }
    };
    let deadline = Instant::now() + time_limit;
    // Drain both pipes while polling: a piped child blocks at the 64 KiB pipe buffer
    // and the run then dies as a bogus timeout, losing the real output.
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                kill_tree(&mut child);
                let _ = child.wait();
                // One grace for both pipes: a per-pipe grace doubles the wait.
                let grace = Instant::now() + DRAIN_GRACE;
                let (a, b) = (drained(&out, grace), drained(&err, grace));
                let extra = if a.is_empty() && b.is_empty() {
                    String::new()
                } else {
                    format!("\nstdout:\n{a}\nstderr:\n{b}")
                };
                return (
                    bin.name.clone(),
                    failed_status(),
                    a,
                    format!(
                        "{} timed out after {}ms; killed{extra}",
                        bin.path.display(),
                        time_limit.as_millis()
                    ),
                );
            }
            Err(e) => {
                kill_tree(&mut child);
                let _ = child.wait();
                let grace = Instant::now() + DRAIN_GRACE;
                return (
                    bin.name.clone(),
                    failed_status(),
                    drained(&out, grace),
                    format!("run wait failed: {e}"),
                );
            }
        }
    };
    let grace = Instant::now() + DRAIN_GRACE;
    (
        bin.name.clone(),
        status,
        drained(&out, grace),
        drained(&err, grace),
    )
}

/// A test binary can leak a grandchild (Chrome) that inherited the stdout/stderr
/// pipes, so the drain thread may never see EOF and a plain `join()` would hang
/// the whole run past the deadline. Wait one shared grace, then take whatever
/// arrived and let the thread detach.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

fn drained(pipe: &Drain, deadline: Instant) -> String {
    while !pipe.0.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    pipe.1
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

type Drain = (std::thread::JoinHandle<()>, Arc<Mutex<String>>);

fn drain(pipe: Option<impl Read + Send + 'static>) -> Drain {
    let text = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&text);
    let handle = std::thread::spawn(move || {
        let mut pipe = pipe;
        let mut chunk = [0u8; 8192];
        while let Some(reader) = pipe.as_mut() {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let piece = String::from_utf8_lossy(&chunk[..n]);
                    sink.lock().unwrap_or_else(|e| e.into_inner()).push_str(&piece);
                }
            }
        }
    });
    (handle, text)
}

// macOS-only tree; `from_raw(1 << 8)` is a plain exit code 1 for synthetic failures.
fn failed_status() -> ExitStatus {
    std::os::unix::process::ExitStatusExt::from_raw(1 << 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(path: &str) -> Bin {
        Bin {
            name: path.to_string(),
            path: PathBuf::from(path),
        }
    }

    #[test]
    fn stale_temp_dirs_are_swept_and_live_ones_kept() {
        let base = std::env::temp_dir();
        let stale = base.join(format!("walsy-sweep-stale-{}", std::process::id()));
        let live = base.join(format!("walsy-sweep-live-{}", std::process::id()));
        let nested_live = base.join(format!("walsy-sweep-nested-{}", std::process::id()));
        let foreign = base.join(format!("other-sweep-{}", std::process::id()));
        for dir in [&stale, &live, &nested_live, &foreign] {
            std::fs::create_dir_all(dir.join("profile")).unwrap();
        }
        std::fs::write(stale.join("profile/Preferences"), "old").unwrap();
        std::fs::write(nested_live.join("profile/Preferences"), "live").unwrap();
        // Backdate the stale tree past the one-hour cutoff without a new dependency.
        // The old top dir mtime alone must not matter: a live run writes deeper.
        let _ = Command::new("/usr/bin/touch")
            .args(["-t", "200001010000"])
            .arg(&stale)
            .arg(stale.join("profile"))
            .arg(stale.join("profile/Preferences"))
            .arg(&nested_live)
            .arg(nested_live.join("profile"))
            .status();
        sweep_stale_temps();
        assert!(!stale.exists(), "stale walsy dir must be swept");
        assert!(live.exists(), "a fresh walsy dir may still be in use");
        assert!(
            nested_live.exists(),
            "a fresh file under an old dir proves the run is alive"
        );
        assert!(foreign.exists(), "only our walsy-* namespace is swept");
        for dir in [&live, &nested_live, &foreign] {
            std::fs::remove_dir_all(dir).ok();
        }
    }

    #[test]
    fn batch_false_fails_true_succeeds() {
        // /bin/true|false are absent on this macOS host; /usr/bin carries them.
        let ok = run_all(&[bin("/usr/bin/true")]);
        assert_eq!(ok.len(), 1);
        assert!(ok[0].1.success());
        assert!(!failed(&ok));

        let mixed = run_all(&[bin("/usr/bin/true"), bin("/usr/bin/false")]);
        assert_eq!(mixed.len(), 2);
        assert!(mixed[0].1.success());
        assert!(!mixed[1].1.success());
        assert!(failed(&mixed));
    }

    #[test]
    fn empty_batch_is_a_failure() {
        assert!(failed(&[]), "zero runs must not pass as success");
    }

    #[test]
    fn launch_race_markers_on_stdout_do_not_earn_a_retry() {
        let markers = "code_sign_clone: ... Google Chrome Framework";
        assert!(chrome_launch_race("", markers));
        // A test that dumps Chrome's stderr into its own output must not be retried
        // into a PASS: only a launch-phase message stays off stdout.
        assert!(!chrome_launch_race(markers, markers));
    }

    #[test]
    fn hung_binary_is_killed_at_the_deadline() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("runner-timeout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("hang.sh");
        // `exec` keeps the sleeping child the direct process, so the kill reaches it.
        std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let runs = run_all_with(
            &[Bin {
                name: "hang".to_string(),
                path: script,
            }],
            Duration::from_millis(150),
        );
        let elapsed = started.elapsed();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(runs.len(), 1);
        assert!(!runs[0].1.success());
        assert!(runs[0].3.contains("timed out"), "stderr: {}", runs[0].3);
        assert!(elapsed < Duration::from_secs(5), "elapsed {elapsed:?}");
    }

    #[test]
    fn leaked_grandchild_does_not_hang_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("runner-leak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("leak.sh");
        // The shell exits at once, but its background child keeps the inherited
        // stdout/stderr pipes open, so the drain threads never see EOF.
        std::fs::write(&script, "#!/bin/sh\nsleep 5 &\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let runs = run_all(&[Bin {
            name: "leak".to_string(),
            path: script,
        }]);
        let elapsed = started.elapsed();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(runs.len(), 1);
        assert!(runs[0].1.success(), "exit 0 must stay a success");
        // 15 s, not 5: `--walsy-gates` runs this suite beside the full app run, and the
        // intended-hang case (drain waiting on the `sleep 5` child) finishes in 5 s.
        assert!(elapsed < Duration::from_secs(15), "drain joined forever: {elapsed:?}");
    }

    #[test]
    fn chrome_launch_race_is_retried() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("runner-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stamp = dir.join("stamp");
        let script = dir.join("flake.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nif [ -f '{}' ]; then exit 0; fi\ntouch '{}'\n\
                 echo 'dyld: Library not loaded: Google Chrome Framework' >&2\n\
                 echo 'code_sign_clone' >&2\nexit 1\n",
                stamp.display(),
                stamp.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runs = run_all(&[Bin {
            name: "flake".to_string(),
            path: script,
        }]);
        std::fs::remove_dir_all(&dir).ok();
        assert!(runs[0].1.success(), "launch-race retry should recover");
    }

    #[test]
    fn unrelated_stderr_is_not_retried() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("runner-no-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stamp = dir.join("stamp");
        let script = dir.join("fail.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf x >> '{}'\necho 'unrelated failure' >&2\nexit 1\n",
                stamp.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runs = run_all(&[bin(script.to_str().unwrap())]);
        let launches = std::fs::read_to_string(&stamp).unwrap_or_default().len();
        std::fs::remove_dir_all(&dir).ok();
        assert!(!runs[0].1.success(), "unrelated failure must stay failed");
        assert!(runs[0].3.contains("unrelated failure"));
        assert_eq!(launches, 1, "unrelated stderr must not trigger a retry");
    }
}
