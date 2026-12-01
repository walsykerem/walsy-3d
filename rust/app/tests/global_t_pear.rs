//! Four-view pear sheet checks for walsy-3d.
//! Bağlantılar: https://www.linkedin.com/in/kerem-urhan-225870436/ — https://github.com/walsykerem/walsy-3d

use png::{BitDepth, ColorType, Decoder};
use scripts_rs::compose;
use serde_json::Value;
use std::fs;
use std::fs::File;
use std::hint::black_box;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

mod common;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf()
}

fn chrome() -> PathBuf {
    for key in ["WALSY_CHROME", "CHROME_PATH"] {
        if let Ok(path) = std::env::var(key) {
            if !path.is_empty() {
                return PathBuf::from(path);
            }
        }
    }
    for candidate in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ] {
        let path = PathBuf::from(candidate);
        if path.exists() {
            return path;
        }
    }
    for candidate in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "chrome",
    ] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
        {
            return PathBuf::from(candidate);
        }
    }
    panic!("no Chrome binary found; set WALSY_CHROME");
}

fn decode_sheet(root: &Path) -> Vec<[u8; 4]> {
    let file = File::open(root.join("examples/pear-sheet.png")).expect("sheet asset");
    let decoder = Decoder::new(BufReader::new(file));
    let mut reader = decoder.read_info().expect("sheet decode");
    let mut raw = vec![0; reader.output_buffer_size().expect("output size")];
    let info = reader.next_frame(&mut raw).expect("sheet frame");
    assert_eq!((info.width, info.height), (304, 40));
    assert_eq!(info.color_type, ColorType::Rgba);
    assert_eq!(info.bit_depth, BitDepth::Eight);
    raw.truncate(304 * 40 * 4);
    raw.chunks_exact(4)
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect()
}

fn mismatches(a: &[[u8; 4]], b: &[[u8; 4]]) -> usize {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

fn run_html(root: &Path, control: bool) -> (Value, String) {
    let source = root.join("tests/global/pear.html");
    let temp = source.with_file_name(format!(".pear-sheet-control-{}.html", std::process::id()));
    let path = if control {
        let original = fs::read_to_string(&source).expect("harness source");
        let injected = original.replacen(
            "<head>",
            "<head>\n<script>window.__pearMutate = true;</script>",
            1,
        );
        fs::write(&temp, injected).expect("control copy");
        temp.clone()
    } else {
        source
    };
    let url = common::file_url(&path);
    let tag = "<pre id=\"pear-result\">";
    // Chrome occasionally dumps a truncated DOM when the machine is loaded; one retry.
    let mut dom = String::new();
    for attempt in 0..2 {
        // Parallel binaries share the default Chrome profile and kill each other on it.
        let profile = std::env::temp_dir().join(format!(
            "walsy-pear-{}-{control}-{attempt}",
            std::process::id()
        ));
        let output = Command::new(chrome())
            .args([
                "--headless",
                "--disable-gpu",
                "--no-sandbox",
                "--no-first-run",
                "--no-default-browser-check",
                "--allow-file-access-from-files",
                "--hide-scrollbars",
                "--window-size=900,700",
                "--virtual-time-budget=8000",
                "--dump-dom",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(&url)
            .output()
            .expect("run chrome harness");
        assert!(
            output.status.success(),
            "chrome exit {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        dom = String::from_utf8_lossy(&output.stdout).into_owned();
        if dom.contains(tag) || attempt == 1 {
            break;
        }
    }
    let start = dom.find(tag).expect("pear-result missing") + tag.len();
    let end = start + dom[start..].find("</pre>").expect("pear-result close");
    let json = dom[start..end].to_string();
    let value: Value = serde_json::from_str(&json)
        .unwrap_or_else(|error| panic!("bad pear JSON {json}: {error}"));
    if control {
        let _ = fs::remove_file(&temp);
    }
    (value, json)
}

#[test]
fn global_t_pear_sheet_parity() {
    let root = repo_root();
    let golden = decode_sheet(&root);
    let (width, height, pixels) = compose::sheet("pear").expect("pear sheet");
    assert_eq!((width, height), (304, 40));
    assert_eq!(pixels.len(), golden.len());
    assert_eq!(mismatches(&pixels, &golden), 0, "sheet pixels differ");

    for x0 in [40, 128, 216] {
        for x in x0..x0 + 48 {
            for y in 0..40 {
                assert_eq!(golden[y * width + x][3], 0, "gap not clear at {x},{y}");
            }
        }
    }
    for view in ["TOP", "SIDE", "FRONT", "BACK"] {
        let panel = compose::pear_draw_view(view).expect("pear view");
        assert_eq!(panel.len(), 40 * 40);
        assert!(panel.iter().any(|p| *p == [96, 66, 30, 255]), "missing stem in {view}");
        assert!(panel.iter().any(|p| *p == [74, 138, 58, 255]), "missing leaf in {view}");
    }
    assert!(compose::pear_draw_view("NOPE").is_err());
    assert!(compose::pear_flesh(20, 30));
    assert!(!compose::pear_flesh(20, 9));
    assert!(compose::pear_flesh(20, 20));
    assert!(!compose::pear_flesh(0, 20));
    assert!(compose::pear_half_width(12) < compose::pear_half_width(30));
    assert!(compose::pear_stem(20, 5));
    assert!(compose::pear_leaf(26, 7, true));
    assert_eq!(compose::pear_tone(20, 5, true), [96, 66, 30, 255]);
    assert_eq!(compose::pear_tone(26, 7, true), [74, 138, 58, 255]);

    let mut body = [[false; 40]; 40];
    for y in 0..40 {
        for x in 0..40 {
            body[y][x] = compose::pear_body(x as i32, y as i32, true);
        }
    }
    let cells = compose::pear_outline_cells(&body);
    assert!(!cells.is_empty());
    assert!(cells.iter().all(|&(x, y)| !body[y][x]));
    let mut flipped = body;
    flipped[0][0] = !flipped[0][0];
    assert_ne!(compose::pear_outline_cells(&flipped), cells, "outline control did not change");

    let mut damaged = pixels.clone();
    damaged[20 * width + 20][0] ^= 0xff;
    assert!(mismatches(&pixels, &damaged) > 0, "pixel control not detected");
}

#[test]
fn global_t_pear_html_contract() {
    let root = repo_root();
    let html = fs::read_to_string(root.join("tests/global/pear.html")).expect("harness source");
    // Strip comments so a commented-out link cannot satisfy the contract.
    let visible: String = html
        .split("<!--")
        .enumerate()
        .map(|(i, s)| if i == 0 { s } else { s.split_once("-->").map_or("", |(_, rest)| rest) })
        .collect();
    for needle in [
        "<a href=\"https://www.linkedin.com/in/kerem-urhan-225870436/\">my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/</a>",
        "<a href=\"https://github.com/walsykerem/walsy-3d\">github star me → https://github.com/walsykerem/walsy-3d</a>",
    ] {
        assert!(visible.contains(needle), "harness missing clickable link: {needle}");
    }
    let (pass, pass_json) = run_html(&root, false);
    println!("PASS JSON: {pass_json}");
    assert_eq!(pass["test"], "pear-sheet-html");
    assert_eq!(pass["control"], false);
    assert_eq!(pass["exit"], 0, "positive run failed: {}", pass["violations"]);
    assert_eq!(pass["marker"], true);
    assert_eq!(pass["stem"], true);
    assert_eq!(pass["leaf"], true);
    assert_eq!(pass["shape"], true, "pear silhouette check failed");
    assert_eq!(pass["transparentGaps"], 3);
    assert_eq!(pass["viewBoxes"], 4);
    assert!(pass["colors"].as_array().expect("colors array").len() <= 8);

    let (fail, fail_json) = run_html(&root, true);
    println!("CONTROL JSON: {fail_json}");
    assert_eq!(fail["control"], true);
    assert_eq!(fail["exit"], 1, "negative control did not fail: {}", fail["violations"]);
    let violations = fail["violations"].as_array().expect("violations array");
    assert!(
        violations.iter().any(|v| v.as_str().unwrap_or("").contains("centre pixel lost")),
        "missing mutation violation: {violations:?}"
    );
}

#[test]
fn global_t_pear_sheet_cost() {
    let started = Instant::now();
    for _ in 0..400 {
        black_box(compose::sheet("pear").expect("pear sheet"));
    }
    let micros = started.elapsed().as_secs_f64() * 1e6 / 400.0;
    println!("RUST_US_PER_SHEET {micros:.1}");
    println!("RUST_SHEETS_PER_SEC {:.1}", 1e6 / micros);
    assert!(micros < 10000.0, "sheet cost out of range: {micros:.1} us");
}
