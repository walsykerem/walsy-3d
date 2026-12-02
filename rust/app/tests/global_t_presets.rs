//! Four-view sheet checks for walsy-3d presets (apple, grape, pear).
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
use std::sync::Mutex;
use std::time::Instant;

mod common;

// One binary now drives three presets; Chrome crashes when launched concurrently.
static CHROME_LOCK: Mutex<()> = Mutex::new(());

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf()
}

fn chrome() -> PathBuf {
    for key in ["WALSY_CHROME", "APPLE_CHROME", "CHROME_PATH"] {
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
    panic!("no Chrome binary found; set WALSY_CHROME or APPLE_CHROME");
}

fn decode_sheet(root: &Path, png_name: &str) -> Vec<[u8; 4]> {
    let file = File::open(root.join("examples").join(png_name)).expect("sheet asset");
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

type Body = fn(i32, i32, bool) -> bool;
type Outline = fn(&[[bool; 40]; 40]) -> Vec<(usize, usize)>;

struct Preset {
    name: &'static str,
    html: &'static str,
    sheet_png: &'static str,
    body_top: bool,
    body: Body,
    outline: Outline,
    // Asserts unique to one preset's parity test (extra functions, view loops).
    extra_parity: fn(usize, &[[u8; 4]]),
    // Asserts unique to one preset's HTML contract (extra result keys).
    extra_html: fn(&Value),
}

const APPLE: Preset = Preset {
    name: "apple",
    html: "apple-sheet.html",
    sheet_png: "apple-sheet.png",
    body_top: false,
    body: compose::apple_body,
    outline: compose::apple_outline_cells,
    extra_parity: apple_extra_parity,
    extra_html: apple_extra_html,
};

const GRAPE: Preset = Preset {
    name: "grape",
    html: "grape.html",
    sheet_png: "grape-sheet.png",
    body_top: true,
    body: compose::grape_body,
    outline: compose::grape_outline_cells,
    extra_parity: grape_extra_parity,
    extra_html: grape_extra_html,
};

const PEAR: Preset = Preset {
    name: "pear",
    html: "pear.html",
    sheet_png: "pear-sheet.png",
    body_top: true,
    body: compose::pear_body,
    outline: compose::pear_outline_cells,
    extra_parity: pear_extra_parity,
    extra_html: pear_extra_html,
};

fn apple_extra_parity(_width: usize, _golden: &[[u8; 4]]) {
    assert!((compose::apple_half_width(30) - 14.54842192175071).abs() < 1e-9);
    let view = compose::apple_draw_view("TOP").expect("top view");
    assert_eq!(view.len(), 40 * 40);
    assert!(compose::apple_draw_view("NOPE").is_err());
}

fn grape_extra_parity(_width: usize, _golden: &[[u8; 4]]) {
    for view in ["TOP", "SIDE", "FRONT", "BACK"] {
        let panel = compose::grape_draw_view(view).expect("grape view");
        assert_eq!(panel.len(), 40 * 40);
        assert!(panel.iter().any(|p| *p == [96, 66, 30, 255]), "missing stem in {view}");
        assert!(panel.iter().any(|p| *p == [74, 138, 58, 255]), "missing leaf in {view}");
    }
    assert!(compose::grape_draw_view("NOPE").is_err());
    assert!(compose::grape_berry(20, 16, 20, 16, 6));
    assert!(!compose::grape_berry(0, 0, 20, 16, 6));
    assert!(compose::grape_berry_at(20, 16, true).is_some());
    assert!(compose::grape_berry_at(0, 0, true).is_none());
    assert!(compose::grape_stem(20, 5));
    assert!(compose::grape_leaf(26, 7, true));
    assert_eq!(compose::grape_tone(20, 5, true), [96, 66, 30, 255]);
    assert_eq!(compose::grape_tone(26, 7, true), [74, 138, 58, 255]);
}

fn pear_extra_parity(_width: usize, _golden: &[[u8; 4]]) {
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
}

fn apple_extra_html(_pass: &Value) {}

fn grape_extra_html(pass: &Value) {
    assert_eq!(pass["stem"], true);
    assert_eq!(pass["leaf"], true);
}

fn pear_extra_html(pass: &Value) {
    assert_eq!(pass["stem"], true);
    assert_eq!(pass["leaf"], true);
    assert_eq!(pass["shape"], true, "pear silhouette check failed");
}

fn run_html(root: &Path, preset: &Preset, control: bool) -> (Value, String) {
    let _guard = CHROME_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let stem = preset.name;
    let source = root.join("tests/global").join(preset.html);
    let temp = source.with_file_name(format!(".{stem}-sheet-control-{}.html", std::process::id()));
    let mut cleanup = TempFile(None);
    let path = if control {
        let original = fs::read_to_string(&source).expect("harness source");
        let injected = original.replacen(
            "<head>",
            &format!("<head>\n<script>window.__{stem}Mutate = true;</script>"),
            1,
        );
        fs::write(&temp, injected).expect("control copy");
        cleanup = TempFile(Some(temp.clone()));
        temp.clone()
    } else {
        source
    };
    let chrome = chrome();
    let url = common::file_url(&path);
    let tag = format!("<pre id=\"{stem}-result\">");
    // Chrome occasionally dumps a truncated DOM when the machine is loaded; one retry.
    let mut dom = String::new();
    for attempt in 0..2 {
        let profile = std::env::temp_dir().join(format!(
            "walsy-{stem}-{}-{control}-{attempt}",
            std::process::id()
        ));
        let output = common::chrome_dump(
            &chrome,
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
            output.exited_cleanly(output.stdout.contains(&tag)),
            "chrome exit {:?}: {}",
            output.code,
            output.stderr
        );
        dom = output.stdout;
        if dom.contains(&tag) || attempt == 1 {
            break;
        }
    }
    let start = dom.find(&tag).expect("result missing") + tag.len();
    let end = start + dom[start..].find("</pre>").expect("result close");
    let json = dom[start..end].to_string();
    let value: Value = serde_json::from_str(&json)
        .unwrap_or_else(|error| panic!("bad {stem} JSON {json}: {error}"));
    drop(cleanup);
    (value, json)
}

// A panicking assertion must not leave the injected control copy inside tests/global.
struct TempFile(Option<PathBuf>);

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn sheet_parity(preset: &Preset) {
    let root = repo_root();
    let golden = decode_sheet(&root, preset.sheet_png);
    let (width, height, pixels) = compose::sheet(preset.name).expect("sheet");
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
    (preset.extra_parity)(width, &golden);

    let mut body = [[false; 40]; 40];
    for y in 0..40 {
        for x in 0..40 {
            body[y][x] = (preset.body)(x as i32, y as i32, preset.body_top);
        }
    }
    let cells = (preset.outline)(&body);
    assert!(!cells.is_empty());
    assert!(cells.iter().all(|&(x, y)| !body[y][x]));
    let mut flipped = body;
    flipped[0][0] = !flipped[0][0];
    assert_ne!((preset.outline)(&flipped), cells, "outline control did not change");

    let mut damaged = pixels.clone();
    damaged[20 * width + 20][0] ^= 0xff;
    assert!(mismatches(&pixels, &damaged) > 0, "pixel control not detected");
}

fn html_contract(preset: &Preset) {
    let root = repo_root();
    let html =
        fs::read_to_string(root.join("tests/global").join(preset.html)).expect("harness source");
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
    let (pass, pass_json) = run_html(&root, preset, false);
    println!("PASS JSON: {pass_json}");
    let expected = format!("{}-sheet-html", preset.name);
    assert_eq!(pass["test"].as_str(), Some(expected.as_str()));
    assert_eq!(pass["control"], false);
    assert_eq!(pass["exit"], 0, "positive run failed: {}", pass["violations"]);
    assert_eq!(pass["marker"], true);
    (preset.extra_html)(&pass);
    assert_eq!(pass["transparentGaps"], 3);
    assert_eq!(pass["viewBoxes"], 4);
    assert!(pass["colors"].as_array().expect("colors array").len() <= 8);

    let (fail, fail_json) = run_html(&root, preset, true);
    println!("CONTROL JSON: {fail_json}");
    assert_eq!(fail["control"], true);
    assert_eq!(fail["exit"], 1, "negative control did not fail: {}", fail["violations"]);
    let violations = fail["violations"].as_array().expect("violations array");
    assert!(
        violations.iter().any(|v| v.as_str().unwrap_or("").contains("centre pixel lost")),
        "missing mutation violation: {violations:?}"
    );
}

fn sheet_cost(preset: &Preset) {
    let started = Instant::now();
    for _ in 0..400 {
        black_box(compose::sheet(preset.name).expect("sheet"));
    }
    let micros = started.elapsed().as_secs_f64() * 1e6 / 400.0;
    println!("RUST_US_PER_SHEET {micros:.1}");
    println!("RUST_SHEETS_PER_SEC {:.1}", 1e6 / micros);
    assert!(micros < 10000.0, "sheet cost out of range: {micros:.1} us");
}

#[test]
fn global_t_apple_sheet_parity() {
    sheet_parity(&APPLE);
}

#[test]
fn global_t_grape_sheet_parity() {
    sheet_parity(&GRAPE);
}

#[test]
fn global_t_pear_sheet_parity() {
    sheet_parity(&PEAR);
}

#[test]
fn global_t_apple_html_contract() {
    html_contract(&APPLE);
}

#[test]
fn global_t_grape_html_contract() {
    html_contract(&GRAPE);
}

#[test]
fn global_t_pear_html_contract() {
    html_contract(&PEAR);
}

#[test]
fn global_t_apple_sheet_cost() {
    sheet_cost(&APPLE);
}

#[test]
fn global_t_grape_sheet_cost() {
    sheet_cost(&GRAPE);
}

#[test]
fn global_t_pear_sheet_cost() {
    sheet_cost(&PEAR);
}
