//! Fingerprint + on-disk cache for the expensive full gate (test suites + HTML
//! harnesses). One implementation for both writers (`walsy-cli --walsy-gates`) and
//! readers (the autopipeline `tests` row): a duplicated fingerprint would drift and
//! let a stale cache pass a changed tree.
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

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
    if let Ok(path) = std::env::var("WALSY_CHROME") {
        if !path.is_empty() {
            return Some(path);
        }
    }
    [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "google-chrome",
        "chromium",
    ]
    .iter()
    .find(|candidate| candidate.contains('/') && Path::new(candidate).exists())
    .or_else(|| {
        ["google-chrome", "chromium"]
            .iter()
            .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
    })
    .map(|candidate| candidate.to_string())
}

/// Freshness key for the expensive gate: commit plus a content hash of every
/// gated source file and the Chrome binary. Content, not mtime, survives a fresh
/// package copy; any source edit still changes the hash and misses the cache.
pub fn key(root: &Path, chrome: &str) -> String {
    let commit = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut sources = vec![
        root.join("SKILL.md"),
        root.join("package.sh"),
        root.join("tests"),
        root.join("examples"),
    ];
    if let Ok(entries) = fs::read_dir(root.join("rust")) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if dir.is_dir() {
                for name in ["Cargo.toml", "Cargo.lock", "build.rs", "src", "tests"] {
                    sources.push(dir.join(name));
                }
            }
        }
    }
    let mut hasher = DefaultHasher::new();
    for path in &sources {
        hash_path(path, &mut hasher);
    }
    format!("{commit}|{chrome}|{:016x}", hasher.finish())
}

fn hash_path(path: &Path, hasher: &mut DefaultHasher) {
    let Some(name) = path.file_name() else { return };
    name.to_string_lossy().as_ref().hash(hasher);
    if path.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for entry in entries {
            if entry.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            hash_path(&entry, hasher);
        }
    } else if path.is_file() {
        if let Ok(bytes) = fs::read(path) {
            bytes.hash(hasher);
        } else {
            "-".hash(hasher);
        }
    } else {
        "-".hash(hasher);
    }
}

pub fn cache_path(root: &Path) -> PathBuf {
    root.join("env/walsy-gate-cache.json")
}

pub fn read(root: &Path, key: &str) -> Option<(String, String)> {
    let cached: Value = serde_json::from_str(&fs::read_to_string(cache_path(root)).ok()?).ok()?;
    if cached.get("key").and_then(Value::as_str) != Some(key) {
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
    fn gate_cache_hits_only_a_fresh_fingerprint() {
        let root = std::env::temp_dir().join(format!("walsy-gate-test-{}", std::process::id()));
        let source = root.join("rust/fixture/src/lib.rs");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "fn f() {}").unwrap();
        let fresh = key(&root, "chrome");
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
