use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a2-max-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(dir: &PathBuf, count: &str) -> Output {
    Command::new(BIN)
        .args([
            "--walsy-compose",
            "apple",
            dir.join("slices.png").to_str().unwrap(),
            "--walsy-slices",
            count,
            "--walsy-html",
            dir.join("viewer.html").to_str().unwrap(),
        ])
        .output()
        .expect("carve binary must run")
}

fn payload(dir: &PathBuf) -> Value {
    let html = fs::read_to_string(dir.join("viewer.html")).unwrap();
    let line = html
        .lines()
        .find(|line| line.starts_with("const EMBEDDED = "))
        .expect("embedded payload line");
    serde_json::from_str(line.trim_start_matches("const EMBEDDED = ").trim_end_matches(';'))
        .expect("payload JSON")
}

#[test]
fn global_a2_max_slice_count_carves_all_layers() {
    let dir = temp_dir("positive");
    let out = run(&dir, "128");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let payload = payload(&dir);
    assert_eq!(payload["slices"], 128);
    assert_eq!(payload["sliceWidth"], 119);
    assert_eq!(payload["sliceHeight"], 125);
    let bytes = fs::read(dir.join("slices.png")).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR", "IHDR chunk");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap()) as usize;
    assert_eq!((width, height), (128 * 119, 125));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_one_over_max_is_rejected_with_exact_message() {
    let dir = temp_dir("negative");
    let out = run(&dir, "129");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).ends_with(
            "views_to_slices: error: argument --walsy-slices: out of range: '129' (max 128)\n"
        )
    );
    assert!(!dir.join("slices.png").exists(), "no strip on rejected count");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn global_a2_generated_viewer_has_links_and_no_template_marker() {
    let dir = temp_dir("viewer-links");
    let out = run(&dir, "128");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let html = fs::read_to_string(dir.join("viewer.html")).unwrap();
    assert_eq!(
        html.matches("/*__EMBEDDED_STACK__*/null").count(),
        0,
        "generated viewer must not keep the template marker"
    );
    assert_eq!(
        html.lines().filter(|line| line.starts_with("const EMBEDDED = ")).count(),
        1,
        "generated viewer must carry one embedded payload"
    );
    for (url, label) in [
        ("https://www.linkedin.com/in/kerem-urhan-225870436/", "my linkedin"),
        ("https://github.com/walsykerem/walsy-3d", "github star me"),
    ] {
        let href = format!("href=\"{url}\"");
        let tail = format!(">{label}</a>");
        let linked = html.match_indices(&href).any(|(i, _)| {
            let rest = &html[i + href.len()..];
            rest.find('>').is_some_and(|j| rest[j..].starts_with(&tail))
        });
        assert!(linked, "missing {label} anchor for {url}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
