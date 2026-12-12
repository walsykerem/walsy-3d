//! Fingerprint + on-disk cache for the expensive full gate (test suites + HTML
//! harnesses). One implementation for both writers (`walsy-cli --walsy-gates`) and
//! readers (the autopipeline `tests` row): a duplicated fingerprint would drift and
//! let a stale cache pass a changed tree.
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

pub fn newest_mtime(path: &Path) -> Option<SystemTime> {
    let meta = fs::metadata(path).ok()?;
    if meta.is_file() {
        return meta.modified().ok();
    }
    fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|entry| newest_mtime(&entry.path()))
        .max()
}

pub fn chrome_path() -> Option<String> {
    for path in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ] {
        let path = Path::new(path);
        if path.is_file() {
            return Some(path.display().to_string());
        }
    }
    Command::new("google-chrome")
        .arg("--version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|_| "google-chrome".into())
}

/// Every input that can change a gate verdict. One declaration keeps the CLI
/// writer and the app reader from disagreeing about what "unchanged" means.
#[derive(Clone)]
struct Inputs {
    commit: String,
    chrome: String,
    chrome_id: FileId,
    sources: u64,
    binaries: u64,
}

/// On-disk identity of a binary. Size + mtime survive the stage-to-install
/// rename, so a warmed cache keeps its key after packaging.
#[derive(Clone)]
struct FileId {
    size: u64,
    mtime_ns: u128,
}

fn file_id(path: &Path) -> FileId {
    let meta = fs::metadata(path).ok();
    FileId {
        size: meta.as_ref().map_or(0, |m| m.len()),
        mtime_ns: meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos()),
    }
}

/// `git` can be absent. `.git/HEAD` plus the ref it names still identify the
/// checkout, so a commit change moves the key without relying on the binary.
fn commit_identity(root: &Path) -> String {
    let from_git = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|commit| !commit.is_empty());
    if let Some(commit) = from_git {
        return commit;
    }
    let head = fs::read_to_string(root.join(".git/HEAD")).unwrap_or_default();
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref: ") {
        let path = root.join(".git").join(reference.trim());
        let commit = fs::read_to_string(path).unwrap_or_default();
        let commit = commit.trim();
        if !commit.is_empty() {
            return commit.to_owned();
        }
    }
    if head.is_empty() {
        "no-git".to_owned()
    } else {
        head.to_owned()
    }
}

fn hash_path(path: &Path, hasher: &mut DefaultHasher) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.is_file() {
        if let Ok(bytes) = fs::read(path) {
            bytes.hash(hasher);
        }
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_name() {
            name.hash(hasher);
        }
        hash_path(&path, hasher);
    }
}

/// Staged inputs belong here: a doc or example edit reaches the shipped tree
/// even when no Rust source and no commit changed.
fn sources(root: &Path) -> Vec<PathBuf> {
    let mut list = vec![
        root.join("SKILL.md"),
        root.join("README.md"),
        root.join("llms.txt"),
        root.join("package.sh"),
        root.join("tests"),
        root.join("examples"),
        root.join("references"),
        root.join("mcp/opencode.json.example"),
    ];
    if let Ok(entries) = fs::read_dir(root.join("rust")) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let crate_dir = entry.path();
            for leaf in ["Cargo.toml", "Cargo.lock", "build.rs", "src", "tests"] {
                list.push(crate_dir.join(leaf));
            }
        }
    }
    list
}

/// Hash the shipped `bin/` directory, not the calling process's exe: the CLI
/// writer and the app reader must derive the same key from the same tree.
fn binary_digest(root: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    if let Ok(entries) = fs::read_dir(root.join("bin")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path.file_name() {
                name.hash(&mut hasher);
            }
            let id = file_id(&path);
            id.size.hash(&mut hasher);
            id.mtime_ns.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn inputs(root: &Path, chrome: &str) -> Inputs {
    let mut hasher = DefaultHasher::new();
    for path in sources(root) {
        path.display().to_string().hash(&mut hasher);
        hash_path(&path, &mut hasher);
    }
    Inputs {
        commit: commit_identity(root),
        chrome: chrome.to_owned(),
        chrome_id: file_id(Path::new(chrome)),
        sources: hasher.finish(),
        binaries: binary_digest(root),
    }
}

fn key_from(inputs: &Inputs) -> String {
    let mut hasher = DefaultHasher::new();
    inputs.commit.hash(&mut hasher);
    inputs.chrome.hash(&mut hasher);
    inputs.chrome_id.size.hash(&mut hasher);
    inputs.chrome_id.mtime_ns.hash(&mut hasher);
    inputs.sources.hash(&mut hasher);
    inputs.binaries.hash(&mut hasher);
    format!(
        "{}|{}|{:016x}",
        inputs.commit, inputs.chrome, hasher.finish()
    )
}

pub fn key(root: &Path, chrome: &str) -> String {
    key_from(&inputs(root, chrome))
}

pub fn cache_path(root: &Path) -> PathBuf {
    root.join("env/walsy-gate-cache.json")
}

pub fn read(root: &Path, key: &str) -> Option<(String, String)> {
    let cached: Value = serde_json::from_str(&fs::read_to_string(cache_path(root)).ok()?).ok()?;
    if cached.get("key")?.as_str()? != key {
        return None;
    }
    Some((
        cached.get("log")?.as_str()?.to_owned(),
        cached.get("controls")?.as_str()?.to_owned(),
    ))
}

pub fn write(root: &Path, key: &str, log: &str, controls: &str) {
    let value = serde_json::json!({ "key": key, "log": log, "controls": controls });
    let path = cache_path(root);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // A torn write is only a cache miss; it can never make a failing gate pass.
    let _ = fs::write(path, value.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_tracks_commit_and_binary_identity() {
        let mut inputs = Inputs {
            commit: "aaa".into(),
            chrome: "/chrome".into(),
            chrome_id: FileId {
                size: 10,
                mtime_ns: 20,
            },
            sources: 30,
            binaries: 40,
        };
        let base = key_from(&inputs);
        assert_eq!(base, key_from(&inputs.clone()), "identical inputs must hit");
        inputs.commit = "bbb".into();
        assert_ne!(base, key_from(&inputs), "new commit must miss");
        inputs.commit = "aaa".into();
        inputs.binaries += 1;
        assert_ne!(base, key_from(&inputs), "new binary must miss");
        inputs.binaries = 40;
        inputs.chrome_id.mtime_ns += 1;
        assert_ne!(base, key_from(&inputs), "new Chrome binary must miss");
    }

    #[test]
    fn gate_cache_hits_only_a_fresh_fingerprint() {
        let root = std::env::temp_dir().join(format!("walsy-gate-test-{}", std::process::id()));
        let source = root.join("rust/fixture/src/lib.rs");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "fn f() {}").unwrap();
        let fresh = key(&root, "chrome");
        assert_eq!(key(&root, "chrome"), fresh, "unchanged tree must hit");
        let cache = cache_path(&root);
        write(&root, &fresh, "pass", "controls");
        assert_eq!(
            read(&root, &fresh),
            Some(("pass".to_owned(), "controls".to_owned()))
        );
        assert_eq!(read(&root, "other-key"), None);
        // Content edits miss the cache even when the copy preserves every mtime.
        fs::write(&source, "fn g() {}").unwrap();
        assert_ne!(key(&root, "chrome"), fresh, "changed source must miss the cache");
        fs::remove_dir_all(&root).ok();
        fs::remove_file(cache).ok();
    }
}
