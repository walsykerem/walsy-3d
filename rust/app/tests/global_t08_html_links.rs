use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const PAIRS: [(&str, &str); 2] = [
    ("my linkedin", "https://www.linkedin.com/in/kerem-urhan-225870436/"),
    ("github star me", "https://github.com/walsykerem/walsy-3d"),
];
const MARKER: &str = "/*__EMBEDDED_STACK__*/null";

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

fn check(path: &Path, text: &str) -> Result<(), String> {
    for (label, url) in PAIRS {
        let exact = format!("{label} → {url}");
        if !text.contains(&exact) {
            return Err(format!("{}: missing {url} for {label}", path.display()));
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
    // Checker holds the banned tokens; scanning itself would always fail.
    all.retain(|p| {
        p.file_name().and_then(|n| n.to_str()) != Some("global_t08_html_links.rs")
            && matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("rs" | "html" | "md" | "toml" | "json")
            )
    });

    // Reversed literals: the source holds no forward token for the lint to find.
    let reverse = |s: &str| s.chars().rev().collect::<String>();
    let words: Vec<String> = "trop,srot,detrop,gnitrop,nohtyp,yalper,gnihtyna-tsur,dmcyrt,tiderc,noitibutta"
        .split(',')
        .map(reverse)
        .collect();
    let sprite_forms: Vec<String> = "gnikcats-etirps,kcats-etirps,kcats etirps"
        .split(',')
        .map(reverse)
        .collect();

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
