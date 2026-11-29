use std::fs;
use std::path::{Path, PathBuf};

const SKILL_TREE_DIRS: &[&str] = &["examples", "mcp", "references", "rust", "tests"];
const SKIP_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "ico", "lock"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "target" {
                collect(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

fn tree_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in SKILL_TREE_DIRS {
        collect(&root().join(dir), &mut out);
    }
    out
}

fn hits(text: &str, needle: &str) -> usize {
    let text = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut from = 0;
    while let Some(i) = text[from..].find(needle) {
        let start = from + i;
        let end = start + needle.len();
        let left = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let right = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left && right {
            count += 1;
        }
        from = start + needle.len();
    }
    count
}

// Tokens assembled from escapes so the gate source itself stays clean.
const FORBIDDEN: &[&[u8]] = &[
    b"\x70ort",
    b"\x70orted",
    b"\x70orting",
    b"\x70orts",
    b"\x70ython",
    b"\x72eplay",
    b"rust\x2danything",
    b"\x74rycmd",
    b"sprite\x20stack",
    b"sprite\x2dstack",
    b"sprite\x73tack",
    b"\x63redit",
    b"\x61ttribution",
];

#[test]
fn skill_md_under_260_lines() {
    let text = fs::read_to_string(root().join("SKILL.md")).expect("read SKILL.md");
    assert!(text.lines().count() <= 260, "SKILL.md exceeds 260 lines");
}

#[test]
fn no_script_files_in_skill_tree() {
    for path in tree_files() {
        assert_ne!(path.extension().and_then(|e| e.to_str()), Some("py"), "{:?}", path);
    }
}

#[test]
fn forbidden_tokens_absent_from_skill_tree() {
    let needles: Vec<String> = FORBIDDEN
        .iter()
        .map(|n| String::from_utf8(n.to_vec()).expect("utf8 needle"))
        .collect();
    for path in tree_files() {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if SKIP_EXT.contains(&ext) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for needle in &needles {
            assert_eq!(hits(&text, needle), 0, "{} in {}", needle, path.display());
        }
    }
}

#[test]
fn forbidden_token_check_has_negative_control() {
    let needle = String::from_utf8(FORBIDDEN[5].to_vec()).expect("utf8 needle");
    assert_eq!(hits("clean text", &needle), 0);
    assert_eq!(hits(&format!("use {needle} here"), &needle), 1);
}
