//! Reading what Forge leaves on disk: hashes, tree snapshots, modification times, and waiting for a condition.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

/// The sha256 of `bytes`, lowercase hex.
pub fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes.as_ref()).iter().map(|b| format!("{b:02x}")).collect()
}

/// The sha256 of a file's bytes, lowercase hex.
#[track_caller]
pub fn file_sha256(path: &Path) -> String {
    sha256_hex(fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display())))
}

/// Every file below `dir`, recursively and in path order (empty when it does not exist). A symbolic link is a file of
/// its own, never followed.
pub fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            out.extend(files_below(&entry.path()));
        } else {
            out.push(entry.path());
        }
    }
    out.sort();
    out
}

/// The file named `name` anywhere below `dir` (or the link of that name to a file).
pub fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
    files_below(dir).into_iter().find(|path| path.file_name().is_some_and(|n| n == name) && path.is_file())
}

/// Whether some file below `dir` contains `text`.
pub fn some_file_has(dir: &Path, text: &str) -> bool {
    files_below(dir).iter().any(|f| fs::read(f).is_ok_and(|b| String::from_utf8_lossy(&b).contains(text)))
}

/// A snapshot of every file below `dir` (relative path → bytes; a symbolic link as `-> <target>`), skipping the
/// relative prefixes in `skip`.
pub fn tree(dir: &Path, skip: &[&str]) -> BTreeMap<String, Vec<u8>> {
    let relative = |path: &Path| path.strip_prefix(dir).unwrap_or(path).display().to_string();
    files_below(dir)
        .into_iter()
        .map(|path| (relative(&path), path))
        .filter(|(rel, _)| !skip.iter().any(|s| rel == s || rel.starts_with(&format!("{s}/"))))
        .map(|(rel, path)| match fs::read_link(&path) {
            Ok(target) => (rel, format!("-> {}", target.display()).into_bytes()),
            Err(_) => (rel, fs::read(&path).unwrap_or_default()),
        })
        .collect()
}

/// The modification times of every file below `dir` (relative path → mtime), skipping as [`tree`] does.
pub fn mtimes(dir: &Path, skip: &[&str]) -> BTreeMap<String, SystemTime> {
    tree(dir, skip)
        .into_keys()
        .filter_map(|rel| {
            let t = fs::symlink_metadata(dir.join(&rel)).and_then(|m| m.modified()).ok()?;
            Some((rel, t))
        })
        .collect()
}

/// Sets the modification time of `path` to 2020-01-01 (`touch -t`).
#[track_caller]
pub fn age(path: &Path) {
    let ok = Command::new("touch").args(["-t", "202001010000"]).arg(path).status().is_ok_and(|s| s.success());
    assert!(ok, "cannot age {}", path.display());
}

/// Checks `f` for at most `secs` seconds ([`crate::process::poll`]); whether it ever held.
pub fn wait_until(secs: u64, f: impl FnMut() -> bool) -> bool {
    crate::process::poll(Duration::from_secs(secs), f)
}

/// Writes `script` (with its `#!` line) as the program `to`, directories created.
#[track_caller]
pub fn write_exe(to: &Path, script: &str) {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    }
    fs::write(to, script).unwrap_or_else(|e| panic!("cannot write {}: {e}", to.display()));
    fs::set_permissions(to, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("cannot make {} executable: {e}", to.display()));
}

/// Copies the program `from` to `to` (directories created), executable: a real program under another name or place.
#[track_caller]
pub fn copy_exe(from: &Path, to: &Path) {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    }
    fs::copy(from, to).unwrap_or_else(|e| panic!("cannot copy {} to {}: {e}", from.display(), to.display()));
    fs::set_permissions(to, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("cannot make {} executable: {e}", to.display()));
}
