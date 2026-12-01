use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source() -> String {
    fs::read_to_string(root().join("rust/app/src/units/scripts.rs")).expect("read scripts.rs")
}

fn declared_in(src: &str, name: &str) -> Vec<String> {
    let marker = format!("const {name}");
    let start = src.find(&marker).unwrap_or_else(|| panic!("{name} declaration"));
    let open = start + src[start..].find('[').expect("array open");
    let close = open + src[open..].find("];").expect("array close");
    src[open + 1..close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn suite_counts(src: &str) -> (usize, usize, usize) {
    (
        declared_in(src, "PIPELINE_TESTS").len(),
        declared_in(src, "MCP_PIPELINE_TESTS").len(),
        declared_in(src, "LINT_PIPELINE_TESTS").len(),
    )
}

fn test_files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("tests dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".rs"))
        .map(|n| n.trim_end_matches(".rs").to_string())
        .collect();
    names.sort();
    names
}

fn mismatches(declared: &[String], files: &[String]) -> Vec<String> {
    let mut out: Vec<String> = declared
        .iter()
        .filter(|n| !files.contains(n))
        .map(|n| format!("no file for {n}"))
        .collect();
    out.extend(
        files
            .iter()
            .filter(|n| !declared.contains(n))
            .map(|n| format!("no entry for {n}")),
    );
    out
}

fn test_files() -> Vec<String> {
    test_files_in(&root().join("rust/app/tests"))
}

fn stale_count(text: &str) -> bool {
    text.split("× ").nth(1).is_some_and(|tail| {
        tail.trim_start().chars().next().is_some_and(|c| c.is_ascii_digit())
    })
}

#[test]
fn pipeline_index_covers_every_test_file() {
    let mut declared = declared_in(&source(), "PIPELINE_TESTS");
    declared.sort();
    let files = test_files();
    assert!(!files.is_empty());
    assert!(mismatches(&declared, &files).is_empty());
}

#[test]
fn pipeline_index_has_unique_entries() {
    let mut declared = declared_in(&source(), "PIPELINE_TESTS");
    declared.sort();
    let unique: std::collections::BTreeSet<&String> = declared.iter().collect();
    assert_eq!(declared.len(), unique.len());
}

#[test]
fn pipeline_index_has_30_suites_across_three_crates() {
    let counts = suite_counts(&source());
    assert_eq!(counts, (28, 1, 1));
    assert_eq!(counts.0 + counts.1 + counts.2, 30);
}

#[test]
fn suite_count_check_has_negative_control() {
    let fake = "const PIPELINE_TESTS: [&str; 2] = [\"a\", \"b\"];\n\
                const MCP_PIPELINE_TESTS: [&str; 1] = [\"c\"];\n\
                const LINT_PIPELINE_TESTS: [&str; 1] = [\"d\"];";
    assert_eq!(suite_counts(fake), (2, 1, 1));
    assert_ne!(suite_counts(fake), (26, 1, 1));
}

#[test]
fn failure_row_uses_declared_count() {
    let src = source();
    assert!(!src.contains("× 12"), "stale hard-coded test count");
    assert!(!src.lines().any(stale_count), "hard-coded test count in report row");
    assert!(src.contains("PIPELINE_TESTS.len()"));
    assert!(src.contains("× {count}"));
    assert!(src.matches("pipeline_test_count()").count() >= 2);
}

#[test]
fn stale_count_check_has_negative_control() {
    assert!(stale_count("cargo test --offline -q --test × 12"));
    assert!(!stale_count("cargo test --offline -q --test × {count}"));
}

#[test]
fn mismatch_check_catches_stale_index() {
    let files = vec!["a".to_string(), "b".to_string()];
    assert!(mismatches(&files, &files).is_empty());
    assert_eq!(mismatches(&["a".into(), "x".into()], &files), vec!["no file for x", "no entry for b"]);
}

#[test]
fn file_discovery_catches_extra_test_file() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("walsy-a1-index-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.rs"), "").unwrap();
    fs::write(dir.join("extra.rs"), "").unwrap();
    let found = test_files_in(&dir);
    assert_eq!(found, vec!["a", "extra"]);
    assert_eq!(
        mismatches(&["a".to_string(), "gone".to_string()], &found),
        vec!["no file for gone", "no entry for extra"]
    );
    fs::remove_dir_all(&dir).unwrap();
}
