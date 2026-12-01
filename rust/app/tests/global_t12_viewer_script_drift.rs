//! Template ↔ shipped-viewer script drift guard.
//!
//! The three shipped viewers under `examples/` are generated output: the
//! generator (`build_html_viewer` in rust/scripts-rs/src/engine.rs) copies the
//! `<script>` section from `rust/scripts-rs/src/viewer.html` verbatim. Any
//! hand-edit of a shipped viewer's script would drift from the template and
//! silently skip future template fixes, so fail CI on the first differing line.
use std::path::{Path, PathBuf};

const TEMPLATE: &str = "rust/scripts-rs/src/viewer.html";
const VIEWERS: [&str; 3] = [
    "examples/dancing-dog/viewer.html",
    "examples/grape-viewer.html",
    "examples/pear-viewer.html",
];
// The template's payload line and a generated viewer's payload line differ; both
// are normalised to this so only real script drift is reported.
const EMBEDDED_LINE: &str = "const EMBEDDED = /*__EMBEDDED_STACK__*/null;";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The `const EMBEDDED = ...` line is the one sanctioned per-artifact difference.
fn normalise(line: &str) -> String {
    if line.starts_with("const EMBEDDED = ") {
        EMBEDDED_LINE.to_string()
    } else {
        line.to_string()
    }
}

struct Section {
    /// 1-based line number in the file where the script section starts.
    offset: usize,
    lines: Vec<String>,
}

fn script_section(html: &str) -> Section {
    let open = html.find("<script>").expect("open <script>") + "<script>".len();
    let close = html[open..].find("</script>").expect("close </script>") + open;
    let body = &html[open..close];
    Section {
        offset: html[..open].matches('\n').count(),
        lines: body.split('\n').map(normalise).collect(),
    }
}

#[test]
fn shipped_viewers_match_template_script() {
    let template = script_section(&read(TEMPLATE));
    for rel in VIEWERS {
        let viewer = script_section(&read(rel));
        assert_eq!(
            viewer.lines.len(),
            template.lines.len(),
            "{rel}: script has {} lines, template has {}",
            viewer.lines.len(),
            template.lines.len()
        );
        for (i, (got, want)) in viewer.lines.iter().zip(&template.lines).enumerate() {
            assert_eq!(
                got,
                want,
                "{rel} drift at line {} (script line {}):\n  viewer  : {got}\n  template: {want}",
                viewer.offset + i + 1,
                i + 1
            );
        }
    }
}
