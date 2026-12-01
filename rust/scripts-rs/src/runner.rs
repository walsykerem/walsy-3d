//! Parallel test-binary runner: build every requested `--test` target once, then run the
//! resulting executables concurrently, capped at the machine's parallelism.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::Mutex;

pub struct Bin {
    pub name: String,
    pub path: PathBuf,
}

pub type Run = (String, ExitStatus, String, String);

/// Build the requested test targets for `manifest` and return their executables.
/// The authoritative path comes from cargo's JSON `executable` field, so a custom
/// `CARGO_TARGET_DIR` is respected without guessing at `target/deps`.
pub fn build_tests(manifest: &Path, tests: &[&str]) -> Result<Vec<Bin>, String> {
    let mut command = Command::new("cargo");
    command
        .arg("test")
        .arg("--offline")
        .arg("--no-run")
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
    Ok(bins)
}

/// Run every binary concurrently, capped at `available_parallelism` (fallback 4).
/// All workers join even after a failure; a panicked worker records a failure.
pub fn run_all(bins: &[Bin]) -> Vec<Run> {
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
                    let run =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_one(bin)))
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

/// Aggregate failure: any non-success status fails the batch.
pub fn failed(runs: &[Run]) -> bool {
    runs.iter().any(|(_, status, _, _)| !status.success())
}

fn run_one(bin: &Bin) -> Run {
    let run = exec(bin);
    // macOS races concurrent launches of one app bundle on a shared code-sign clone, so a
    // browser dies before the test runs. Retry that launch failure only; real failures stay.
    if !run.1.success() && chrome_launch_race(&run.2, &run.3) {
        return exec(bin);
    }
    run
}

fn chrome_launch_race(stdout: &str, stderr: &str) -> bool {
    [stdout, stderr]
        .iter()
        .any(|text| text.contains("code_sign_clone") && text.contains("Google Chrome Framework"))
}

fn exec(bin: &Bin) -> Run {
    let mut command = Command::new(&bin.path);
    // libtest defaults to one test thread per core *per binary*; `cap` binaries at once
    // would oversubscribe the machine N-fold and wreck wall-clock cost assertions.
    command.env("RUST_TEST_THREADS", "1");
    match command.output() {
        Ok(output) => (
            bin.name.clone(),
            output.status,
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ),
        Err(e) => (
            bin.name.clone(),
            failed_status(),
            String::new(),
            format!("run spawn failed: {e}"),
        ),
    }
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
}
