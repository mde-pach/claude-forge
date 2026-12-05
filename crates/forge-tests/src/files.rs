//! Reading what Forge leaves on disk: hashes, tree snapshots, modification times, and waiting for a condition.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

/// The sha256 of `bytes`, lowercase hex.
pub fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes.as_ref())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The sha256 of a file's bytes, lowercase hex.
#[track_caller]
pub fn file_sha256(path: &Path) -> String {
    sha256_hex(fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display())))
}

/// Every file below `dir`, recursively (empty when it does not exist).
pub fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(files_below(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// Whether some file below `dir` contains `text`.
pub fn some_file_has(dir: &Path, text: &str) -> bool {
    files_below(dir)
        .iter()
        .any(|f| fs::read(f).is_ok_and(|b| String::from_utf8_lossy(&b).contains(text)))
}

/// A snapshot of every file below `dir` (relative path → bytes; a symbolic link as `-> <target>`), skipping the
/// relative prefixes in `skip`.
pub fn tree(dir: &Path, skip: &[&str]) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    walk(dir, dir, skip, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, skip: &[&str], out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        if skip
            .iter()
            .any(|s| rel == *s || rel.starts_with(&format!("{s}/")))
        {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk(root, &path, skip, out);
        } else if meta.file_type().is_symlink() {
            let target = fs::read_link(&path)
                .map(|t| t.display().to_string())
                .unwrap_or_default();
            out.insert(rel, format!("-> {target}").into_bytes());
        } else {
            out.insert(rel, fs::read(&path).unwrap_or_default());
        }
    }
}

/// The modification times of every file below `dir` (relative path → mtime), skipping as [`tree`] does.
pub fn mtimes(dir: &Path, skip: &[&str]) -> BTreeMap<String, SystemTime> {
    tree(dir, skip)
        .into_keys()
        .filter_map(|rel| {
            let t = fs::symlink_metadata(dir.join(&rel))
                .and_then(|m| m.modified())
                .ok()?;
            Some((rel, t))
        })
        .collect()
}

/// Sets the modification time of `path` to 2020-01-01 (`touch -t`).
#[track_caller]
pub fn age(path: &Path) {
    let ok = Command::new("touch")
        .args(["-t", "202001010000"])
        .arg(path)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "cannot age {}", path.display());
}

/// Polls `f` every 100 ms for at most `secs` seconds; whether it ever held.
pub fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
