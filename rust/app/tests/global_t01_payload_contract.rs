use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

const KEYS: [&str; 9] = [
    "title",
    "slices",
    "sliceWidth",
    "sliceHeight",
    "sheet",
    "top",
    "side",
    "front",
    "back",
];

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-global-t01-{tag}-{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn generate_viewer(dir: &PathBuf) -> String {
    let out = dir.join("slices.png");
    let html_path = dir.join("viewer.html");
    let status = Command::new(env!("CARGO_BIN_EXE_views_to_slices"))
        .arg("--walsy-compose")
        .arg("apple")
        .arg(&out)
        .arg("--walsy-html")
        .arg(&html_path)
        .status()
        .expect("run generator");
    assert!(status.success(), "generator exit {status}");
    assert!(out.is_file(), "strip artifact missing");
    fs::read_to_string(&html_path).expect("read generated viewer")
}

fn embedded(html: &str) -> Value {
    let marker = "const EMBEDDED = ";
    let start = html
        .find(marker)
        .expect("viewer payload assignment missing")
        + marker.len();
    let end = start
        + html[start..]
            .find(";\n")
            .expect("viewer payload terminator missing");
    serde_json::from_str(&html[start..end]).expect("viewer payload JSON invalid")
}

fn contract(html: &str) -> Result<(), String> {
    let payload = embedded(html);
    let map = payload
        .as_object()
        .ok_or_else(|| "payload not object".to_owned())?;

    let expected: BTreeSet<&str> = KEYS.into_iter().collect();
    let actual: BTreeSet<&str> = map.keys().map(String::as_str).collect();
    let missing: Vec<&str> = expected.difference(&actual).copied().collect();
    let extra: Vec<&str> = actual.difference(&expected).copied().collect();
    if !missing.is_empty() || !extra.is_empty() {
        return Err(format!(
            "payload key mismatch: missing={} extra={}",
            missing.join(","),
            extra.join(",")
        ));
    }

    if !html.contains("const data = EMBEDDED || {};") {
        return Err("viewer payload wiring missing".to_owned());
    }

    let title = map["title"].as_str().ok_or("viewer title not string")?;
    if title.is_empty() {
        return Err("viewer title empty".to_owned());
    }
    let _slices = map["slices"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("viewer slices not positive")?;
    let _width = map["sliceWidth"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("viewer sliceWidth not positive")?;
    let _height = map["sliceHeight"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("viewer sliceHeight not positive")?;
    for key in ["sheet", "top", "side", "front", "back"] {
        let uri = map[key]
            .as_str()
            .ok_or_else(|| format!("viewer {key} not string"))?;
        if !uri.starts_with("data:image/png;base64,") {
            return Err(format!("viewer {key} not png data"));
        }
    }
    Ok(())
}

#[test]
fn global_t01_generated_viewer_payload_contract() {
    let dir = temp_dir("pass");
    let html = generate_viewer(&dir);
    contract(&html).expect("generated viewer contract");
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn global_t01_negative_control_renamed_key() {
    let dir = temp_dir("negative");
    let html = generate_viewer(&dir);
    assert!(contract(&html).is_ok(), "fixture must start valid");

    let patched = html.replacen("\"back\":", "\"rear\":", 1);
    assert_ne!(patched, html, "rename did not apply");
    let copy = dir.join("viewer-renamed.html");
    fs::write(&copy, &patched).expect("write patched copy");
    let patched_html = fs::read_to_string(&copy).expect("read patched copy");

    assert_eq!(
        contract(&patched_html).unwrap_err(),
        "payload key mismatch: missing=back extra=rear"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn global_t01_negative_control_zero_slices() {
    let dir = temp_dir("negative-zero");
    let html = generate_viewer(&dir);
    assert!(contract(&html).is_ok(), "fixture must start valid");

    let tag = "\"slices\":";
    let start = html.find(tag).expect("slices field missing") + tag.len();
    let end = start + html[start..].find(',').expect("slices terminator missing");
    let patched = format!("{}0{}", &html[..start], &html[end..]);
    assert_ne!(patched, html, "mutation did not apply");
    let copy = dir.join("viewer-zero.html");
    fs::write(&copy, &patched).expect("write patched copy");
    let patched_html = fs::read_to_string(&copy).expect("read patched copy");
    assert_eq!(
        contract(&patched_html).unwrap_err(),
        "viewer slices not positive"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}

const SHIPPED: [&str; 4] = [
    "examples/dancing-dog/dancing-dog.html",
    "examples/dancing-dog/viewer.html",
    "examples/pear-viewer.html",
    "examples/grape-viewer.html",
];

const TEMPLATE: &str = "rust/scripts-rs/src/viewer.html";

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

fn unbase64(text: &str) -> Vec<u8> {
    fn sextet(b: u8) -> u32 {
        match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a') as u32 + 26,
            b'0'..=b'9' => (b - b'0') as u32 + 52,
            b'+' => 62,
            b'-' => 62,
            b'/' => 63,
            b'_' => 63,
            _ => 0,
        }
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for b in text.bytes() {
        if b == b'=' || b.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | sextet(b);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn image_size(uri: &str, key: &str) -> Result<(u64, u64), String> {
    let body = uri
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| format!("{key} not png data"))?;
    let bytes = unbase64(body);
    // The IHDR chunk always sits first: 8-byte signature, 4-byte length, "IHDR", then w/h.
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return Err(format!("{key} not a PNG"));
    }
    let size = |at: usize| {
        u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as u64
    };
    Ok((size(16), size(20)))
}

/// Every embedded image must be the exact plane it claims to be; a payload whose
/// PNG dimensions disagree with its own slices/sliceWidth/sliceHeight renders garbage.
fn geometry(html: &str) -> Result<(), String> {
    let payload = embedded(html);
    let map = payload.as_object().ok_or("payload not object")?;
    let num = |key: &str| {
        map[key]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("{key} not positive"))
    };
    let slices = num("slices")?;
    let width = num("sliceWidth")?;
    let height = num("sliceHeight")?;
    let expect = |key: &str, w: u64, h: u64| -> Result<(), String> {
        let uri = map[key].as_str().ok_or_else(|| format!("{key} not string"))?;
        let (got_w, got_h) = image_size(uri, key)?;
        if (got_w, got_h) != (w, h) {
            return Err(format!(
                "sheet_width_mismatch: {key} is {got_w} x {got_h} px, payload implies {w} x {h}"
            ));
        }
        Ok(())
    };
    expect("sheet", slices * width, height)?;
    expect("top", width, height)?;
    expect("side", height, slices)?;
    expect("front", width, slices)?;
    expect("back", width, slices)?;
    Ok(())
}

#[test]
fn global_t01_shipped_viewers_png_geometry() {
    for rel in SHIPPED {
        let html = fs::read_to_string(repo(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert!(
            !html.contains("/*__EMBEDDED_STACK__*/null"),
            "{rel}: generated viewer keeps the template marker"
        );
        contract(&html).unwrap_or_else(|e| panic!("{rel}: {e}"));
        geometry(&html).unwrap_or_else(|e| panic!("{rel}: {e}"));
    }
}

#[test]
fn global_t01_shipped_viewer_geometry_negative_control() {
    let rel = SHIPPED[0];
    let html = fs::read_to_string(repo(rel)).expect("read shipped viewer");
    assert!(geometry(&html).is_ok(), "fixture must start valid");

    let marker = "const EMBEDDED = ";
    let start = html.find(marker).expect("payload missing") + marker.len();
    let end = start + html[start..].find(";\n").expect("payload terminator missing");
    let mut payload = embedded(&html);
    let slices = payload["slices"].as_u64().expect("slices");
    payload["slices"] = Value::from(slices + 1);
    let patched = format!(
        "{}{}{}",
        &html[..start],
        serde_json::to_string(&payload).expect("reserialise payload"),
        &html[end..]
    );
    assert_ne!(patched, html, "mutation did not apply");
    let error = geometry(&patched).expect_err("off-by-one slices must break the sheet width");
    assert!(
        error.starts_with("sheet_width_mismatch: sheet "),
        "{error}"
    );
}

// A hostile out-filename must reach the page as data, never as markup: the title
// is JSON-escaped and the payload line carries no raw <, > or &.
#[test]
fn global_t01_embedded_payload_escapes_markup_in_the_title() {
    let dir = temp_dir("escape");
    let out = dir.join("a<b>&c.png");
    let html_path = dir.join("viewer.html");
    let status = Command::new(env!("CARGO_BIN_EXE_views_to_slices"))
        .arg("--walsy-compose")
        .arg("apple")
        .arg(&out)
        .arg("--walsy-html")
        .arg(&html_path)
        .status()
        .expect("run generator");
    assert!(status.success(), "generator exit {status}");
    let html = fs::read_to_string(&html_path).expect("read viewer");
    let marker = "const EMBEDDED = ";
    let start = html.find(marker).expect("payload missing") + marker.len();
    let end = start + html[start..].find(";\n").expect("payload terminator missing");
    let line = &html[start..end];
    assert!(!line.contains('<'), "raw '<' leaked into the payload: {line:.120}");
    assert!(!line.contains('>'), "raw '>' leaked into the payload: {line:.120}");
    assert!(!line.contains('&'), "raw '&' leaked into the payload: {line:.120}");
    assert!(
        !html.contains("</script><script>"),
        "title broke out of the script element"
    );
    assert_eq!(
        embedded(&html)["title"], "a<b>&c",
        "escaped payload must decode back to the real title"
    );
    fs::remove_dir_all(&dir).unwrap();
}

// Cross-check: the test's payload contract, the lint's key table and the MCP tool
// surface must name the same thing, or one of them is silently stale.
#[test]
fn global_t01_lint_payload_keys_and_tool_surface_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lint = fs::read_to_string(root.join("rust/lint-skill/src/main.rs")).expect("read lint source");
    let keys_block = |name: &str| -> String {
        let start = lint.find(&format!("const {name}")).unwrap_or_else(|| panic!("{name}"));
        let open = start + lint[start..].find('[').expect("array open");
        let close = open + lint[open..].find("];").expect("array close");
        lint[open..close].to_string()
    };
    let mut lint_keys: Vec<String> = keys_block("PAYLOAD_KEYS")
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    lint_keys.sort();
    let mut expected: Vec<String> = KEYS.iter().map(|k| k.to_string()).collect();
    expected.sort();
    assert_eq!(lint_keys, expected, "lint PAYLOAD_KEYS drifted from the viewer contract");

    let surface = keys_block("TOOL_SURFACE");
    let mut tools: Vec<String> = surface
        .split('"')
        .skip(1)
        .step_by(2)
        .collect::<Vec<_>>()
        .chunks(2)
        .map(|pair| pair.concat())
        .collect();
    tools.sort();
    assert_eq!(
        tools,
        ["walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer"],
        "exactly four MCP tools"
    );
}

#[test]
fn global_t01_template_is_marker_only() {
    let html = fs::read_to_string(repo(TEMPLATE)).expect("read viewer template");
    assert_eq!(
        html.matches("/*__EMBEDDED_STACK__*/null").count(),
        1,
        "template must carry the payload marker exactly once"
    );
    let marker = "const EMBEDDED = ";
    let start = html.find(marker).expect("template payload slot missing") + marker.len();
    let end = start + html[start..].find(";\n").expect("template terminator missing");
    assert!(
        !html[start..end].trim_start().starts_with('{'),
        "template must stay marker-only, not carry an embedded payload"
    );
}
