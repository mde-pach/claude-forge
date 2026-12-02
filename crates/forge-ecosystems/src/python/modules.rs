//! The modules a Python distribution provides (`python-modules`, §10.4): what an installed one's
//! metadata says (`<dist>.dist-info`: `top_level.txt`, else the top-level entries of `RECORD`),
//! and, for one that is not installed, its name: lower case with `-` and `.` as `_`, unless the
//! packs' `import-names.yaml` says otherwise.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::LazyLock;

/// The packs' data file of distributions whose import names are not their normalised name.
pub const IMPORT_NAMES_FILE: &str = "import-names.yaml";

/// Distributions whose import name is not their normalised name: the built-in packs'
/// `import-names.yaml` (`<distribution>: [<module>, …]`).
fn import_names() -> &'static BTreeMap<String, Vec<String>> {
    static NAMES: LazyLock<BTreeMap<String, Vec<String>>> = LazyLock::new(|| {
        let mut out = BTreeMap::new();
        for (_, bytes) in forge_packs::builtin_data_files(IMPORT_NAMES_FILE) {
            let Ok(text) = std::str::from_utf8(bytes) else {
                continue;
            };
            let Ok(parsed) = forge_packs::yaml::parse_strict(text) else {
                continue;
            };
            if let Ok(m) = serde_json::from_value::<BTreeMap<String, Vec<String>>>(parsed.value) {
                out.extend(m);
            }
        }
        out
    });
    &NAMES
}

/// A distribution's import names by its name alone.
pub fn guess(dist: &str) -> Vec<String> {
    if let Some(names) = import_names().get(dist) {
        return names.clone();
    }
    vec![dist.to_lowercase().replace(['-', '.'], "_")]
}

/// Installed distributions (normalised as the pypi ecosystem's `names` says) → their top-level
/// import names, from their metadata in the environment's package directories.
pub fn installed(dirs: &[PathBuf]) -> BTreeMap<String, BTreeSet<String>> {
    let names = forge_packs::ecosystem::builtin().names("pypi");
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for site in dirs {
        let Ok(rd) = std::fs::read_dir(site) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".dist-info") else {
                continue;
            };
            let dist = names.normalise(stem.split('-').next().unwrap_or(stem));
            let modules = out.entry(dist).or_default();
            if let Ok(t) = std::fs::read_to_string(e.path().join("top_level.txt")) {
                modules.extend(
                    t.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned),
                );
                continue;
            }
            let record = std::fs::read_to_string(e.path().join("RECORD")).unwrap_or_default();
            for line in record.lines() {
                let path = line.split(',').next().unwrap_or("");
                let first = path.split('/').next().unwrap_or("");
                if first.is_empty()
                    || first == ".."
                    || first == "__pycache__"
                    || first.ends_with(".dist-info")
                    || first.ends_with(".data")
                    || first.ends_with(".pth")
                {
                    continue;
                }
                let module = if path.contains('/') {
                    first
                } else if let Some(m) = first.strip_suffix(".py") {
                    m
                } else if first.ends_with(".so") || first.ends_with(".pyd") {
                    first.split('.').next().unwrap_or(first)
                } else {
                    continue;
                };
                modules.insert(module.to_string());
            }
        }
    }
    out
}

/// The code `python-modules` (the pypi ecosystem's `code.modules`).
pub fn python_modules() -> crate::Modules {
    crate::Modules { installed, guess }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names that differ are the python pack's data; the others follow the name.
    #[test]
    fn import_names_come_from_the_packs() {
        assert_eq!(guess("pyyaml"), ["yaml"]);
        assert_eq!(guess("attrs"), ["attr", "attrs"]);
        assert_eq!(guess("Some.Dist-x"), ["some_dist_x"]);
    }
}
