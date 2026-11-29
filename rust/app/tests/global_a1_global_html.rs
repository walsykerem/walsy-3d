use std::fs;
use std::path::{Path, PathBuf};

const LINKS: &[(&str, &str)] = &[
    ("my linkedin", "https://www.linkedin.com/in/kerem-urhan-225870436/"),
    ("github star me", "https://github.com/walsykerem/walsy-3d"),
];
const MARKER: &str = "/*__EMBEDDED_STACK__*/null";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect_html(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["target", "env", ".git"].contains(&name.as_str()) {
                collect_html(&path, out);
            }
        } else if name.ends_with(".html") {
            out.push(path);
        }
    }
}

fn has_link(html: &str, label: &str, url: &str) -> bool {
    let needle = format!("href=\"{url}\"");
    let mut from = 0;
    while let Some(i) = html.get(from..).and_then(|s| s.find(&needle)) {
        let start = from + i;
        let end = html[start..]
            .find("</a>")
            .map(|j| start + j + 4)
            .unwrap_or(html.len());
        if html[start..end].contains(&format!(">{label}<")) {
            return true;
        }
        from = start + needle.len();
        if from >= html.len() {
            break;
        }
    }
    false
}

fn missing_links(html: &str) -> Vec<&'static str> {
    LINKS
        .iter()
        .filter(|(label, url)| !has_link(html, label, url))
        .map(|(_, url)| *url)
        .collect()
}

#[test]
fn every_shipped_html_has_exact_link_pair() {
    let mut files = Vec::new();
    collect_html(&root(), &mut files);
    assert!(files.len() >= 15, "only {} HTML files found", files.len());
    for path in &files {
        let html = fs::read_to_string(path).expect("read HTML");
        let missing = missing_links(&html);
        assert!(missing.is_empty(), "{} missing {missing:?}", path.display());
    }
}

#[test]
fn global_html_set_is_present() {
    let dir = root().join("tests/global");
    for name in [
        "apple-sheet.html",
        "grape.html",
        "pear.html",
        "t04-turntable.html",
        "t05-zoom-anchor.html",
        "t06-slide-scan.html",
        "t08-html-links.html",
    ] {
        let html = fs::read_to_string(dir.join(name)).expect("global HTML");
        assert!(missing_links(&html).is_empty(), "{name}");
        assert!(html.len() > 100, "{name} is empty");
    }
}

#[test]
fn template_marker_appears_once_only_in_template() {
    let template = fs::read_to_string(root().join("rust/scripts-rs/src/viewer.html")).expect("template");
    assert_eq!(template.matches(MARKER).count(), 1);
    assert!(template.contains("const DEG = Math.PI / 180;"));
}

#[test]
fn link_check_has_negative_control() {
    let html = format!("<a href=\"{}\">my linkedin</a>", LINKS[0].1);
    assert_eq!(missing_links(&html), vec![LINKS[1].1]);
    assert_eq!(missing_links(""), vec![LINKS[0].1, LINKS[1].1]);
}
