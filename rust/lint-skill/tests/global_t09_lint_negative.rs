use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

// Full valid skill: every token the real `lint-skill check` requires.
const VALID: &str = "\
---
name: walsy-3d
description: Build fake-3D rotatable pixel art from PNG slices.
allowed-tools: walsy_carve, walsy_lint, walsy_preview, walsy_viewer
disable-model-invocation: true
---
## Negative scope
limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road.

## Goal and Gate
entry gate then exit gate. Do not begin with project scaffolding or tool installation.

### Artifact chain
BRIEF.md then specs.json then PLAN.md then src/outputs/

### Keep scope exact
Keep scope exact.

## Creator editing boundary
between walsy:user-begin and walsy:user-end.

## Done when
done when 1
Done when 2
DONE WHEN 3
done when 4
early exit; discount gate; cheap probe; cost visibility; Trust results, not logs; no re-runs: do not re-run a passing gate; platform trap: HiDPI; false positive; lint Cargo.toml: rust/lint-skill/Cargo.toml; lint source: rust/lint-skill/src/main.rs; Rust + HTML only; walsy flag prefix: --walsy-; rotation pivot: (w - 1) * 0.5; Math.round; imageSmoothingEnabled.

### Early exit and discount gates
Early exit and discount gate.

Programmatic output contracts tied to test/verify: remove format/resolution/file residue.

## Delivery checklist
| # | Item | Enforced by |
| --- | --- | --- |
| 1 | Goal + Gate | `## Goal and Gate` |
| 2 | No setup-first start | `do not begin with project scaffolding` |
| 3 | Fixed artifact chain + filename contract | `### Artifact chain` |
| 4 | Clean format/resolution/file-remnant structure | `remove format/resolution/file residue` |
| 5 | Keep scope exact for borrowed workflows | `### Keep scope exact` |
| 6 | Creator editing boundary | `## Creator editing boundary` |
| 7 | Pre-approved frontmatter, tool-surface limit | `disable-model-invocation: true` |
| 8 | Negative scope and boundaries at top | `## Negative scope` |
| 9 | Observable done-when per step | `## Done when` |
| 10 | Early-exit and discount gates | `### Early exit and discount gates` |
| 11 | Programmatic output contracts tied to test/verify | `Programmatic output contracts` |
| 12 | One-job, high-trigger description | `Build fake-3D rotatable pixel art` |
| 13 | Lean body, flexible exploration, no ceremony | `add no ceremonial scaffolding` |
| 14 | Platform traps + false positives | `### Traps and false positives` |
| 15 | Cheap probes first; approval before expensive work | `### Cheap probes` |
| 16 | Trust results, not logs | `Trust results, not logs` |
| 17 | Avoid needless re-runs | `re-run a passing gate` |
| 18 | Cost and spend visibility | `Cost visibility` |
| 19 | Self-auditing lint script inside the skill | `cargo run --offline --quiet --manifest-path rust/lint-skill/Cargo.toml -- check` |

Test dosyalarından mutlaka test et: `tests/global/*.html` ve `rust/*/tests/global_t*.rs` dosyaları `check`/`verify` öncesinde çalıştırılır; negatif kontrol sonucu raporlanır.
";

const ALL_TOOLS: [&str; 4] = ["walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer"];
static SEQ: AtomicU64 = AtomicU64::new(0);

fn with_line(text: &str, prefix: &str, line: &str) -> String {
    let mut out = text
        .lines()
        .map(|l| if l.starts_with(prefix) { line } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

fn temp_skill_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "walsy-lint-t09-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn check_dir(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg("--skill-md")
        .arg(dir.join("SKILL.md"))
        .output()
        .unwrap()
}

fn run_with(text: &str, files: &[(&str, &str)]) -> Output {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), text).unwrap();
    for (rel, body) in files {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let out = check_dir(&dir);
    let _ = fs::remove_dir_all(dir);
    out
}

fn run(text: &str) -> Output {
    run_with(text, &[])
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn valid_skill_passes_real_check() {
    let out = run(VALID);
    assert_eq!(stdout(&out), "CHECK PASS\n");
}

#[test]
fn each_missing_required_tool_fails_with_exact_error() {
    for dropped in ALL_TOOLS {
        let kept: Vec<&str> = ALL_TOOLS.iter().copied().filter(|t| *t != dropped).collect();
        let line = format!("allowed-tools: {}", kept.join(", "));
        let out = run(&with_line(
            VALID,
            "allowed-tools:",
            &line,
        ));
        assert!(!out.status.success(), "missing {dropped} passed");
        let expected = format!("- frontmatter: tool surface {dropped}");
        assert!(
            stdout(&out).lines().any(|l| l == expected),
            "missing {dropped}: {}",
            stdout(&out)
        );
    }
}

#[test]
fn banned_legacy_name_fails() {
    let name = ["walsy", "_wor", "ld"].concat();
    let line = format!("limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road. Banned legacy name: {name}.");
    let out = run(&with_line(VALID, "limits:", &line));
    assert!(!out.status.success());
    assert!(
        stdout(&out).lines().any(|l| l.ends_with(": walsy|_wor|ld")),
        "{}",
        stdout(&out)
    );
}

#[test]
fn banned_provenance_sentence_fails() {
    let phrase = ["Attri", "bution", ": deri", "ved from ", "Pyt", "hon."].concat();
    let line = format!("limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road. {phrase}");
    let out = run(&with_line(VALID, "limits:", &line));
    assert!(!out.status.success());
    let text = stdout(&out);
    for token in [": attri|bution", ": deri|ved from", ": pyt|hon"] {
        assert!(text.lines().any(|l| l.ends_with(token)), "missing {token}: {text}");
    }
}

#[test]
fn word_boundary_non_hits_pass() {
    // `road.` is text; banned fragments embedded in longer words are not whole words.
    let embedded = format!("{}view", ["walsy", "_wor", "ld"].concat());
    let line = format!("limits: road. nearby roadmap {embedded}.");
    let out = run(&with_line(VALID, "limits:", &line));
    assert_eq!(stdout(&out), "CHECK PASS\n");
}

#[test]
fn negative_control_mutated_valid_fixture_fails_exactly() {
    let out = run(&with_line(VALID, "allowed-tools:", "allowed-tools: walsy_carve, walsy_preview, walsy_viewer"));
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- frontmatter: tool surface walsy_lint\n"
    );
}

#[test]
fn forbidden_py_in_skill_tree_fails() {
    let out = run_with(VALID, &[("tests/tool.py", "")]);
    assert!(!out.status.success());
    assert_eq!(stdout(&out), "CHECK FAIL\n- forbidden .py file in skill tree\n");
}

#[test]
fn html_link_missing_in_tree_fails() {
    let html = "<a href=\"https://github.com/walsykerem/walsy-3d\">github star me</a>";
    let out = run_with(VALID, &[("tests/page.html", html)]);
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- html link missing in tests/page.html: https://www.linkedin.com/in/kerem-urhan-225870436/\n"
    );
}

#[test]
fn banned_token_in_shipped_file_fails() {
    let token = ["pyt", "hon"].concat();
    let out = run_with(VALID, &[("tests/note.txt", &token)]);
    assert!(!out.status.success());
    assert_eq!(stdout(&out), "CHECK FAIL\n- banned token in tests/note.txt: pyt|hon\n");
}

#[test]
fn dotdot_skill_path_scans_tree() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/note.txt"), "py|thon").unwrap();
    let skill = format!("{}/nested/../SKILL.md", dir.display());
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg("--skill-md")
        .arg(&skill)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(stdout(&out), "CHECK FAIL\n- banned token in tests/note.txt: pyt|hon\n");
}

#[test]
fn pyo3_and_slice_bridge_references_fail() {
    let out = run_with(
        VALID,
        &[("tests/bridge.rs", "pyo3"), ("rust/slice-bridge/lib.rs", "")],
    );
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- forbidden pyo3 in tests/bridge.rs\n- forbidden slice-bridge in skill tree\n"
    );
}

#[cfg(unix)]
#[test]
fn symlink_in_skill_tree_fails() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    std::os::unix::fs::symlink("SKILL.md", dir.join("tests/link")).unwrap();
    let out = check_dir(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    assert!(
        stdout(&out).lines().any(|l| l.starts_with("- symlink in skill tree: ")),
        "{}",
        stdout(&out)
    );
}

#[test]
fn banned_tokens_with_dotdot_separators_fail() {
    for (token, desc) in [
        (["pyt", "..", "hon"].concat(), "pyt|hon"),
        (["sprite", "..", "stacking"].concat(), "sprite|-stacking"),
    ] {
        let line = format!("limits: road. nearby road. banned: {token}.");
        let out = run(&with_line(VALID, "limits:", &line));
        assert!(!out.status.success(), "{token} passed");
        assert!(
            stdout(&out).lines().any(|l| l.ends_with(&format!(": {desc}"))),
            "missing {desc}: {}",
            stdout(&out)
        );
    }
}

#[test]
fn banned_family_fails() {
    for (token, desc) in [
        ("\x70ort", "p|ort"),
        ("\x70orts", "p|orts"),
        ("\x70orted", "p|orted"),
        ("\x70orting", "p|orting"),
    ] {
        let line = format!("limits: road. nearby road. banned: {token}.");
        let out = run(&with_line(VALID, "limits:", &line));
        assert!(!out.status.success(), "{token} passed");
        assert!(
            stdout(&out).lines().any(|l| l.ends_with(&format!(": {desc}"))),
            "missing {desc}: {}",
            stdout(&out)
        );
    }
}

#[test]
fn crlf_skill_file_passes() {
    let out = run(&VALID.replace('\n', "\r\n"));
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn bom_prefixed_skill_passes() {
    let out = run(&format!("\u{feff}{VALID}"));
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn single_quoted_links_pass() {
    let html = "<a href='https://www.linkedin.com/in/kerem-urhan-225870436/'>my linkedin</a> <a href='https://github.com/walsykerem/walsy-3d'>github star me</a>";
    let out = run_with(VALID, &[("tests/page.html", html)]);
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn uppercase_html_extension_still_checked() {
    let html = "<a href=\"https://github.com/walsykerem/walsy-3d\">github star me</a>";
    let out = run_with(VALID, &[("tests/page.HTML", html)]);
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- html link missing in tests/page.HTML: https://www.linkedin.com/in/kerem-urhan-225870436/\n",
        "{}",
        stdout(&out)
    );
}

#[test]
fn uppercase_py_extension_fails() {
    let out = run_with(VALID, &[("tests/tool.PY", "")]);
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- forbidden .py file in skill tree\n",
        "{}",
        stdout(&out)
    );
}

#[cfg(unix)]
#[test]
fn symlink_named_target_in_tree_fails() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    std::os::unix::fs::symlink("SKILL.md", dir.join("tests/target")).unwrap();
    let out = check_dir(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert!(
        stdout(&out)
            .lines()
            .any(|l| l.starts_with("- symlink in skill tree: ")),
        "{}",
        stdout(&out)
    );
}

#[test]
fn non_utf8_bytes_scanned_for_banned_tokens() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    // Invalid UTF-8 around a banned ASCII token: the byte scan must still catch it.
    let mut blob = vec![0xffu8, 0xfe, b' '];
    blob.extend_from_slice(concat!("pyt", "hon").as_bytes());
    blob.extend_from_slice(&[b' ', 0xff]);
    fs::write(dir.join("tests/blob.bin"), &blob).unwrap();
    let out = check_dir(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- banned token in tests/blob.bin: pyt|hon\n",
        "{}",
        stdout(&out)
    );
}
