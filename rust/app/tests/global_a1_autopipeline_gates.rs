use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source() -> String {
    fs::read_to_string(root().join("rust/app/src/units/scripts.rs")).expect("read scripts.rs")
}

fn global_rs_tests() -> Vec<String> {
    let mut out = Vec::new();
    let rust_dir = root().join("rust");
    for crate_dir in fs::read_dir(&rust_dir).expect("rust dir").flatten() {
        let tests = crate_dir.path().join("tests");
        let Ok(entries) = fs::read_dir(tests) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("global_t") && name.ends_with(".rs") {
                out.push(name.trim_end_matches(".rs").to_string());
            }
        }
    }
    out.sort();
    out
}

fn missing_entries(src: &str, names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|n| !src.contains(&format!("\"{n}\"")))
        .cloned()
        .collect()
}

#[test]
fn autopipeline_runs_check_and_verify_gates() {
    let src = source();
    assert!(src.contains("fn lint_gate("));
    assert!(src.contains("for mode in [\"check\", \"verify\"]"));
    assert!(src.contains("lint-{mode}.log"));
    assert!(src.contains("µs/check"));
}

#[test]
fn autopipeline_records_negative_control_and_tests() {
    let src = source();
    assert!(src.contains("negative_control("));
    assert!(src.contains("pipeline_tests(&dir)"));
    assert!(src.contains("pipeline_test_count()"));
    assert!(!src.contains("× 12"));
}

#[test]
fn mcp_global_test_is_in_the_chain() {
    let src = source();
    assert!(src.contains("global_t11_mcp_protocol"));
    assert!(src.contains("rust/mcp/Cargo.toml"));
    assert!(src.contains("MCP_PIPELINE_TESTS"));
    assert!(src.contains("global_t09_lint_negative"));
    assert!(src.contains("rust/lint-skill/Cargo.toml"));
}

#[test]
fn every_global_rs_test_is_in_the_chain() {
    let names = global_rs_tests();
    assert!(names.len() >= 12);
    assert!(missing_entries(&source(), &names).is_empty());
    let skill = fs::read_to_string(root().join("SKILL.md")).expect("read SKILL.md");
    assert!(skill.contains("tests/global/*.html"));
    assert!(skill.contains("rust/*/tests/global_t*.rs"));
    assert!(skill.contains("negatif kontrol"));
}

#[test]
fn chain_check_has_negative_control() {
    let names = vec!["present".to_string(), "absent".to_string()];
    assert_eq!(missing_entries("\"present\"", &names), vec!["absent"]);
    assert_eq!(missing_entries("\"\"", &names), names);
}
