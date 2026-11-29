use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source() -> String {
    fs::read_to_string(root().join("rust/app/src/units/scripts.rs")).expect("read scripts.rs")
}

fn declared_tests(src: &str) -> Vec<String> {
    let start = src.find("const PIPELINE_TESTS").expect("PIPELINE_TESTS declaration");
    let open = start + src[start..].find('[').expect("array open");
    let close = open + src[open..].find("];").expect("array close");
    src[open + 1..close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn test_files() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root().join("rust/app/tests"))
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

#[test]
fn pipeline_index_covers_every_test_file() {
    let mut declared = declared_tests(&source());
    declared.sort();
    let files = test_files();
    assert!(!files.is_empty());
    assert!(mismatches(&declared, &files).is_empty());
}

#[test]
fn pipeline_index_has_unique_entries() {
    let mut declared = declared_tests(&source());
    declared.sort();
    let unique: std::collections::BTreeSet<&String> = declared.iter().collect();
    assert_eq!(declared.len(), unique.len());
}

#[test]
fn failure_row_uses_declared_count() {
    let src = source();
    assert!(!src.contains("× 12"), "stale hard-coded test count");
    assert!(src.contains("PIPELINE_TESTS.len()"));
}

#[test]
fn mismatch_check_catches_stale_index() {
    let files = vec!["a".to_string(), "b".to_string()];
    assert!(mismatches(&files, &files).is_empty());
    assert_eq!(mismatches(&["a".into(), "x".into()], &files), vec!["no file for x", "no entry for b"]);
}
