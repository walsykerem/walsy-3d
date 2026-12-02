use std::collections::HashSet;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const DEFAULT_SKILL_MD: &str = "../../SKILL.md";

// Only these directories ship with the skill; scratch dirs in the workspace are not skill files.
const SKILL_TREE_DIRS: &[&str] = &["examples", "mcp", "references", "rust", "tests"];

const TOOL_SURFACE: &[&[&str]] = &[
    &["walsy", "_carve"],
    &["walsy", "_preview"],
    &["walsy", "_viewer"],
    &["walsy", "_lint"],
];

const PAYLOAD_KEYS: &[&str] = &[
    "title",
    "slices",
    "sliceWidth",
    "sliceHeight",
    "sheet",
    "top",
    "side",
    "front",
    "back",
];

const REQUIRED_TOKENS: &[(&str, &str)] = &[
    ("negative scope near top", "negative scope"),
    ("Goal", "## Goal"),
    ("Gate", "Gate"),
    ("artifact BRIEF.md", "BRIEF.md"),
    ("artifact specs.json", "specs.json"),
    ("artifact PLAN.md", "PLAN.md"),
    ("artifact src/outputs/", "src/outputs/"),
    ("Keep scope exact", "Keep scope exact"),
    ("Creator editing boundary", "## Creator editing boundary"),
    ("done when", "done when"),
    ("early exit", "early exit"),
    ("discount gate", "discount gate"),
    ("cheap probe", "cheap probe"),
    ("Trust results, not logs", "Trust results, not logs"),
    ("no re-runs", "re-run a passing gate"),
    ("cost visibility", "cost visibility"),
    ("platform trap", "HiDPI"),
    ("false positive", "false positive"),
    ("lint Cargo.toml", "rust/lint-skill/Cargo.toml"),
    ("lint source", "rust/lint-skill/src/main.rs"),
    ("Rust + HTML only", "Rust + HTML only"),
    ("walsy flag prefix", "--walsy-"),
    ("rotation pivot", "(w - 1) * 0.5"),
    ("Math.round", "Math.round"),
    ("imageSmoothingEnabled", "imageSmoothingEnabled"),
];

const DELIVERY_CHECKLIST: &[(&str, &str, &str)] = &[
    ("1", "Goal + Gate", "## Goal and Gate"),
    ("2", "No setup-first start", "do not begin with project scaffolding"),
    ("3", "Fixed artifact chain + filename contract", "### Artifact chain"),
    ("4", "Clean format/resolution/file-remnant structure", "remove format/resolution/file residue"),
    ("5", "Keep scope exact for borrowed workflows", "### Keep scope exact"),
    ("6", "Creator editing boundary", "## Creator editing boundary"),
    ("7", "Pre-approved frontmatter, tool-surface limit", "disable-model-invocation: true"),
    ("8", "Negative scope and boundaries at top", "## Negative scope"),
    ("9", "Observable done-when per step", "## Done when"),
    ("10", "Early-exit and discount gates", "### Early exit and discount gates"),
    ("11", "Programmatic output contracts tied to test/verify", "Programmatic output contracts"),
    ("12", "One-job, high-trigger description", "Build fake-3D rotatable pixel art"),
    ("13", "Lean body, flexible exploration, no ceremony", "add no ceremonial scaffolding"),
    ("14", "Platform traps + false positives", "### Traps and false positives"),
    ("15", "Cheap probes first; approval before expensive work", "### Cheap probes"),
    ("16", "Trust results, not logs", "Trust results, not logs"),
    ("17", "Avoid needless re-runs", "re-run a passing gate"),
    ("18", "Cost and spend visibility", "Cost visibility"),
    ("19", "Self-auditing lint script inside the skill", "cargo run --offline --quiet --manifest-path rust/lint-skill/Cargo.toml -- check"),
];

const REQUIRED_HTML_LINKS: &[(&str, &str)] = &[
    ("my linkedin", "https://www.linkedin.com/in/kerem-urhan-225870436/"),
    ("github star me", "https://github.com/walsykerem/walsy-3d"),
];

const GLOBAL_TEST_RULE: &str = "Test dosyalarından mutlaka test et: `tests/global/*.html` ve `rust/*/tests/global_t*.rs` dosyaları `check`/`verify` öncesinde çalıştırılır; negatif kontrol sonucu raporlanır.";

const FRAGMENTS: &[&[&str]] = &[
    &["li", "cense"],
    &["lic", "ence"],
    &["copy", "right"],
    &["attri", "bution"],
    &["deri", "ved from"],
    &["pyt", "hon"],
    &["rust", "-anything"],
    &["try", "cmd"],
    &["re", "play"],
    &["Neon", " Street"],
    &["Meadow", " Island"],
    &["Add", " Prop"],
    &["drag", " to orbit"],
    &["drag", "to orbit"],
    &["Drop", " your PNG"],
    &["drop", " PNGs"],
    &["old", " stack"],
    &["walsy", "_wor",
      "ld"],
    &["p", "ort"],
    &["p", "orts"],
    &["p", "orted"],
    &["p", "orting"],
    &["sprite", "-stacks"],
    &["sprite", "-stacking"],
    &["sprite", "stack"],
    &["cred", "it"],
];

fn assembled(parts: &[&str]) -> String {
    parts.concat()
}

// Contract: only the `p|ort` family of banned tokens is word-bounded; every
// other contract alternative matches as a plain case-insensitive substring.
// Split forms of the substring-family needles, assembled at runtime so the
// source never carries the whole token (repo-wide banned-regex invariant).
const SUBSTRING_FRAGMENTS: &[&[&str]] = &[
    &["pyt", "hon"],
    &["re", "play"],
    &["rust", "-anything"],
    &["try", "cmd"],
    &["sprite", "stack"],
    &["sprite", "-stacks"],
    &["sprite", "-stacking"],
    &["cred", "it"],
    &["attri", "bution"],
];

fn substring_needles() -> &'static [String] {
    static NEEDLES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NEEDLES.get_or_init(|| {
        SUBSTRING_FRAGMENTS
            .iter()
            .map(|f| {
                assembled(f)
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .flat_map(char::to_lowercase)
                    .collect()
            })
            .collect()
    })
}

fn word_hit(hay: &str, needle: &str) -> bool {
    // Match on a word-char-only stream so fragments split by spaces, quotes or
    // newlines still assemble; boundaries are checked in the original text.
    let mut stream = String::new();
    let mut positions = Vec::new();
    for (i, c) in hay.char_indices() {
        if c.is_ascii_alphanumeric() || c == '_' {
            stream.push(c.to_ascii_lowercase());
            positions.push(i);
        }
    }
    let n: String = needle
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .flat_map(char::to_lowercase)
        .collect();
    if n.len() < 4 {
        return false;
    }
    // Substring family: matched anywhere, no word boundary required.
    if substring_needles().iter().any(|s| s == &n) {
        return stream.contains(&n);
    }
    let boundary = |c: Option<char>| c.map_or(true, |c| !c.is_ascii_alphanumeric() && c != '_');
    let mut from = 0;
    while let Some(i) = stream[from..].find(&n) {
        let s = from + i;
        let e = s + n.len();
        let left = hay[..positions[s]].chars().next_back();
        let end = positions[e - 1] + 1;
        let right = hay[end..].chars().next();
        if boundary(left) && boundary(right) {
            return true;
        }
        from = if e > s { e } else { s + 1 };
    }
    false
}

fn banned_patterns() -> Vec<(String, String)> {
    FRAGMENTS
        .iter()
        .map(|f| (assembled(f), f.join("|")))
        .collect()
}

fn section_bounds(text: &str, heading: &str) -> Option<(usize, usize)> {
    let level = heading.chars().take_while(|c| *c == '#').count();
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.trim() == heading)?;
    let prefix = line_offset(text, start);
    let end = lines[start + 1..]
        .iter()
        .position(|l| {
            let n = l.chars().take_while(|c| *c == '#').count();
            n > 0 && n <= level && l[n..].starts_with(' ')
        })
        .map_or(text.len(), |i| line_offset(text, start + 1 + i));
    Some((prefix, end))
}

fn line_offset(text: &str, line: usize) -> usize {
    // split_inclusive keeps the real terminator, so CRLF files do not shift offsets.
    text.split_inclusive('\n').take(line).map(str::len).sum()
}

fn artifact_chain_errors(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let sec = section_bounds(text, "### Artifact chain")
        .or_else(|| section_bounds(text, "## Fixed artifact chain"));
    let Some((s, e)) = sec else {
        return vec!["section missing: ### Artifact chain".to_string()];
    };
    let sec = text[s..e].to_ascii_lowercase();
    let mut prev = None;
    for token in ["BRIEF.md", "specs.json", "PLAN.md", "src/outputs/"] {
        let pos = sec.find(&token.to_ascii_lowercase());
        match (pos, prev) {
            (Some(i), Some(p)) if i <= p => {
                out.push(format!("Artifact chain out of order: {token}"));
                break;
            }
            (Some(i), _) => prev = Some(i),
            (None, _) => {
                out.push(format!("Artifact chain missing: {token}"));
                break;
            }
        }
    }
    out
}

fn delivery_checklist_errors(text: &str) -> Vec<String> {
    let Some((s, e)) = section_bounds(text, "## Delivery checklist") else {
        return vec!["section missing: ## Delivery checklist".to_string()];
    };
    let sec = &text[s..e];
    let mut out = Vec::new();
    for (num, label, target) in DELIVERY_CHECKLIST {
        if !sec.lines().any(|line| line.starts_with(&format!("| {num} |"))) {
            out.push(format!("Delivery checklist row {num} missing ({label})"));
            continue;
        }
        if !sec.contains(label) {
            out.push(format!("Delivery checklist row {num} label missing: {label}"));
        }
        if !text.contains(target) {
            out.push(format!("Delivery checklist row {num} target missing: {target}"));
        }
    }
    let rows = sec
        .lines()
        .filter(|line| {
            line.starts_with("| ")
                && line[2..].chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .count();
    if rows != DELIVERY_CHECKLIST.len() {
        out.push(format!("Delivery checklist rows {rows} != {}", DELIVERY_CHECKLIST.len()));
    }
    out
}

fn has_html_link(html: &str, label: &str, url: &str) -> bool {
    for needle in [format!("href=\"{url}\""), format!("href='{url}'")] {
        let mut from = 0;
        while let Some(i) = html.get(from..).and_then(|s| s.find(&needle)) {
            let start = from + i;
            let end = html[start..]
                .find("</a>")
                .map(|j| start + j + 4)
                .unwrap_or(html.len());
            // Strip the anchor's tags so the shipped span form
            // `<a href="URL" title="...">label<span> → URL</span></a>` passes,
            // while a label glued to other text (`>labelXYZ<`) fails.
            if label_hit(&strip_tags(&html[start..end]), label) {
                return true;
            }
            from = start + needle.len();
            if from >= html.len() {
                break;
            }
        }
    }
    false
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn label_hit(text: &str, label: &str) -> bool {
    let boundary = |c: Option<char>| c.map_or(true, |c| !c.is_ascii_alphanumeric() && c != '_');
    let mut from = 0;
    while let Some(i) = text[from..].find(label) {
        let s = from + i;
        let e = s + label.len();
        if boundary(text[..s].chars().next_back()) && boundary(text[e..].chars().next()) {
            return true;
        }
        from = s + 1;
    }
    false
}

fn missing_html_links(html: &str) -> Vec<&'static str> {
    REQUIRED_HTML_LINKS
        .iter()
        .filter(|(label, url)| !has_html_link(html, label, url))
        .map(|(_, url)| *url)
        .collect()
}

fn html_link_errors(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for path in files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("html")))
    {
        let Ok(html) = fs::read_to_string(path) else {
            out.push(format!("html unreadable: {}", path.display()));
            continue;
        };
        let rel = path.strip_prefix(root).unwrap_or(path);
        for url in missing_html_links(&html) {
            out.push(format!("html link missing in {}: {}", rel.display(), url));
        }
    }
    out
}

fn global_test_rule_errors(text: &str) -> Vec<String> {
    if text.contains(GLOBAL_TEST_RULE) {
        vec![]
    } else {
        vec![format!("global test rule sentence missing: {GLOBAL_TEST_RULE}")]
    }
}

fn structural_errors(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = text.to_ascii_lowercase();
    let top_lines: Vec<&str> = text.lines().take(60).collect();
    let top: String = top_lines.join("\n").to_ascii_lowercase();

    for heading in ["## Negative scope", "## Goal and Gate"] {
        if !top.lines().any(|l| l.trim().eq_ignore_ascii_case(heading)) {
            out.push(format!("section missing in first 60 lines: {heading}"));
        }
    }
    if let Some((s, e)) = section_bounds(text, "## Goal and Gate") {
        for tok in ["entry gate", "exit gate"] {
            if !lower[s..e].contains(tok) {
                out.push(format!("Goal and Gate missing: {tok}"));
            }
        }
    }

    out.extend(artifact_chain_errors(text));

    if let Some((s, e)) = section_bounds(text, "## Creator editing boundary") {
        let sec = &text[s..e];
        for marker in ["walsy:user-begin", "walsy:user-end"] {
            if !sec.contains(marker) {
                out.push(format!("Creator editing boundary missing: {marker}"));
            }
        }
    } else {
        out.push("section missing: ## Creator editing boundary".to_string());
    }

    let count = lower.match_indices("done when").count();
    if count < 4 {
        out.push(format!("done when count {count} < 4"));
    }
    for tok in [
        "Keep scope exact",
        "cost visibility",
        "trust results",
    ] {
        if !lower.contains(&tok.to_ascii_lowercase()) {
            out.push(format!("missing token: {tok}"));
        }
    }
    if !lower.contains("early exit") && !lower.contains("discount gate") {
        out.push("missing token: early exit or discount gate".to_string());
    }
    out
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("check");
    let rest = args.get(2..).unwrap_or(&[]);
    let code = match mode {
        "check" => check(check_path(rest)),
        "verify" => verify(rest),
        other => {
            eprintln!("usage: lint-skill [check [SKILL.md | --skill-md SKILL.md]] | verify [--changed-only]");
            eprintln!("unknown mode: {other}");
            1
        }
    };
    std::process::exit(code);
}

fn check_path(args: &[String]) -> Option<&str> {
    args.iter()
        .position(|a| a == "--skill-md")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .or_else(|| args.iter().find(|a| !a.starts_with('-')).map(String::as_str))
}

fn skill_root(skill_md: &Path) -> PathBuf {
    // Resolve the file itself: a symlinked SKILL.md must scan the target tree, not the link's parent.
    let skill_md = fs::canonicalize(skill_md).unwrap_or_else(|_| skill_md.to_path_buf());
    let root = skill_md
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

fn crate_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn skill_dir() -> PathBuf {
    // An installed copy sits outside the repo layout, so the shipped binary
    // takes its root from the environment, then from its own path, and only
    // then from the build tree it was compiled in.
    if let Some(dir) = env::var_os("WALSY_SKILL_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(root) = exe_skill_root() {
        return root;
    }
    crate_dir().parent().and_then(Path::parent).unwrap().to_path_buf()
}

/// The installed layout keeps SKILL.md beside the shipped `bin/` directory.
fn exe_skill_root() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let start = exe.parent()?;
    start
        .ancestors()
        .find(|dir| dir.join("SKILL.md").is_file())
        .map(Path::to_path_buf)
}

fn default_skill_md() -> PathBuf {
    // Same precedence as `skill_dir`: environment, then the installed layout,
    // and only then the build tree the binary was compiled in.
    if let Some(dir) = env::var_os("WALSY_SKILL_DIR").filter(|v| !v.is_empty()) {
        let candidate = PathBuf::from(dir).join("SKILL.md");
        if candidate.is_file() {
            return candidate;
        }
    }
    if let Some(root) = exe_skill_root() {
        return root.join("SKILL.md");
    }
    for start in [crate_dir()] {
        for dir in start.ancestors() {
            let candidate = dir.join("SKILL.md");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(DEFAULT_SKILL_MD)
}

fn check(override_md: Option<&str>) -> i32 {
    let skill_md = match override_md {
        Some(p) => PathBuf::from(p),
        None => default_skill_md(),
    };
    let root = skill_root(&skill_md);
    let mut missing = Vec::new();

    let text = match fs::read_to_string(&skill_md) {
        Ok(t) => t,
        Err(e) => {
            println!("CHECK FAIL");
            println!("- {} ({}): {}", skill_md.display(), e, skill_md.display());
            return 1;
        }
    };

    let front = frontmatter(&text).unwrap_or_default();
    let f = front.to_ascii_lowercase();
    if !front.lines().any(|l| {
        let mut it = l.splitn(2, ':');
        it.next().map(str::trim) == Some("name")
            && it.next().map(str::trim) == Some("walsy-3d")
    }) {
        missing.push("frontmatter: name: walsy-3d".to_string());
    }
    if !front.lines().any(|l| {
        let mut it = l.splitn(2, ':');
        it.next().map(str::trim) == Some("description")
            && it.next().is_some_and(|v| !v.trim().is_empty())
    }) {
        missing.push("frontmatter: non-empty description naming the single main job".to_string());
    }
    let allowed = f.lines().find_map(|l| {
        l.trim_start()
            .strip_prefix("allowed-tools:")
            .map(|v| v.split(',').map(str::trim).collect::<Vec<_>>())
    });
    let allowed = allowed.unwrap_or_else(|| {
        missing.push("frontmatter: allowed-tools".to_string());
        Vec::new()
    });
    if !f.contains("disable-model-invocation: true") {
        missing.push("frontmatter: disable-model-invocation: true".to_string());
    }
    for parts in TOOL_SURFACE {
        let token = assembled(parts);
        if !allowed.iter().any(|t| t.eq_ignore_ascii_case(&token)) {
            missing.push(format!("frontmatter: tool surface {token}"));
        }
    }

    let body_lower = text.to_ascii_lowercase();
    let top: String = text.lines().take(20).collect::<Vec<_>>().join("\n");
    let top_lower = top.to_ascii_lowercase();
    if !top_lower.contains("limit")
        && !top_lower.contains("not supported")
        && !top_lower.contains("negative scope")
    {
        missing.push("negative scope / limits near top".to_string());
    }
    if let Some(pos) = top_lower.find("## setup") {
        if body_lower[pos..].starts_with("## setup") {
            missing.push("no Setup-first rule (Setup appears before Gate)".to_string());
        }
    }
    for (label, tok) in REQUIRED_TOKENS {
        let needle = tok.to_ascii_lowercase();
        if !body_lower.contains(&needle) {
            missing.push(format!("token: {label} ({tok})"));
        }
    }
    missing.extend(structural_errors(&text));
    missing.extend(delivery_checklist_errors(&text));
    missing.extend(global_test_rule_errors(&text));

    for (pat, desc) in banned_patterns() {
        if pat.len() < 4 {
            continue;
        }
        if word_hit(&text, &pat) {
            missing.push(format!("banned token in {}: {}", skill_md.display(), desc));
        }
    }

    let mut files = Vec::new();
    for dir in SKILL_TREE_DIRS {
        walk(&root.join(dir), &mut files, &mut missing);
    }
    if files
        .iter()
        .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("py")))
    {
        missing.push("forbidden .py file in skill tree".to_string());
    }
    if files.iter().any(|p| p.to_string_lossy().contains("slice-bridge")) {
        missing.push("forbidden slice-bridge in skill tree".to_string());
    }
    missing.extend(html_link_errors(&root, &files));
    for path in &files {
        let rel = path.strip_prefix(&root).unwrap_or(path);
        // The linter's own source lists every banned fragment as data. Keyed on the
        // relative path so a copied/shipped tree skips it the same way the repo does.
        if path.file_name() == Some(OsStr::new("SKILL.md"))
            || rel.starts_with("rust/lint-skill")
        {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "png" || ext == "lock" || rel.to_string_lossy().starts_with("target/") {
            continue;
        }
        // Raw bytes: banned tokens are ASCII, so a lossy decode keeps them
        // searchable while invalid bytes become non-word boundaries. Binary and
        // non-UTF8 files are audited too.
        let Ok(bytes) = fs::read(path) else { continue };
        let content = String::from_utf8_lossy(&bytes);
        if content.to_ascii_lowercase().contains("pyo3") {
            missing.push(format!("forbidden pyo3 in {}", rel.display()));
        }
        for (pat, desc) in banned_patterns() {
            if pat.len() < 4 {
                continue;
            }
            if word_hit(&content, &pat) {
                missing.push(format!("banned token in {}: {}", rel.display(), desc));
            }
        }
    }

    missing.sort();
    missing.dedup();
    if missing.is_empty() {
        println!("CHECK PASS");
        0
    } else {
        println!("CHECK FAIL");
        for m in missing {
            println!("- {m}");
        }
        1
    }
}

fn frontmatter(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let end = trimmed.find("\n---")?;
    Some(&trimmed[..end])
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, bad: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if ent.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            bad.push(format!("symlink in skill tree: {}", p.display()));
            continue;
        }
        if name == "target" || name == ".git" {
            continue;
        }
        if p.is_dir() {
            walk(&p, out, bad);
        } else {
            out.push(p);
        }
    }
}

fn verify(args: &[String]) -> i32 {
    let root = skill_dir();
    let changed_only = args.iter().any(|a| a == "--changed-only");
    let app = root.join("rust/app");
    let manifest = app.join("Cargo.toml");
    // Share the gate's warm cargo cache: an unset override must not send the
    // release build to a private, perpetually-cold directory.
    let target = env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("env/walsy-cli-target"));
    let binary = target.join("release/views_to_slices");

    if changed_only && binary.exists() {
        let Ok(bin_mtime) = fs::metadata(&binary).and_then(|m| m.modified()) else {
            // fall through to build
            return run_verify(&root, &manifest, &binary, &target);
        };
        let mut sources = Vec::new();
        newest_in(&app.join("src"), &mut sources);
        newest_in(&app.join("."), &mut sources);
        sources.push(app.join("Cargo.toml"));
        newest_in(&root.join("rust/scripts-rs/src"), &mut sources);
        newest_in(&root.join("rust/lint-skill"), &mut sources);
        newest_in(&root.join("tests/global"), &mut sources);
        newest_in(&root.join("references"), &mut sources);
        sources.push(root.join("rust/scripts-rs/src/viewer.html"));
        sources.push(root.join("SKILL.md"));
        sources.push(root.join("examples/dancing-dog/sheet.png"));
        let newest = sources
            .iter()
            .filter_map(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
            .max()
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if newest <= bin_mtime {
            println!("VERIFY SKIP unchanged");
            return 0;
        }
    }
    run_verify(&root, &manifest, &binary, &target)
}

fn newest_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut seen = HashSet::new();
    newest_walk(dir, out, &mut seen);
}

fn newest_walk(dir: &Path, out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) {
    // Guard against symlink cycles: canonicalize and visit each real dir once.
    let canon = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !seen.insert(canon) {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.file_name() == Some(OsStr::new("target")) {
            continue;
        }
        if p.is_dir() {
            newest_walk(&p, out, seen);
        } else {
            out.push(p);
        }
    }
}

fn run_verify(root: &Path, manifest: &Path, binary: &Path, target: &Path) -> i32 {
    let build = Command::new("cargo")
        .args(["build", "--offline", "--release", "--manifest-path"])
        .arg(manifest)
        .env("CARGO_TARGET_DIR", target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match build {
        Ok(s) if s.success() => println!("VERIFY build OK"),
        Ok(s) => {
            println!("VERIFY FAIL build exit {}", s.code().unwrap_or(-1));
            return 1;
        }
        Err(e) => {
            println!("VERIFY FAIL build: {e}");
            return 1;
        }
    }
    if !binary.exists() {
        println!("VERIFY FAIL missing binary: {}", binary.display());
        return 1;
    }

    let tmp = env::temp_dir().join(format!("walsy-lint-verify-{}", std::process::id()));
    if let Err(e) = fs::create_dir_all(&tmp) {
        println!("VERIFY FAIL temp dir: {e}");
        return 1;
    }
    let preview = tmp.join("check.png");
    let viewer = tmp.join("viewer.html");
    let out = tmp.join("slices.png");
    let sheet = root.join("examples/dancing-dog/sheet.png");

    let carved = Command::new(binary)
        .arg(&sheet)
        .arg(&out)
        .args([
            "--walsy-order", "reading",
            "--walsy-top-nose", "down",
            "--walsy-side-nose", "right",
            "--walsy-preview",
        ])
        .arg(&preview)
        .args(["--walsy-html"])
        .arg(&viewer)
        .output();
    let carved = match carved {
        Ok(o) => o,
        Err(e) => {
            println!("VERIFY FAIL carve: {e}");
            return 1;
        }
    };
    let stdout = String::from_utf8_lossy(&carved.stdout);
    if !carved.status.success() {
        println!("VERIFY FAIL carve exit {}", carved.status.code().unwrap_or(-1));
        return 1;
    }
    if !stdout.contains("36 slices of 30 x 65 px") {
        println!("VERIFY FAIL carve stdout missing slice geometry");
        return 1;
    }
    println!("VERIFY carve OK: 36 slices of 30 x 65 px");

    if !nonempty(&preview) || !nonempty(&viewer) {
        println!("VERIFY FAIL preview or viewer missing/empty");
        return 1;
    }
    println!("VERIFY preview + viewer OK");
    let html = fs::read_to_string(&viewer).unwrap_or_default();
    if !html.contains("const EMBEDDED") {
        println!("VERIFY FAIL viewer missing const EMBEDDED");
        return 1;
    }
    let missing: Vec<_> = PAYLOAD_KEYS
        .iter()
        .filter(|k| !html.contains(&format!("\"{k}\"")))
        .copied()
        .collect();
    if !missing.is_empty() {
        println!("VERIFY FAIL viewer payload keys: {}", missing.join(", "));
        return 1;
    }
    println!("VERIFY viewer payload OK (9 keys)");

    let env_chrome = env::var("WALSY_CHROME").ok();
    let Some(chrome) = chrome_binary(env_chrome.as_deref()) else {
        println!("SKIP visual");
        let _ = fs::remove_dir_all(&tmp);
        return 0;
    };
    // Pin two different angles instead of relying on virtual-time rAF cadence;
    // headless Chrome can stop advancing rAF before the screenshot deadline.
    let frames = ["a.png", "b.png"].map(|n| tmp.join(n));
    // Two shots are independent; run them at once to shave one screenshot off the gate.
    let shots = std::thread::scope(|scope| {
        let handles: Vec<_> = frames
            .iter()
            .zip(["70", "250"])
            .map(|(frame, angle)| {
                let html = html.clone();
                let chrome = chrome.clone();
                let tmp = tmp.clone();
                scope.spawn(move || -> Result<(), ()> {
                    let injected = format!("<script>state.playing=false;let e=document.getElementById('angle');e.value='{angle}';e.dispatchEvent(new Event('input',{{bubbles:true}}));</script>");
                    let animated = tmp.join(format!("animated-{angle}.html"));
                    if fs::write(&animated, html.replace("</body>", &format!("{injected}</body>")).as_bytes()).is_err() {
                        println!("VERIFY FAIL write animated viewer");
                        return Err(());
                    }
                    let url = format!("file://{}", animated.display());
                    let outarg = format!("--screenshot={}", frame.display());
                    let virt = "--virtual-time-budget=2500";
                    let mut ok = false;
                    let mut why = String::new();
                    // Fresh profile per attempt: two headless Chromes sharing the default
                    // profile dir serialize on its singleton lock, and a rare hang under load
                    // needs a retry rather than a wedged gate.
                    for attempt in 0..2 {
                        let profile = format!(
                            "--user-data-dir={}",
                            tmp.join(format!("profile-{angle}-{attempt}")).display()
                        );
                        let mut command = Command::new(chrome.as_os_str());
                        command.args([
                            "--headless", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
                            "--window-size=900,700", &virt, &profile, &outarg, &url,
                        ]);
                        match run_bounded(command, Duration::from_secs(20)) {
                            // Recent Chrome writes the screenshot, then exits 2 from its
                            // teardown watchdog; the frame itself is the evidence.
                            Some(s) if s.success() || nonempty(frame) => {
                                ok = true;
                                break;
                            }
                            Some(s) => why = format!("chrome exit {}", s.code().unwrap_or(-1)),
                            None => why = "chrome timed out".to_owned(),
                        }
                        // A killed or failing run can still have finished the frame.
                        if nonempty(frame) {
                            ok = true;
                            break;
                        }
                    }
                    if !ok {
                        println!("VERIFY FAIL {why}");
                    }
                    if ok { Ok(()) } else { Err(()) }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join()).collect::<Vec<_>>()
    });
    if shots.iter().any(|r| !matches!(r, Ok(Ok(())))) {
        return 1;
    }
    if !nonempty(&frames[0]) || !nonempty(&frames[1]) {
        println!("VERIFY FAIL chrome produced empty frames");
        return 1;
    }
    let a = fs::read(&frames[0]).unwrap_or_default();
    let b = fs::read(&frames[1]).unwrap_or_default();
    if a == b {
        println!("VERIFY FAIL visual frames identical");
        return 1;
    }
    println!("VERIFY visual OK: frames differ");
    let _ = fs::remove_dir_all(&tmp);
    0
}

/// Headless Chrome can park at 0% CPU when the machine is loaded, which wedges the gate for
/// ever. Bound the wait and kill it; a killed shot already failed (it never wrote its frame).
fn run_bounded(mut command: Command, limit: Duration) -> Option<std::process::ExitStatus> {
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn chrome_works(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn chrome_binary(env_chrome: Option<&str>) -> Option<PathBuf> {
    if let Some(name) = env_chrome {
        // Only accept an override that actually launches; a non-browser file
        // (e.g. /bin/false) must fall through to the SKIP visual path.
        if chrome_works(name) {
            return Some(PathBuf::from(name));
        }
    }
    const CANDIDATES: &[&str] = &[
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/snap/bin/chromium",
        "/opt/google/chrome/chrome",
        "/usr/local/bin/google-chrome",
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
        "C:/Program Files/Google/Chromium/Application/chrome.exe",
    ];
    CANDIDATES
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .or_else(|| {
            ["google-chrome", "chromium", "chromium-browser"]
                .iter()
                .find(|name| chrome_works(name))
                .map(PathBuf::from)
        })
}

fn nonempty(p: &Path) -> bool {
    fs::metadata(p).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "---\nname: walsy-3d\ndescription: test\ndisable-model-invocation: true\n---\n\
## Negative scope\nlimits here\n\n\
## Goal and Gate\nentry gate then exit gate\n\n\
### Artifact chain\nBRIEF.md then specs.json then PLAN.md then src/outputs/\n\n\
### Keep scope exact\nKeep scope exact\n\n\
## Creator editing boundary\nbetween walsy:user-begin and walsy:user-end\n\n\
DonE when 1\nDone when 2\nDONE WHEN 3\ndone when 4\n\
early exit; discount gate; cost visibility; trust results\n";

    #[test]
    fn fixture_passes() {
        assert!(structural_errors(FIXTURE).is_empty());
    }

    #[test]
    fn missing_goal_or_negative_scope_fails() {
        let text = FIXTURE.replace("## Goal and Gate\n", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "section missing in first 60 lines: ## Goal and Gate"));
        let text = FIXTURE.replace("## Negative scope\n", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "section missing in first 60 lines: ## Negative scope"));
    }

    #[test]
    fn goal_gate_terms_required() {
        let text = FIXTURE.replace("entry gate then exit gate", "proceed directly");
        let errs = structural_errors(&text);
        assert!(errs.iter().any(|e| e == "Goal and Gate missing: entry gate"));
        assert!(errs.iter().any(|e| e == "Goal and Gate missing: exit gate"));
    }

    #[test]
    fn artifact_chain_order_checked() {
        let text = FIXTURE.replace(
            "BRIEF.md then specs.json then PLAN.md then src/outputs/",
            "BRIEF.md then PLAN.md then specs.json then src/outputs/",
        );
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "Artifact chain out of order: PLAN.md"));
        let text = FIXTURE.replace("specs.json then ", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "Artifact chain missing: specs.json"));
    }

    #[test]
    fn creator_markers_required() {
        let text = FIXTURE.replace(" walsy:user-end", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "Creator editing boundary missing: walsy:user-end"));
    }

    #[test]
    fn count_and_tokens_checked() {
        let text = FIXTURE.replace("done when 4\n", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "done when count 3 < 4"));
        let text = FIXTURE.replace("cost visibility; ", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "missing token: cost visibility"));
        let text = FIXTURE.replace("early exit; discount gate; ", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "missing token: early exit or discount gate"));
        let text = FIXTURE.replace("trust results", "trust nothing");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "missing token: trust results"));
        let text = FIXTURE.replace("Keep scope exact\n", "");
        assert!(structural_errors(&text)
            .iter()
            .any(|e| e == "missing token: Keep scope exact"));
    }

    #[test]
    fn delivery_checklist_requires_all_19_rows() {
        let mut text = String::from("## Delivery checklist\n\n");
        for (num, label, target) in DELIVERY_CHECKLIST {
            text.push_str(&format!("| {num} | {label} | `{target}` |\n"));
        }
        assert!(delivery_checklist_errors(&text).is_empty());
        let text = text.replacen("| 19 |", "| 20 |", 1);
        assert!(delivery_checklist_errors(&text)
            .iter()
            .any(|e| e.contains("row 19")));
    }

    #[test]
    fn html_missing_link_fails() {
        let tmp = std::env::temp_dir().join(format!(
            "walsy-lint-missing-link-{}.html",
            std::process::id()
        ));
        let html = "<a href=\"https://www.linkedin.com/in/kerem-urhan-225870436/\">my linkedin</a>";
        fs::write(&tmp, html).expect("write temp html");
        let content = fs::read_to_string(&tmp).expect("read temp html");
        let missing = missing_html_links(&content);
        assert!(
            missing.contains(&"https://github.com/walsykerem/walsy-3d"),
            "{missing:?}"
        );
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn global_test_rule_is_required() {
        let text = format!("## Delivery checklist\n\n{GLOBAL_TEST_RULE}\n");
        assert!(global_test_rule_errors(&text).is_empty());
        let text = text.replace(GLOBAL_TEST_RULE, "");
        assert!(!global_test_rule_errors(&text).is_empty());
    }

    #[test]
    fn run_bounded_kills_a_hung_command() {
        let ok = run_bounded(Command::new("/usr/bin/true"), Duration::from_secs(5));
        assert!(ok.is_some_and(|s| s.success()));
        let mut sleep = Command::new("/bin/sleep");
        sleep.arg("30");
        let hung = run_bounded(sleep, Duration::from_millis(200));
        assert!(hung.is_none(), "a 30s sleep must be killed at the 200ms limit");
    }

    #[test]
    fn chrome_resolver_prefers_env_override() {
        // The override must pass the launch check too, so it has to be a binary
        // that actually runs; /bin/echo is not among the built-in candidates.
        assert_eq!(
            chrome_binary(Some("/bin/echo")).as_deref(),
            Some(Path::new("/bin/echo"))
        );
        assert_ne!(
            chrome_binary(Some("/no/such/chrome")).as_deref(),
            Some(Path::new("/no/such/chrome"))
        );
    }

    #[test]
    fn skill_root_normalizes_dotdot_paths() {
        let root = skill_root(&crate_dir().join("../../SKILL.md"));
        assert!(!root.starts_with(crate_dir()), "{}", root.display());
    }

    #[test]
    fn skill_md_flag_and_positional_path_parse() {
        let flag = ["--skill-md".to_string(), "/x/SKILL.md".to_string()];
        let positional = ["/y/SKILL.md".to_string()];
        assert_eq!(check_path(&flag), Some("/x/SKILL.md"));
        assert_eq!(check_path(&positional), Some("/y/SKILL.md"));
        assert_eq!(check_path(&[]), None);
    }

    #[test]
    fn h1_substrings_match_anywhere_family_stays_word_bounded() {
        let py = assembled(&["pyt", "hon"]);
        let hits = [
            format!("{py}3"),
            format!("c{py}"),
            format!("{py}ic"),
            format!("{}ed", assembled(&["re", "play"])),
            assembled(&["sprite", "stack"]),
            ["sprite", " stack"].concat(),
            format!("{}2", assembled(&["attri", "bution"])),
            format!("{}2", assembled(&["try", "cmd"])),
            assembled(&["cred", "it"]),
            format!("{}s", assembled(&["cred", "it"])),
        ];
        for t in &hits {
            assert!(
                banned_patterns().iter().any(|(p, _)| word_hit(t, p)),
                "not caught: {t}"
            );
        }
        for t in ["report", "important", "support", "exported"] {
            assert!(
                !banned_patterns().iter().any(|(p, _)| word_hit(t, p)),
                "false hit: {t}"
            );
        }
    }

    #[test]
    fn l4_html_label_must_be_standalone() {
        let url = "https://www.linkedin.com/in/kerem-urhan-225870436/";
        let glued = format!("<a href=\"{url}\" title=\"x\">my linkedinXYZ</a>");
        assert!(!has_html_link(&glued, "my linkedin", url));
        let span = format!("<a href=\"{url}\" title=\"x\">my linkedin<span> → {url}</span></a>");
        assert!(has_html_link(&span, "my linkedin", url));
    }
}
