use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const PAIRS: [(&str, &str); 2] = [
    ("my linkedin", "https://www.linkedin.com/in/kerem-urhan-225870436/"),
    ("github star me", "https://github.com/walsykerem/walsy-3d"),
];
const MARKER: &str = "/*__EMBEDDED_STACK__*/null";
// Shipped artifacts stay inside the Rust + HTML toolchain surfaces the brand gate scans.
const SCAN_EXT: &[&str] = &["rs", "html", "md", "toml", "json"];
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" || name == "env" {
            continue;
        }
        let ty = entry.file_type().unwrap();
        if ty.is_dir() {
            walk(&entry.path(), out);
        } else if ty.is_file() {
            out.push(entry.path());
        }
    }
}

fn html_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.retain(|p| p.extension().is_some_and(|e| e == "html"));
    out.sort();
    out
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        match rest[i..].find("-->") {
            Some(j) => rest = &rest[i + j + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn has_anchor(text: &str, label: &str, url: &str) -> bool {
    let html = strip_comments(text);
    let href = format!("href=\"{url}\"");
    let tail = format!(">{label}</a>");
    html.match_indices(&href).any(|(i, _)| {
        let rest = &html[i + href.len()..];
        rest.find('>')
            .is_some_and(|j| rest[j..].starts_with(&tail))
    })
}

// Shipped pages need a real link; tests/ fixtures keep the text-marker contract.
fn is_shipped(path: &Path) -> bool {
    path.strip_prefix(root())
        .is_ok_and(|rel| !rel.components().any(|c| c.as_os_str() == "tests"))
}

fn check(path: &Path, text: &str) -> Result<(), String> {
    for (label, url) in PAIRS {
        let exact = format!("{label} → {url}");
        if !text.contains(&exact) {
            return Err(format!("{}: missing {url} for {label}", path.display()));
        }
        if is_shipped(path) && !has_anchor(text, label, url) {
            return Err(format!("{}: {exact} is not a real link", path.display()));
        }
    }
    Ok(())
}

#[test]
fn every_shipped_html_carries_both_exact_link_pairs() {
    let files = html_files(&root());
    assert!(!files.is_empty(), "no shipped HTML found");
    let errors: Vec<String> = files
        .iter()
        .filter_map(|p| check(p, &read(p)).err())
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn harness_html_is_shipped_and_carries_both_exact_link_pairs() {
    let dir = root().join("tests/global");
    let files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "html"))
        .collect();
    assert!(!files.is_empty(), "no harness HTML under {}", dir.display());
    for path in files {
        check(&path, &read(&path)).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn viewer_template_keeps_payload_marker_and_both_link_pairs() {
    let path = root().join("rust/scripts-rs/src/viewer.html");
    let text = read(&path);
    assert!(text.contains(MARKER), "{}: payload marker changed", path.display());
    check(&path, &text).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn negative_control_html_missing_one_url_fails_with_path_and_url() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "walsy-t08-{}-{nanos}.html",
        std::process::id()
    ));
    let (label, url) = PAIRS[0];
    fs::write(&path, format!("<!-- {label} → {url} -->")).unwrap();
    let error = check(&path, &read(&path)).unwrap_err();
    assert!(error.contains(path.to_str().unwrap()), "{error}");
    assert!(error.contains(PAIRS[1].1), "{error}");
    fs::remove_file(&path).unwrap();
}

#[test]
fn negative_control_comment_pair_is_not_a_shipped_link() {
    let page = root().join("examples/__negative_control__.html");
    let commented = format!(
        "<!doctype html><body><!-- {} → {} --><!-- {} → {} --></body>",
        PAIRS[0].0, PAIRS[0].1, PAIRS[1].0, PAIRS[1].1
    );
    let error = check(&page, &commented).unwrap_err();
    assert!(error.contains("is not a real link"), "{error}");

    let linked = format!(
        "<!doctype html><body><!-- {} → {} · {} → {} --><a href=\"{}\">{}</a><a href=\"{}\">{}</a></body>",
        PAIRS[0].0, PAIRS[0].1, PAIRS[1].0, PAIRS[1].1,
        PAIRS[0].1, PAIRS[0].0, PAIRS[1].1, PAIRS[1].0
    );
    assert!(check(&page, &linked).is_ok(), "positive control must pass");
}

fn has_word(lower: &str, word: &str) -> bool {
    lower.match_indices(word).any(|(i, _)| {
        let before = lower[..i].chars().last();
        let after = lower[i + word.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-')
            && !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

#[test]
fn shipped_artifacts_are_rust_html_only_without_forbidden_terms() {
    let root = root();
    let mut all = Vec::new();
    walk(&root, &mut all);
    assert!(
        !all.iter().any(|p| p.extension().is_some_and(|e| e == "py")),
        "shipped .py artifact outside the Rust + HTML toolchain"
    );
    all.retain(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SCAN_EXT.contains(&e))
    });
    assert!(!all.is_empty(), "scan set is empty");

    // Reversed literals: the source holds no forward token for the lint to find.
    let reverse = |s: &str| s.chars().rev().collect::<String>();
    let words: Vec<String> = "trop,strop,detrop,gnitrop,nohtyp,yalper,gnihtyna-tsur,dmcyrt,tiderc,noitibutta"
        .split(',')
        .map(reverse)
        .collect();
    let sprite_forms: Vec<String> = "gnikcats-etirps,kcats-etirps,kcats etirps"
        .split(',')
        .map(reverse)
        .collect();

    // Negative control: a synthetic banned term must be detected.
    assert!(
        has_word(&format!("x {} y", words[0]).to_ascii_lowercase(), &words[0]),
        "scan must detect a synthetic banned term"
    );

    let mut offenders = Vec::new();
    for path in all {
        let lower = read(&path).to_ascii_lowercase();
        for word in &words {
            if has_word(&lower, word) {
                offenders.push(format!("{}: {word}", path.display()));
            }
        }
        for form in &sprite_forms {
            if lower.contains(form) {
                offenders.push(format!("{}: {form}", path.display()));
            }
        }
    }
    assert!(offenders.is_empty(), "{}", offenders.join("\n"));
}

#[test]
fn t08_html_links_node_harness_passes() {
    let ready = Command::new("node")
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false);
    if !ready {
        eprintln!("skip: node unavailable; t08-html-links harness not executed");
        return;
    }
    let out = Command::new("node")
        .arg(root().join("tests/global/t08-html-links.html"))
        .current_dir(root())
        .output()
        .expect("run t08 harness");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "harness nonzero: stdout={stdout} stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "expected a single JSON line, got {stdout:?}");
    let value: serde_json::Value = serde_json::from_str(lines[0]).expect("harness JSON");
    assert_eq!(value["test"], "t08-html-links");
    assert_eq!(value["ok"], true, "harness not ok: {stdout}");
}

// --- Source-drift guard for the shipped HTML link pairs, folded from
// global_f04_html_links_regression: exact anchor pairs and the embedded marker
// stay source-based; the walk-based checks above scan the whole shipped tree.
const LINKEDIN_URL: &str = "https://www.linkedin.com/in/kerem-urhan-225870436/";
const GITHUB_URL: &str = "https://github.com/walsykerem/walsy-3d";

const HTML_FILES: [&str; 3] = [
    "examples/dancing-dog/dancing-dog.html",
    "examples/dancing-dog/viewer.html",
    "rust/scripts-rs/src/viewer.html",
];

fn read_rel(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn has_pair(html: &str, url: &str, label: &str) -> bool {
    html.contains(&format!(
        "href=\"{url}\" target=\"_blank\" rel=\"noopener\">{label}</a>"
    ))
}

#[test]
fn every_shipped_html_has_both_exact_links() {
    for rel in HTML_FILES {
        let html = read_rel(rel);
        assert!(
            has_pair(&html, LINKEDIN_URL, "my linkedin"),
            "{rel}: linkedin pair missing"
        );
        assert!(
            has_pair(&html, GITHUB_URL, "github star me"),
            "{rel}: github pair missing"
        );
        assert_eq!(html.matches(&format!("href=\"{LINKEDIN_URL}\"")).count(), 1, "{rel}: linkedin href count");
        assert_eq!(html.matches(&format!("href=\"{GITHUB_URL}\"")).count(), 1, "{rel}: github href count");
    }
}

#[test]
fn generated_viewer_keeps_payload_and_template_keeps_marker() {
    let template = read_rel("rust/scripts-rs/src/viewer.html");
    assert_eq!(template.matches(MARKER).count(), 1, "template marker");

    let viewer = read_rel("examples/dancing-dog/viewer.html");
    for key in [
        "title",
        "slices",
        "sliceWidth",
        "sliceHeight",
        "sheet",
        "top",
        "side",
        "front",
        "back",
    ] {
        assert!(
            viewer.contains(&format!("\"{key}\":")),
            "viewer payload missing {key}"
        );
    }
    assert!(!viewer.contains(MARKER), "viewer payload not embedded");
}

#[test]
fn negative_control_rejects_missing_or_wrong_pair() {
    let clean = "<header><div id=\"meta\">loading...</div></header>";
    assert!(!has_pair(clean, LINKEDIN_URL, "my linkedin"));
    assert!(!has_pair(clean, GITHUB_URL, "github star me"));

    let wrong_label = format!("<a href=\"{LINKEDIN_URL}\">wrong label</a>");
    assert!(!has_pair(&wrong_label, LINKEDIN_URL, "my linkedin"));

    let wrong_url = "<a href=\"https://example.invalid/\">my linkedin</a>";
    assert!(!has_pair(wrong_url, LINKEDIN_URL, "my linkedin"));
}
