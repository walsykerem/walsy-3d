use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod common;
use common::file_url;

const LINKEDIN: &str = "my linkedin: https://www.linkedin.com/in/kerem-urhan-225870436/";
const GITHUB: &str = "github star me: https://github.com/walsykerem/walsy-3d";
const SHIPPED_ANCHOR: &str = "  state.cx = ax + (view.width / 2 - px) / k1;\n  state.cy = ay + (view.height / 2 - py) / k1;\n";
const SHIPPED_ZOOM: &str = "state.zoom = clampN(state.zoom * Math.exp(-e.deltaY * 0.0015), 0.5, 8);";
const FRAME_SRC: &str = "src=\"../../examples/dancing-dog/dancing-dog.html\"";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn chrome_path() -> PathBuf {
    if let Ok(path) = std::env::var("WALSY_CHROME") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    for candidate in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ] {
        let path = PathBuf::from(candidate);
        if path.exists() {
            return path;
        }
    }
    for candidate in ["google-chrome", "chromium"] {
        if Command::new(candidate).arg("--version").output().is_ok() {
            return PathBuf::from(candidate);
        }
    }
    panic!("no Chrome binary found; set WALSY_CHROME");
}

fn as_bool(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn as_f64(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn run_harness(html_path: &Path, profile: &Path) -> Value {
    // Chrome occasionally dumps nothing when the machine is loaded; one retry, fresh profile.
    let mut dumped = None;
    for attempt in 0..2 {
        let mut child = Command::new(chrome_path())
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
            .arg(format!("--user-data-dir={}-{attempt}", profile.display()))
            .arg(file_url(html_path))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn Chrome");
        if let Some(stdout) = child.stdout.take() {
            let open = "<pre id=\"result\">";
            for line in BufReader::new(stdout).lines() {
                let line = line.expect("read Chrome stdout");
                if let Some(i) = line.find(open) {
                    let tail = &line[i + open.len()..];
                    let end = tail.find("</pre>").expect("result end tag");
                    dumped = Some(tail[..end].to_string());
                    break;
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        if dumped.is_some() {
            break;
        }
    }
    let text = dumped.expect("harness did not emit <pre id=\"result\">");
    serde_json::from_str(&text).expect("harness result is not JSON")
}

#[test]
fn global_t05_zoom_anchor() {
    let root = repo_root();
    let harness = root.join("tests/global/t05-zoom-anchor.html");
    let source = fs::read_to_string(&harness).expect("read harness");
    assert!(source.contains(LINKEDIN), "missing exact linkedin pair");
    assert!(source.contains(GITHUB), "missing exact github pair");
    assert!(
        !source.contains("function wheel(e)") && !source.contains("addEventListener('wheel'"),
        "harness must not install its own wheel handler: the shipped viewer must handle every event"
    );
    assert!(source.contains(FRAME_SRC), "harness must load the shipped viewer");

    let shipped_path = root.join("examples/dancing-dog/dancing-dog.html");
    let viewer = fs::read_to_string(&shipped_path).expect("read shipped viewer");
    assert!(
        viewer.contains("els.stage.addEventListener('wheel'"),
        "shipped viewer lost its wheel zoom handler"
    );
    assert!(viewer.contains(SHIPPED_ANCHOR), "shipped viewer lost pointer-local anchor");
    assert!(viewer.contains(SHIPPED_ZOOM), "shipped viewer zoom clamp/curve regressed");

    let tmp = std::env::temp_dir().join(format!("walsy-global-t05-{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp);

    let positive = run_harness(&harness, &tmp.join("positive"));
    assert_eq!(positive.get("error").and_then(Value::as_str), None);
    assert!(as_bool(&positive, "shipped_loaded"), "shipped viewer not loaded");
    assert!(as_bool(&positive, "off_center"), "cursor must not be center");
    assert!(as_bool(&positive, "zoom_changed"), "wheel did not change zoom");
    assert_eq!(positive.get("events").and_then(Value::as_u64), Some(8));
    assert!(as_bool(&positive, "link_pairs"), "link pairs missing in harness");
    assert!(!as_bool(&positive, "negative"));
    assert!(as_bool(&positive, "clamp_ok"));
    assert_eq!(as_f64(&positive, "clamp_high"), 8.0);
    assert_eq!(as_f64(&positive, "clamp_low"), 0.5);
    let drift = as_f64(&positive, "max_drift_px");
    assert!(drift <= 1.0, "pointer-local anchor drift {drift}px > 1px");
    assert!(as_bool(&positive, "ok"), "positive result not ok: {positive}");
    eprintln!("positive max drift: {drift}px");

    // Negative control: a copy of the SHIPPED viewer whose pointer re-anchor is a no-op.
    // The shipped wheel handler still zooms, so the art point under the cursor drifts.
    let mutant = tmp.join("dancing-dog-negative.html");
    let mutated = viewer.replace(
        SHIPPED_ANCHOR,
        "  state.cx = state.cx; // center zoom\n  state.cy = state.cy; // center zoom\n",
    );
    assert_ne!(mutated, viewer, "shipped anchor replacement failed");
    fs::write(&mutant, &mutated).expect("write mutated viewer");

    let negative_html = source
        .replace("const NEGATIVE = false;", "const NEGATIVE = true;")
        .replace(FRAME_SRC, &format!("src=\"{}\"", file_url(&mutant)));
    assert_ne!(negative_html, source, "negative control replacement failed");
    let negative_path = tmp.join("t05-zoom-anchor-negative.html");
    fs::write(&negative_path, &negative_html).expect("write negative copy");
    let negative = run_harness(&negative_path, &tmp.join("negative"));
    assert!(as_bool(&negative, "negative"), "negative flag missing");
    assert!(as_bool(&negative, "zoom_changed"), "negative zoom did not change");
    let neg_drift = as_f64(&negative, "max_drift_px");
    assert!(neg_drift > 1.0, "negative control did not drift: {neg_drift}px");
    assert!(!as_bool(&negative, "ok"), "negative control unexpectedly passed");
    eprintln!("negative control max drift: {neg_drift}px (expected failure)");

    let _ = fs::remove_dir_all(&tmp);
}

// --- Source-drift guard for the shipped zoom anchor, folded from
// global_f02_zoom_anchor_regression: exact wiring and the relayout invariant stay
// source-based; the behavioural run above drives the shipped handler in Chrome.
fn html() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/dancing-dog/dancing-dog.html");
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

#[test]
fn relayout_keeps_anchor_after_moving_stack() {
    // layout() rebuilds art but must preserve art-space cx/cy.
    let s = html();
    let layout = s
        .split("function layout(){")
        .nth(1)
        .expect("layout()")
        .split("\nfunction ")
        .next()
        .unwrap();
    assert!(
        !layout.contains("state.cx =") && !layout.contains("state.cy ="),
        "layout recentred the zoom anchor"
    );
}

#[test]
fn html_wires_anchor_and_keeps_exact_links() {
    let s = html();
    assert!(s.contains("state.cx = ax + (view.width / 2 - px) / k1;"));
    assert!(s.contains("state.cy = ay + (view.height / 2 - py) / k1;"));
    assert!(s.contains("state.zoom = clampN(state.zoom * Math.exp(-e.deltaY * 0.0015), 0.5, 8);"));
    assert_eq!(s.matches("state.cx = artW / 2;").count(), 2, "centre only in boot/restart");
    assert_eq!(s.matches("state.cy = artH / 2;").count(), 2, "centre only in boot/restart");
    assert!(!s.contains("state.cx = artW / 2;\n  state.cy = artH / 2;\n  resize();"), "layout must not recentre");
    assert!(s.contains("https://www.linkedin.com/in/kerem-urhan-225870436/"));
    assert!(s.contains("https://github.com/walsykerem/walsy-3d"));
}
