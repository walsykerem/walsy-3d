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
            if !["target", "env", ".git", "node_modules"].contains(&name.as_str()) {
                collect_html(&path, out);
            }
        } else if name.ends_with(".html") {
            out.push(path);
        }
    }
}

fn anchor_text(slice: &str) -> String {
    // Drop markup so `<a href="…"><span>label</span></a>` reads as its visible text.
    let mut out = String::new();
    let mut in_tag = false;
    for c in slice.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn label_visible(text: &str, label: &str) -> bool {
    // The label must stand alone: `my linkedinXYZ` must not satisfy `my linkedin`.
    text.match_indices(label).any(|(i, _)| {
        let before = text[..i].chars().last();
        let after = text[i + label.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric())
            && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

fn has_link(html: &str, label: &str, url: &str) -> bool {
    let needle = format!("href=\"{url}\"");
    let mut from = 0;
    while let Some(i) = html.get(from..).and_then(|s| s.find(&needle)) {
        let start = from + i;
        let rest = &html[start + needle.len()..];
        if let Some(gt) = rest.find('>') {
            let body = &rest[gt + 1..];
            let end = body.find("</a>").unwrap_or(body.len());
            if label_visible(&anchor_text(&body[..end]), label) {
                return true;
            }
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

fn global_html_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .expect("tests/global dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "html"))
        .collect();
    files.sort();
    files
}

#[test]
fn global_html_set_is_present() {
    let dir = root().join("tests/global");
    let files = global_html_files(&dir);
    assert!(files.len() >= 10, "only {} global HTML files", files.len());
    for path in &files {
        let html = fs::read_to_string(path).expect("global HTML");
        assert!(missing_links(&html).is_empty(), "{}", path.display());
        assert!(html.len() > 100, "{} is empty", path.display());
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
    let swapped = format!(
        "<a href=\"{}\">wrong label</a><a href=\"wrong\">{}</a>",
        LINKS[0].1, LINKS[0].0
    );
    assert_eq!(missing_links(&swapped), vec![LINKS[0].1, LINKS[1].1]);
    // A tagged anchor body still exposes the visible label (shipped span form).
    let span = format!(
        "<a href=\"{}\" title=\"x\">my linkedin<span> → {}</span></a><a href=\"{}\">github star me</a>",
        LINKS[0].1, LINKS[0].1, LINKS[1].1
    );
    assert!(missing_links(&span).is_empty(), "tagged anchor body must match: {span}");
    // A glued suffix must not satisfy the label.
    let glued = format!(
        "<a href=\"{}\">my linkedinXYZ</a><a href=\"{}\">github star me</a>",
        LINKS[0].1, LINKS[1].1
    );
    assert_eq!(missing_links(&glued), vec![LINKS[0].1]);
}
