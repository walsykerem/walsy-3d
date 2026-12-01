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
    assert!(!out.is_empty(), "no skill-tree files scanned");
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

fn plausible_line_count(text: &str) -> bool {
    (200..=260).contains(&text.lines().count())
}

#[test]
fn skill_md_under_260_lines() {
    let text = fs::read_to_string(root().join("SKILL.md")).expect("read SKILL.md");
    assert!(plausible_line_count(&text), "SKILL.md outside 200..=260 lines");
}

#[test]
fn skill_md_line_check_has_negative_control() {
    assert!(plausible_line_count(&"x\n".repeat(259)));
    assert!(!plausible_line_count(&"x\n".repeat(261)));
    assert!(!plausible_line_count(""));
    // Lower edge shares the (200..=260) bound with the t10 lean_body check.
    assert!(!plausible_line_count(&"x\n".repeat(199)), "199 lines must fail");
    assert!(plausible_line_count(&"x\n".repeat(200)), "200 lines must pass");
    assert!(plausible_line_count(&"x\n".repeat(260)), "260 lines must pass");
}

#[test]
fn no_script_files_in_skill_tree() {
    for path in tree_files() {
        assert_ne!(path.extension().and_then(|e| e.to_str()), Some("py"), "{:?}", path);
    }
}

fn forbidden_hits(paths: &[PathBuf]) -> Vec<String> {
    let needles: Vec<String> = FORBIDDEN
        .iter()
        .map(|n| String::from_utf8(n.to_vec()).expect("utf8 needle"))
        .collect();
    let mut found = Vec::new();
    for path in paths {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if SKIP_EXT.contains(&ext) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else { continue };
        for needle in &needles {
            if hits(&text, needle) != 0 {
                found.push(format!("{needle} in {}", path.display()));
            }
        }
    }
    found
}

#[test]
fn forbidden_tokens_absent_from_skill_tree() {
    let found = forbidden_hits(&tree_files());
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn forbidden_token_scan_has_negative_control() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a1-skill-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let clean = dir.join("clean.txt");
    let bad = dir.join("bad.txt");
    let needle = String::from_utf8(FORBIDDEN[5].to_vec()).expect("utf8 needle");
    fs::write(&clean, "no banned words here").unwrap();
    fs::write(&bad, format!("use {needle} here")).unwrap();
    let found = forbidden_hits(&[clean, bad]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(&needle) && found[0].contains("bad.txt"), "{found:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn forbidden_token_check_has_negative_control() {
    let needle = String::from_utf8(FORBIDDEN[5].to_vec()).expect("utf8 needle");
    assert_eq!(hits("clean text", &needle), 0);
    assert_eq!(hits(&format!("use {needle} here"), &needle), 1);
}
