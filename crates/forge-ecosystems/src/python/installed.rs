//! What a virtual environment's folder holds: its package directories, and the distributions installed there, read
//! from their metadata (`<name>-<version>.dist-info`, or setuptools' `<name>-<version>-py<x.y>.egg-info`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_core::file_uri::path_of;
use forge_sdk::files::{EntryKind, FileView};
use forge_sdk::version::{Requirement, Version, pep440_version, pep503};

/// The package directories of the environment at `env`, each once: `site-packages` of every Python under `lib` and
/// `lib64` (often a link to `lib`), and Windows' `Lib/site-packages`.
pub(super) fn package_dirs(env: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = ["lib", "lib64"]
        .iter()
        .flat_map(|lib| std::fs::read_dir(env.join(lib)).into_iter().flatten().flatten())
        .map(|python| python.path().join("site-packages"))
        .collect();
    found.push(env.join("Lib/site-packages"));
    found.sort();
    let mut seen = BTreeSet::new();
    found.retain(|dir| std::fs::canonicalize(dir).is_ok_and(|real| real.is_dir() && seen.insert(real)));
    found
}

/// A distribution installed in a package directory.
pub(super) struct Dist {
    /// Its name, as its metadata's folder writes it.
    pub(super) name: String,
    /// Its version, which that folder's name ends with; `None` when it is no PEP 440 version.
    pub(super) version: Option<Version>,
    site: FileView,
    /// Its metadata's folder.
    info: String,
}

/// The distributions installed in the package directory `site`.
pub(super) fn dists(site: &FileView) -> Vec<Dist> {
    let folders = site.entries("").unwrap_or_default().into_iter().filter(|e| e.kind == EntryKind::Dir);
    folders
        .filter_map(|e| {
            let written = [".dist-info", ".egg-info"].iter().find_map(|suffix| e.name.strip_suffix(suffix))?;
            let mut parts = written.split('-');
            let (name, version) = (parts.next()?.to_owned(), parts.next().and_then(pep440_version));
            Some(Dist { name, version, site: site.clone(), info: e.name })
        })
        .collect()
}

impl Dist {
    /// The text of one of its metadata's files, empty without.
    fn read(&self, file: &str) -> String {
        self.site.read_text(&format!("{}/{file}", self.info)).ok().flatten().unwrap_or_default()
    }

    /// The top-level modules it installs: its `top_level.txt`, else the top-level entries of its `RECORD`.
    pub(super) fn modules(&self) -> BTreeSet<String> {
        let listed: BTreeSet<String> =
            self.read("top_level.txt").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        if listed.is_empty() { self.read("RECORD").lines().filter_map(record_module).collect() } else { listed }
    }

    /// The distributions it requires, those of its extras included, by PEP 503 name: its `METADATA`'s, or the lines of
    /// an egg's `requires.txt` (under `[extra]` headers).
    pub(super) fn requires(&self) -> BTreeSet<String> {
        let (metadata, egg) = (self.read("METADATA"), self.read("requires.txt"));
        let written = metadata.lines().filter_map(|l| l.strip_prefix("Requires-Dist:"));
        let lines = egg.lines().filter(|l| !l.starts_with('['));
        written.chain(lines).filter_map(Requirement::parse).map(|r| pep503(&r.name)).collect()
    }

    /// The local folder it was installed from (PEP 610's `direct_url.json`).
    pub(super) fn folder(&self) -> Option<PathBuf> {
        let direct: serde_json::Value = serde_json::from_str(&self.read("direct_url.json")).ok()?;
        direct.get("url")?.as_str().filter(|u| u.starts_with("file://")).map(path_of)
    }
}

/// The top-level module a `RECORD` line's path installs, if any.
fn record_module(line: &str) -> Option<String> {
    let path = line.split(',').next().unwrap_or("");
    let first = path.split('/').next().unwrap_or("");
    let skipped = first.is_empty()
        || first == ".."
        || first == "__pycache__"
        || [".dist-info", ".data", ".pth"].iter().any(|s| first.ends_with(s));
    if skipped {
        None
    } else if path.contains('/') {
        Some(first.to_owned())
    } else if let Some(m) = first.strip_suffix(".py") {
        Some(m.to_owned())
    } else if first.ends_with(".so") || first.ends_with(".pyd") {
        Some(first.split('.').next().unwrap_or(first).to_owned())
    } else {
        None
    }
}
