//! Modules `python-modules`: what an installed distribution provides, from its metadata (`<dist>.dist-info`:
//! `top_level.txt`, else the top-level entries of `RECORD`); for one that is not installed, the ecosystem's
//! `import_names`, else its name in lower case with `-` and `.` as `_`.

use forge_sdk::ecosystem::{ImportNames, InstalledModules, ModulesCode, NamesCode};
use forge_sdk::files::{EntryKind, FileView};

/// The code.
pub(super) const PYTHON_MODULES: ModulesCode = ModulesCode { installed, guess };

/// A distribution's modules by its name alone.
fn guess(dist: &str, import_names: &ImportNames) -> Vec<String> {
    match import_names.get(dist) {
        Some(names) => names.clone(),
        None => vec![dist.to_lowercase().replace(['-', '.'], "_")],
    }
}

/// Installed distributions → their top-level modules, from their metadata in the package directories.
fn installed(dirs: &[FileView], names: &NamesCode) -> InstalledModules {
    let mut out = InstalledModules::new();
    for site in dirs {
        for e in site.entries("").unwrap_or_default() {
            let Some(stem) = e.name.strip_suffix(".dist-info").filter(|_| e.kind == EntryKind::Dir) else {
                continue;
            };
            let dist = names.normalise(stem.split('-').next().unwrap_or(stem));
            let modules = out.entry(dist).or_default();
            if let Ok(Some(top)) = site.read_text(&format!("{}/top_level.txt", e.name)) {
                modules.extend(top.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned));
                continue;
            }
            let record = site.read_text(&format!("{}/RECORD", e.name)).ok().flatten().unwrap_or_default();
            modules.extend(record.lines().filter_map(record_module));
        }
    }
    out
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
