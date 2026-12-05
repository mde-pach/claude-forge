//! Imports a project declares but the environment Forge type-checks with lacks (§10.4).
//!
//! A type checker reports an import it cannot resolve (its adapter's `diagnostics.unresolved`
//! says how: ty's `unresolved-import`, of the `pypi` ecosystem). When the module comes from a
//! dependency the project declares (its ecosystem's dependency sources: pyproject.toml,
//! requirements files, Pipfile, Poetry's tables), the code is right and the environment is not
//! set up: that is the person's to fix, a note, never a finding. An import of a package the
//! project does not declare stays a finding, and so does one of a declared dependency that is
//! installed: the checker's verdict on a module that package does not hold where it looks (a
//! module that does not exist in that release, or one the package only makes at run time).
//!
//! A distribution's modules are its ecosystem's code (`code.modules`): from its installed
//! metadata in the project's environment when it has it, else from its name. Nothing is read
//! unless a line names an unresolved import.

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::{Note, NoteKind};
use forge_detect::deps::{declared as declared_in, parse_manifest, reads};
use forge_packs::diagnostics::{Diagnostics, Unresolved};

/// The module an unresolved-import line names, and the form that read it. A relative import
/// (the form's `relative` prefix) is never a dependency's.
pub fn unresolved_module<'a>(
    line: &'a str,
    formats: &'a [(String, Diagnostics)],
) -> Option<(&'a Unresolved, &'a str)> {
    formats.iter().find_map(|(_, d)| {
        let u = d.unresolved.as_ref()?;
        let m = u.regex()?.captures(line)?.name("module")?.as_str();
        let relative = u.relative.as_deref().is_some_and(|r| m.starts_with(r));
        (!relative).then_some((u, m))
    })
}

/// The import names the project's declared dependencies of one ecosystem provide.
#[derive(Debug, Default, Clone)]
pub struct Declared {
    /// Import name (top-level module) → the distribution that provides it.
    by_module: BTreeMap<String, String>,
    /// The declared distributions installed in the project's environment.
    installed: std::collections::BTreeSet<String>,
}

impl Declared {
    /// What the project at `root` declares of `ecosystem`, mapped through its environment's
    /// metadata.
    pub fn of(root: &Path, ecosystem: &str) -> Declared {
        let dists = declared(root, ecosystem);
        if dists.is_empty() {
            return Declared::default();
        }
        let Some(code) = forge_packs::ecosystem::builtin()
            .ecosystems
            .get(ecosystem)
            .and_then(|e| e.code.modules.keys().next())
            .and_then(|n| forge_ecosystems::modules(n))
        else {
            return Declared::default();
        };
        let installed = (code.installed)(&crate::environment::package_dirs(root, ecosystem));
        let mut by_module = BTreeMap::new();
        let mut present = std::collections::BTreeSet::new();
        for d in dists {
            if installed.contains_key(&d) {
                present.insert(d.clone());
            }
            let names: Vec<String> = match installed.get(&d) {
                Some(n) if !n.is_empty() => n.iter().cloned().collect(),
                _ => (code.guess)(&d),
            };
            for n in names {
                by_module.entry(n).or_insert_with(|| d.clone());
            }
        }
        Declared {
            by_module,
            installed: present,
        }
    }

    /// Whether the declared distribution `dist` is installed in the project's environment.
    pub fn installed(&self, dist: &str) -> bool {
        self.installed.contains(dist)
    }

    /// The declared distribution providing `module` (`bs4.element` → `beautifulsoup4`).
    pub fn provider(&self, module: &str) -> Option<&str> {
        let top = module.split('.').next().unwrap_or(module);
        if top.is_empty() {
            return None;
        }
        self.by_module
            .get(top)
            .or_else(|| {
                // the guessed names are lower case; a module's own case may differ
                let lower = top.to_lowercase();
                self.by_module.get(&lower)
            })
            .map(String::as_str)
    }
}

/// `output` (a type checker's diagnostics, one per line) without the unresolved imports of
/// declared dependencies, and those dependencies (`dist (module)`, each once). The project's
/// declarations are read only for a line that names an unresolved import.
pub fn split(
    root: &Path,
    output: &str,
    formats: &[(String, Diagnostics)],
) -> (String, Vec<String>) {
    let mut declared: BTreeMap<String, Declared> = BTreeMap::new();
    let mut kept = String::new();
    let mut missing: Vec<String> = Vec::new();
    for line in output.lines() {
        if let Some((u, m)) = unresolved_module(line, formats) {
            let d = declared
                .entry(u.ecosystem.clone())
                .or_insert_with(|| Declared::of(root, &u.ecosystem));
            if let Some(d) = d.provider(m).filter(|p| !d.installed(p)) {
                let top = m.split('.').next().unwrap_or(m);
                let item = if top == d {
                    d.to_string()
                } else {
                    format!("{d} ({top})")
                };
                if !missing.contains(&item) {
                    missing.push(item);
                }
                continue;
            }
        }
        kept.push_str(line);
        kept.push('\n');
    }
    (kept, missing)
}

/// The note for dependencies the environment lacks.
pub fn missing_note(missing: &[String], rule: &str) -> Note {
    let n = Note::new(
        NoteKind::Environment,
        format!(
            "dependencies are not installed in the environment Forge type-checks with: {}; their imports are not checked until they are",
            missing.join(", ")
        ),
    );
    if rule.is_empty() { n } else { n.for_rule(rule) }
}

/// The distributions `root` declares of `ecosystem`, normalised as it says: the files its
/// dependency sources read at the root, and in the directories their globs name
/// (`requirements/*.txt`).
fn declared(root: &Path, ecosystem: &str) -> std::collections::BTreeSet<String> {
    let data = forge_packs::ecosystem::builtin();
    let mut out = std::collections::BTreeSet::new();
    let mut dirs: Vec<String> = vec![String::new()];
    for s in data
        .dependencies
        .iter()
        .filter(|s| s.ecosystem == ecosystem)
    {
        for g in s.files.as_slice() {
            if let Some((d, _)) = g.rsplit_once('/')
                && !d.contains(['*', '?', '[', '{'])
                && !dirs.iter().any(|x| x == &format!("{d}/"))
            {
                dirs.push(format!("{d}/"));
            }
        }
    }
    let mut own: Vec<String> = Vec::new();
    for prefix in &dirs {
        if let Ok(rd) = std::fs::read_dir(root.join(prefix)) {
            for e in rd.flatten() {
                own.push(format!("{prefix}{}", e.file_name().to_string_lossy()));
            }
        }
    }
    for f in own.iter().filter(|f| {
        data.dependencies
            .iter()
            .any(|s| s.ecosystem == ecosystem && reads(s, f))
    }) {
        if let Some(doc) = std::fs::read_to_string(root.join(f))
            .ok()
            .and_then(|t| parse_manifest(f, &t))
        {
            out.extend(declared_in(f, &doc).into_keys());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn declared_modules_by_name_and_table() {
        let d = tempfile::tempdir().unwrap();
        write(
            d.path(),
            "requirements.txt",
            "beautifulsoup4==4.12.3\nPyYAML>=6\nrequests\n",
        );
        write(
            d.path(),
            "pyproject.toml",
            "[tool.poetry.dependencies]\npython = \"^3.12\"\nscikit-learn = \"^1.5\"\n",
        );
        // a directory the dependency sources' globs name (requirements/*.txt)
        write(d.path(), "requirements/dev.txt", "httpx>=0.27\n");
        let x = Declared::of(d.path(), "pypi");
        assert_eq!(x.provider("httpx"), Some("httpx"));
        assert_eq!(x.provider("bs4"), Some("beautifulsoup4"));
        assert_eq!(x.provider("bs4.element"), Some("beautifulsoup4"));
        assert_eq!(x.provider("yaml"), Some("pyyaml"));
        assert_eq!(x.provider("requests"), Some("requests"));
        assert_eq!(x.provider("sklearn"), Some("scikit-learn"));
        assert_eq!(x.provider("numpy"), None);
    }

    #[test]
    fn installed_metadata_names_the_modules() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "requirements.txt", "Odd-Dist==1.0\n");
        write(
            d.path(),
            ".venv/lib/python3.12/site-packages/odd_dist-1.0.dist-info/RECORD",
            "oddmod/__init__.py,sha256=x,1\nodd_dist-1.0.dist-info/METADATA,,\n",
        );
        let x = Declared::of(d.path(), "pypi");
        assert_eq!(x.provider("oddmod"), Some("odd-dist"));
        assert_eq!(x.provider("odd_dist"), None);
    }

    #[test]
    fn split_keeps_undeclared_imports_and_other_errors() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "requirements.txt", "beautifulsoup4\n");
        let out = "app.py:2:6: error[unresolved-import] Cannot resolve imported module `bs4`\n\
                   app.py:3:8: error[unresolved-import] Cannot resolve imported module `numpy`\n\
                   app.py:4:1: error[invalid-assignment] Object of type `str` is not assignable\n\
                   app.py:5:1: error[unresolved-import] Cannot resolve imported module `.local`\n";
        let formats = forge_packs::diagnostics::of(&forge_packs::adapter::Adapters::builtin());
        let (kept, missing) = split(d.path(), out, &formats);
        assert_eq!(missing, ["beautifulsoup4 (bs4)"]);
        assert!(!kept.contains("`bs4`"), "{kept}");
        assert!(
            kept.contains("`numpy`") && kept.contains("invalid-assignment"),
            "{kept}"
        );
        assert!(kept.contains("`.local`"), "{kept}");
    }
}
