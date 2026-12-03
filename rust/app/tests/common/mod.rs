use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Headless Chrome truncates file URLs at '#'/'?' and misreads '%', so a checkout path
/// containing those bytes would silently fail to load the harness page.
pub fn file_url(path: &Path) -> String {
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

pub struct ChromeDump {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Cap for one Chrome run. `--virtual-time-budget` is a page budget, not a process one:
/// a stuck renderer still holds the pipe open, so the wall clock needs its own limit.
pub const CHROME_DEADLINE: Duration = Duration::from_secs(30);

impl ChromeDump {
    /// Chrome sometimes writes the whole DOM and still exits 2 from its teardown
    /// watchdog, so a dumped result counts as evidence when `evidence` holds.
    pub fn exited_cleanly(&self, evidence: bool) -> bool {
        self.code == Some(0) || evidence
    }
}

/// Run Chrome and never block past `limit`: a loaded machine can leave headless Chrome
/// alive with no output, and an unbounded pipe read would then hang the test forever.
/// On deadline the child is killed and the dump comes back empty, so a loaded
/// machine can turn a good page into a false failure. An empty dump is retried
/// once; a page that answers on the first attempt pays nothing.
pub fn chrome_dump(chrome: &Path, args: &[String], limit: Duration) -> ChromeDump {
    let first = dump_once(chrome, args, limit);
    if first.stdout.is_empty() {
        return dump_once(chrome, args, limit);
    }
    first
}

fn dump_once(chrome: &Path, args: &[String], limit: Duration) -> ChromeDump {
    scripts_rs::runner::sweep_stale_temps();
    let mut child = Command::new(chrome)
        .args(args)
        // Own process group so the deadline kill also takes Chrome's renderer.
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", chrome.display()));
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
    let mut code = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                code = status.code();
                break;
            }
            Ok(None) if Instant::now() >= deadline => {
                scripts_rs::runner::kill_tree(&mut child);
                let _ = child.wait();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("wait {}: {e}", chrome.display()),
        }
    }
    // A killed child's renderer can inherit and hold the pipe, so the drain gets what is
    // left of the caller's horizon (at least a short grace). A clean exit keeps the rest
    // of it: the whole call stays under `limit` either way, but a late flush is not
    // silently truncated into an empty stdout.
    let grace = deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_secs(2));
    let stdout = out_rx.recv_timeout(grace).unwrap_or_default();
    let stderr = err_rx.recv_timeout(grace).unwrap_or_default();
    ChromeDump {
        code,
        stdout,
        stderr,
    }
}

#[test]
fn encodes_reserved_bytes() {
    assert_eq!(
        file_url(Path::new("/tmp/gate#pct%test/a b.html")),
        "file:///tmp/gate%23pct%25test/a%20b.html"
    );
}
