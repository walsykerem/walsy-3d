use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/chrome_lock.rs"]
mod chrome_lock;
mod common;

const EXPECTED_SCAN_SEQUENCE: &str = "0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13,14,14,15,15,16,16,17,17,18,18,19,19,20,20,21,21,22,22,23,23,24,24,25,25,26,26,27,27,28,28,29,29,30,30,31,31,32,32,33,33,34,34,35,35";
const EXPECTED_CONTROL_SEQUENCE: &str = "34,0,1,1,0,2,3,3,2,4,5,5,4,6,7,7,6,8,9,9,8,10,11,11,10,12,13,13,12,14,15,15,14,16,17,17,16,18,19,19,18,20,21,21,20,22,23,23,22,24,25,25,24,26,27,27,26,28,29,29,28,30,31,31,30,32,33,33,32,34,35,35";

fn repo_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.ancestors().nth(2).expect("repo root").to_path_buf()
}

fn chrome() -> PathBuf {
    if let Ok(path) = env::var("WALSY_CHROME") {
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

struct TempCopy(PathBuf);

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_harness(root: &Path, control: bool) -> Value {
    let _guard = chrome_lock::guard();
    let source = root.join("tests/global/t06-slide-scan.html");
    let _temp;
    let html = if control {
        let copy = source.with_file_name(format!(".t06-control-{}.html", std::process::id()));
        let original = fs::read_to_string(&source).expect("harness source");
        let rival = concat!(
            "<script>window.__t06Rival = function (i) { const app = window.__t06.app;",
            " if (!app || !app.getVol() || app.state.mode !== 'scan') return;",
            " window.__t06RivalTicks = (window.__t06RivalTicks || 0) + 1;",
            " if (i % 4 === 0) app.state.angle = (app.state.angle - 11 + 360) % 360; };</script>"
        );
        let injected = original.replacen("<head>", &format!("<head>\n{rival}"), 1);
        fs::write(&copy, injected).expect("write control copy");
        _temp = TempCopy(copy.clone());
        copy
    } else {
        _temp = TempCopy(PathBuf::new());
        source
    };
    let url = common::file_url(&html);
    let tag = "<pre id=\"t06-result\">";
    // A loaded machine can leave headless Chrome with a truncated DOM; one retry.
    let mut dom = String::new();
    for attempt in 0..2 {
        // Parallel binaries share the default Chrome profile and kill each other on it.
        let profile = std::env::temp_dir().join(format!(
            "walsy-t06-{}-{control}-{attempt}",
            std::process::id()
        ));
        let output = common::chrome_dump(
            &chrome(),
            &[
                "--headless".into(),
                "--disable-gpu".into(),
                "--no-sandbox".into(),
                "--no-first-run".into(),
                "--no-default-browser-check".into(),
                "--allow-file-access-from-files".into(),
                "--hide-scrollbars".into(),
                "--window-size=900,700".into(),
                "--virtual-time-budget=8000".into(),
                "--dump-dom".into(),
                format!("--user-data-dir={}", profile.display()),
                url.clone(),
            ],
            common::CHROME_DEADLINE,
        );
        let _ = fs::remove_dir_all(&profile);
        // Recent Chrome writes the DOM and then exits 2 from its teardown watchdog;
        // the dumped result is the evidence, not the exit code.
        assert!(
            output.exited_cleanly(output.stdout.contains(tag)),
            "chrome exit {:?}: {}",
            output.code,
            output.stderr
        );
        dom = output.stdout;
        if dom.contains(tag) || attempt == 1 {
            break;
        }
    }
    let start = dom.find(tag).expect("t06-result missing").into();
    let rest = &dom[start..];
    let body_start = rest.find('>').expect("t06-result open tag") + 1;
    let body = &rest[body_start..];
    let end = body.find("</pre>").expect("t06-result close tag");
    let json = &body[..end];
    serde_json::from_str(json).unwrap_or_else(|err| panic!("bad t06 JSON {json}: {err}"))
}

fn sequence(value: &Value) -> String {
    value["scanSequence"]
        .as_array()
        .expect("scanSequence array")
        .iter()
        .map(|v| {
            let n = v.as_f64().expect("numeric scan sample");
            if n.fract() == 0.0 {
                format!("{}", n as i64)
            } else {
                format!("{n}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn global_t06_slide_scan() {
    let root = repo_root();
    let html = fs::read_to_string(root.join("tests/global/t06-slide-scan.html")).expect("harness source");
    for needle in [
        "my linkedin",
        "https://www.linkedin.com/in/kerem-urhan-225870436/",
        "github star me",
        "https://github.com/walsykerem/walsy-3d",
    ] {
        assert!(html.contains(needle), "harness missing: {needle}");
    }

    let pass = run_harness(&root, false);
    println!("PASS JSON: {pass}");
    assert_eq!(pass["test"], "t06-slide-scan");
    assert_eq!(pass["control"], false);
    assert_eq!(pass["exit"], 0, "positive run failed: {}", pass["violations"]);
    assert_eq!(pass["slices"], 36);
    assert_eq!(pass["frames"], 72);
    assert_eq!(pass["backwardSteps"], 0);
    assert_eq!(pass["zoomJumps"], 0);
    assert_eq!(pass["modeJumps"], 0);
    assert_eq!(pass["repeatSequence"], pass["scanSequence"]);
    assert_eq!(sequence(&pass), EXPECTED_SCAN_SEQUENCE);

    let fail = run_harness(&root, true);
    println!("CONTROL JSON: {fail}");
    assert_eq!(fail["control"], true);
    assert_eq!(fail["exit"], 1, "negative control did not fail: {}", fail["violations"]);
    assert!(fail["backwardSteps"].as_u64().unwrap_or(0) > 0);
    assert!(fail["rivalTicks"].as_u64().unwrap_or(0) > 0, "negative control never ran");
    let violations = fail["violations"].as_array().expect("violations array");
    assert!(
        violations.iter().any(|v| v.as_str().unwrap_or("").contains("non-monotonic")),
        "missing non-monotonic violation: {violations:?}"
    );
    let observed = sequence(&fail);
    println!("CONTROL SEQUENCE: {observed}");
    assert_eq!(observed, EXPECTED_CONTROL_SEQUENCE);
}

// --- Source-drift guard for the shipped viewer template, folded from
// global_f01_slide_scan_regression: the template is HTML/JS, not a Rust module, so
// the checks stay source-based; the behavioural run above drives it in Chrome.
const VIEWER: &str = include_str!("../../scripts-rs/src/viewer.html");

fn failures(html: &str) -> Vec<&'static str> {
    let mut out = Vec::new();

    if !html.contains("function scanIndex(n){") {
        out.push("angle-derived scan index helper");
    }
    if !html.contains("return Math.floor((((state.angle % 360) + 360) % 360) * n / 360) % n;") {
        out.push("scan index tied to view angle");
    }
    if html.contains("state.scan") {
        out.push("no competing scan timer or phase");
    }
    // Rounding the rise merges adjacent layers into a flat wall and leaves stripes
    // (references/engines.md), so the lift must stay continuous.
    if !html.contains("const off = (z - mid) * S;") {
        out.push("continuous slice lift");
    }
    if !html.contains("const off = (z - half) * S;") {
        out.push("continuous ground lift");
    }
    if !html.contains("Object.assign(state, DEFAULTS, { slices: payloadSlices });") {
        out.push("restart keeps the angle-derived scan phase");
    }
    if !html.contains("https://www.linkedin.com/in/kerem-urhan-225870436/")
        || !html.contains("https://github.com/walsykerem/walsy-3d")
    {
        out.push("exact links preserved");
    }

    if !html.contains("const STYLES = {") {
        out.push("opt-in style registry");
    }
    if !html.contains("const STYLE_ID = styleId(Q.get('style'));") {
        out.push("initial style id read from query");
    }
    if !html.contains("if (!st.nearest) applyScreenStyle(st);") {
        out.push("screen style pass only for non-pixel");
    }
    if html.contains("artData = applyScreenStyle")
        || html.contains("exportStrip(style")
        || html.contains("\"style\":")
    {
        out.push("style stays off art data and payload");
    }
    if !html.contains("ctx.imageSmoothingEnabled = st.smoothing;") {
        out.push("style smoothing reset");
    }

    if let Some(start) = html.find("els.stage.addEventListener('wheel'") {
        let end = html[start..]
            .find("}, { passive: false });")
            .map(|i| start + i)
            .unwrap_or(html.len());
        if html[start..end].contains("scan") {
            out.push("wheel zoom leaves scan phase untouched");
        }
    } else {
        out.push("wheel zoom handler present");
    }

    out
}

#[test]
fn fixed_viewer_passes_every_guard() {
    let fails = failures(VIEWER);
    assert!(fails.is_empty(), "viewer guards failed: {fails:?}");
}

#[test]
fn negative_control_old_wobbly_viewer_fails() {
    let old = VIEWER
        .replace(
            "const off = (z - mid) * S;",
            "const off = Math.round(z * S) - Math.round(mid * S);",
        )
        .replace(
            "const off = (z - half) * S;",
            "const off = Math.round(z * S) - Math.round(half * S);",
        )
        .replace(
            "return Math.floor((((state.angle % 360) + 360) % 360) * n / 360) % n;",
            "return state.scan;",
        )
        .replace(
            "Object.assign(state, DEFAULTS, { slices: payloadSlices });",
            "Object.assign(state, DEFAULTS, { slices: payloadSlices, scan: 0 });",
        );

    let fails = failures(&old);
    for expected in [
        "continuous slice lift",
        "continuous ground lift",
        "scan index tied to view angle",
        "no competing scan timer or phase",
        "restart keeps the angle-derived scan phase",
    ] {
        assert!(fails.contains(&expected), "negative control missed {expected}: {fails:?}");
    }
}
