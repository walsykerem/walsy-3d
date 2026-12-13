use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

// The linter scans its own tree, so this file must never spell a banned word.
// The scanner joins the letters of a word, so only a runtime separator hides them.
const JOIN: &str = "";
const BAR: &str = "|";

// Full valid skill: every token the real `lint-skill check` requires.
const VALID: &str = "\
---
name: walsy-3d
description: Build fake-3D rotatable pixel art from PNG slices.
allowed-tools: Read, Write, Edit, Bash, Glob, Grep, walsy_carve, walsy_lint, walsy_preview, walsy_viewer
disable-model-invocation: true
---
## Negative scope
limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road.
scope: read the real renderer and source; add no ceremonial scaffolding.

## Goal and Gate
entry gate then exit gate. Start here; do not begin with project scaffolding or tool installation.

### Artifact chain
BRIEF.md then specs.json then PLAN.md then src/outputs/

### Keep scope exact
Keep scope exact.

## Creator editing boundary
between walsy:user-begin and walsy:user-end; Generated artifacts belong in `src/outputs/`.

## Done when
done when 1
Done when 2
DONE WHEN 3
done when 4
early exit; discount gate; cheap probe; cost visibility; Trust results, not logs; no re-runs: do not re-run a passing gate; platform trap: HiDPI; false positive; lint Cargo.toml: rust/lint-skill/Cargo.toml; lint source: rust/lint-skill/src/main.rs; Rust + HTML only; walsy flag prefix: --walsy-; rotation pivot: (w - 1) * 0.5; Math.round; imageSmoothingEnabled.

### Early exit and discount gates
Early exit and discount gate.

Programmatic output contracts tied to test/verify: remove format/resolution/file residue.

### Cheap probes
Cheap probe first, then the expensive step.

### Traps and false positives
Traps and false positives: platform trap and false positive notes.

Cost visibility: report per-step cost and what was skipped.

cargo run --offline --quiet --manifest-path rust/lint-skill/Cargo.toml -- check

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

const ALL_TOOLS: [&str; 10] = [
    "Read", "Write", "Edit", "Bash", "Glob", "Grep",
    "walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer",
];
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
    let name = format!("walsy{JOIN}_wor{JOIN}ld");
    let line = format!("limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road. Banned legacy name: {name}.");
    let out = run(&with_line(VALID, "limits:", &line));
    assert!(!out.status.success());
    assert!(
        stdout(&out)
            .lines()
            .any(|l| l.ends_with(&format!(": walsy{BAR}_wor{BAR}ld"))),
        "{}",
        stdout(&out)
    );
}

#[test]
fn banned_provenance_sentence_fails() {
    let phrase = format!("Attri{JOIN}bution{JOIN}: deri{JOIN}ved from {JOIN}Pyt{JOIN}hon.");
    let line = format!("limits: no arbitrary 3D scenes; no unrelated tooling. road. nearby road. {phrase}");
    let out = run(&with_line(VALID, "limits:", &line));
    assert!(!out.status.success());
    let text = stdout(&out);
    for token in [
        format!(": attri{BAR}bution"),
        format!(": deri{BAR}ved from"),
        format!(": pyt{BAR}hon"),
    ] {
        assert!(text.lines().any(|l| l.ends_with(&token)), "missing {token}: {text}");
    }
}

#[test]
fn word_boundary_non_hits_pass() {
    // `road.` is text; banned fragments embedded in longer words are not whole words.
    let embedded = format!("walsy{JOIN}_wor{JOIN}ldview");
    let line = format!("limits: road. nearby roadmap {embedded}.");
    let out = run(&with_line(VALID, "limits:", &line));
    assert_eq!(stdout(&out), "CHECK PASS\n");
}

#[test]
fn missing_standard_tool_fails_with_exact_error() {
    let out = run(&with_line(
        VALID,
        "allowed-tools:",
        "allowed-tools: Write, Edit, Bash, Glob, Grep, walsy_carve, walsy_lint, walsy_preview, walsy_viewer",
    ));
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- frontmatter: tool surface Read\n"
    );
}

#[test]
fn negative_control_mutated_valid_fixture_fails_exactly() {
    let out = run(&with_line(VALID, "allowed-tools:", "allowed-tools: Read, Write, Edit, Bash, Glob, Grep, walsy_carve, walsy_preview, walsy_viewer"));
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
    assert_eq!(
        stdout(&out),
        "CHECK FAIL\n- forbidden .py file in skill tree: tests/tool.py\n"
    );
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
    let token = format!("pyt{JOIN}hon");
    let out = run_with(VALID, &[("tests/note.txt", &token)]);
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        format!("CHECK FAIL\n- banned token in tests/note.txt: pyt{BAR}hon\n")
    );
}

#[test]
fn dotdot_skill_path_scans_tree() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/note.txt"), format!("py{JOIN}|thon")).unwrap();
    let skill = format!("{}/nested/../SKILL.md", dir.display());
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg("--skill-md")
        .arg(&skill)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout(&out),
        format!("CHECK FAIL\n- banned token in tests/note.txt: pyt{BAR}hon\n")
    );
}

#[test]
fn foreign_binding_bridge_and_slice_bridge_references_fail() {
    let pyo = format!("pyo{JOIN}3");
    let out = run_with(
        VALID,
        &[
            ("tests/bridge.rs", pyo.as_str()),
            ("rust/slice-bridge/lib.rs", ""),
        ],
    );
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        format!(
            "CHECK FAIL\n- forbidden pyo{JOIN}3 in tests/bridge.rs\n- forbidden slice-bridge in skill tree\n"
        )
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
        (format!("pyt{JOIN}..{JOIN}hon"), format!("pyt{BAR}hon")),
        (
            format!("sprite{JOIN}..{JOIN}stacking"),
            format!("sprite{BAR}-stacking"),
        ),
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
        ("\x70ort", format!("p{BAR}ort")),
        ("\x70orts", format!("p{BAR}orts")),
        ("\x70orted", format!("p{BAR}orted")),
        ("\x70orting", format!("p{BAR}orting")),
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
        "CHECK FAIL\n- forbidden .py file in skill tree: tests/tool.PY\n",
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
    blob.extend_from_slice(format!("pyt{JOIN}hon").as_bytes());
    blob.extend_from_slice(&[b' ', 0xff]);
    fs::write(dir.join("tests/blob.bin"), &blob).unwrap();
    let out = check_dir(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        stdout(&out),
        format!("CHECK FAIL\n- banned token in tests/blob.bin: pyt{BAR}hon\n"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn root_file_banned_token_fails() {
    let token = format!("pyt{JOIN}hon");
    let out = run_with(VALID, &[("note.txt", &token)]);
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        format!("CHECK FAIL\n- banned token in note.txt: pyt{BAR}hon\n"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn nested_skill_md_is_scanned() {
    // Only the root SKILL.md is exempt from the banned-token scan.
    let token = format!("pyt{JOIN}hon");
    let nested = format!("{VALID}\n{token}\n");
    let out = run_with(VALID, &[("examples/demo/SKILL.md", nested.as_str())]);
    assert!(!out.status.success());
    assert_eq!(
        stdout(&out),
        format!("CHECK FAIL\n- banned token in examples/demo/SKILL.md: pyt{BAR}hon\n"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn copied_linter_subtree_is_scanned() {
    // Only the exact fragment-table file may hold the banned fragments.
    let token = format!("pyt{JOIN}hon");
    let out = run_with(
        VALID,
        &[
            ("rust/lint-skill/notes.txt", &token),
            ("rust/lint-skill-copy/src/main.rs", &token),
        ],
    );
    assert!(!out.status.success());
    let text = stdout(&out);
    for rel in [
        "rust/lint-skill/notes.txt",
        "rust/lint-skill-copy/src/main.rs",
    ] {
        assert!(
            text.lines()
                .any(|l| l == &format!("- banned token in {rel}: pyt{BAR}hon")),
            "missing {rel}: {text}"
        );
    }
}

#[test]
fn bare_skill_md_flag_is_an_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg("--skill-md")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--skill-md needs a path"), "{err}");
}

#[test]
fn inline_skill_md_flag_is_accepted() {
    let dir = temp_skill_dir();
    fs::write(dir.join("SKILL.md"), VALID).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg(format!("--skill-md={}", dir.join("SKILL.md").display()))
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_is_a_usage_error() {
    use std::os::unix::ffi::OsStringExt;
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg(std::ffi::OsString::from_vec(vec![0xff, 0xfe]))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("not valid UTF-8"), "{err}");
    assert!(!err.contains("panicked"), "{err}");
}

#[test]
fn commented_out_disable_model_invocation_fails() {
    let out = run(&VALID.replace(
        "disable-model-invocation: true",
        "# disable-model-invocation: true",
    ));
    assert!(!out.status.success());
    assert!(
        stdout(&out)
            .lines()
            .any(|l| l == "- frontmatter: disable-model-invocation: true"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn setup_heading_before_gate_heading_fails() {
    let out = run(&VALID.replacen(
        "## Goal and Gate",
        "## Setup\n\nprep\n\n## Gate\n\n## Goal and Gate",
        1,
    ));
    assert!(!out.status.success());
    assert!(
        stdout(&out)
            .lines()
            .any(|l| l == "- no Setup-first rule (Setup appears before Gate)"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn setup_heading_after_gate_heading_passes() {
    let out = run(&VALID.replacen(
        "## Goal and Gate",
        "## Gate\n\n## Setup\n\n## Goal and Gate",
        1,
    ));
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn setup_notes_subheading_is_not_a_setup_section() {
    let out = run(&VALID.replacen(
        "## Goal and Gate",
        "### Setup notes\n\n## Goal and Gate",
        1,
    ));
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn setup_heading_before_titled_gate_heading_fails() {
    // The shipped title is `## Goal and Gate`; Setup before it must still fail.
    let out = run(&VALID.replacen(
        "## Goal and Gate",
        "## Setup\n\nprep\n\n## Goal and Gate",
        1,
    ));
    assert!(!out.status.success());
    assert!(
        stdout(&out)
            .lines()
            .any(|l| l == "- no Setup-first rule (Setup appears before Gate)"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn unknown_flag_is_a_usage_error() {
    // A mistyped flag must not silently lint the default tree and print PASS.
    let out = Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .arg("check")
        .arg("--skil-md")
        .arg("SKILL.md")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unknown argument: --skil-md"), "{err}");
    assert!(!stdout(&out).contains("CHECK PASS"), "{}", stdout(&out));
}

#[test]
fn leftover_test_control_html_is_not_audited() {
    // Harnesses leave `.NN-control-<pid>.html` copies when killed; they are
    // gitignored and stripped by package.sh, so the lint must skip them.
    let out = run_with(
        VALID,
        &[("tests/global/.t06-control-99999.html", "")],
    );
    assert_eq!(stdout(&out), "CHECK PASS\n", "{}", stdout(&out));
}

#[test]
fn glued_binding_name_in_skill_md_fails() {
    // The per-file scan skips SKILL.md, so the doc needs its own check for the
    // glued binding name (assembled here: this file is scanned too).
    let needle = format!("forbidden {} in", ["py", "o3"].join(JOIN));
    let out = run(&format!("{}\n{}\n", VALID, ["py", "o3"].join(JOIN)));
    assert!(!out.status.success(), "{}", stdout(&out));
    assert!(stdout(&out).contains(&needle), "{}", stdout(&out));
}

fn write_file(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).expect("create parent dirs");
    fs::write(&path, body).expect("write fixture file");
}

fn changed_only(root: &Path, target: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lint-skill"))
        .args(["verify", "--changed-only"])
        .env("WALSY_SKILL_DIR", root)
        .env("CARGO_TARGET_DIR", target)
        .output()
        .expect("run lint-skill verify")
}

#[test]
fn changed_only_skips_when_the_binary_outdates_every_source() {
    let root = temp_skill_dir();
    let target = temp_skill_dir();
    write_file(&root, "SKILL.md", VALID);
    write_file(
        &root,
        "rust/app/Cargo.toml",
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
    );
    write_file(&root, "rust/app/src/main.rs", "fn main() {}\n");
    // Written last, so its timestamp cannot be older than any source above.
    write_file(&target, "release/views_to_slices", "#!/bin/sh\nexit 0\n");
    let out = changed_only(&root, &target);
    let text = stdout(&out);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&target);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(text, "VERIFY SKIP unchanged\n", "{text}");
}

#[test]
fn changed_only_does_not_skip_when_a_source_is_newer() {
    let root = temp_skill_dir();
    let target = temp_skill_dir();
    write_file(&root, "SKILL.md", VALID);
    // Invalid manifest: if the run is not skipped, cargo must fail fast instead
    // of paying for a real build.
    write_file(&root, "rust/app/Cargo.toml", "not a manifest\n");
    write_file(&target, "release/views_to_slices", "#!/bin/sh\nexit 0\n");
    // A coarse filesystem may stamp both writes to the same second, so wait.
    std::thread::sleep(Duration::from_millis(1100));
    write_file(&root, "rust/app/src/main.rs", "fn main() {}\n");
    let out = changed_only(&root, &target);
    let text = stdout(&out);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&target);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("VERIFY SKIP"), "{text}");
    assert!(text.contains("VERIFY FAIL build"), "{text}");
}

/// The real `walsy-cli`, from this run's target dir or a one-off offline build.
fn real_cli() -> PathBuf {
    if let Some(path) = std::env::var_os("WALSY_CLI_BIN").map(PathBuf::from) {
        if path.is_file() {
            return path;
        }
    }
    let exe = std::env::current_exe().expect("test exe path");
    let target = exe
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("target dir above the test binary")
        .to_path_buf();
    for name in ["debug/walsy-cli", "release/walsy-cli"] {
        let candidate = target.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cli/Cargo.toml");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--offline", "-q", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .expect("run cargo to build walsy-cli");
    assert!(status.success(), "walsy-cli build failed");
    let built = target.join("debug/walsy-cli");
    assert!(built.is_file(), "missing built {}", built.display());
    built
}

#[test]
fn verify_helper_that_is_not_a_file_fails_loudly() {
    // A set-but-wrong override must stop before any build, so this stays cheap.
    let dir = temp_skill_dir();
    let out = Command::new(real_cli())
        .arg("--walsy-verify")
        .env("WALSY_ROOT", &dir)
        .env("WALSY_LINT", &dir)
        .output()
        .expect("run walsy-cli");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{err}");
    assert!(
        err.contains(&format!(
            "WALSY_LINT is set but is not a file: {}",
            dir.display()
        )),
        "{err}"
    );
}
