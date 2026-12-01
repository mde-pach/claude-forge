//! A place's files as the ecosystem data reads them (§5.3, §5.4): the dependencies its sources
//! declare, the package manager it pins, and its facts. A fact's value is the first of its
//! signals that holds, by rank (`signals:` in the packs' `ecosystem.yaml`), else its
//! `otherwise`: the precedence is data, this is only the evaluator.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use forge_packs::ecosystem::{At, Cond, Data, DepSource, Form, Format, Kind, Signal};
use forge_packs::glob::glob_match;
use forge_packs::model::Ecosystem;
use serde_json::Value;

use crate::deps::{Deps, merge, parse_format_as, read_source};

/// One place (the root, or a workspace package) and the repository's root.
pub struct DirCtx<'a> {
    pub data: &'a Data,
    /// The place's directory.
    pub dir: &'a Path,
    pub repo: &'a Path,
    /// Its own files, relative to `dir`.
    pub own: &'a [String],
    docs: RefCell<HashMap<(PathBuf, u8), Option<Value>>>,
}

/// A parse error of a strict source's file at the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub file: String,
    pub message: String,
}

fn has_wildcard(g: &str) -> bool {
    g.contains(['*', '?', '[', '{'])
}

fn format_key(f: Format) -> u8 {
    match f {
        Format::Toml => 0,
        Format::Json => 1,
        Format::Text => 2,
    }
}

impl<'a> DirCtx<'a> {
    pub fn new(data: &'a Data, dir: &'a Path, repo: &'a Path, own: &'a [String]) -> DirCtx<'a> {
        DirCtx {
            data,
            dir,
            repo,
            own,
            docs: RefCell::new(HashMap::new()),
        }
    }

    fn base(&self, at: At) -> &Path {
        match at {
            At::Package => self.dir,
            At::Root => self.repo,
        }
    }

    /// A file parsed (leniently), memoized; None when missing or not of that format.
    fn doc(&self, path: &Path, format: Format) -> Option<Value> {
        let key = (path.to_path_buf(), format_key(format));
        if let Some(v) = self.docs.borrow().get(&key) {
            return v.clone();
        }
        let v = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| parse_format_as(format, &t, false).ok());
        self.docs.borrow_mut().insert(key, v.clone());
        v
    }

    /// The files a source reads at a place, relative to it: each name without wildcards that
    /// exists, and (in the package) its own files matching a glob.
    fn source_files(&self, s: &DepSource, at: At) -> Vec<String> {
        let base = self.base(at);
        let mut out = Vec::new();
        for g in s.files.as_slice() {
            if !has_wildcard(g) {
                if base.join(g).exists() {
                    out.push(g.clone());
                }
            } else if at == At::Package {
                out.extend(self.own.iter().filter(|f| glob_match(g, f)).cloned());
            }
        }
        out
    }

    /// The root's strict sources' files parse (the first error, by file name).
    pub fn check_strict(&self) -> Result<(), ManifestError> {
        let mut files: Vec<(&String, Format)> = self
            .data
            .dependencies
            .iter()
            .filter(|s| s.strict)
            .flat_map(|s| s.files.as_slice().iter().map(move |f| (f, s.format)))
            .filter(|(f, _)| !has_wildcard(f))
            .collect();
        files.sort();
        files.dedup();
        for (f, format) in files {
            let path = self.dir.join(f);
            if !path.exists() {
                continue;
            }
            let err = |message: String| ManifestError {
                file: f.clone(),
                message,
            };
            let text = std::fs::read_to_string(&path).map_err(|e| err(e.to_string()))?;
            let v = parse_format_as(format, &text, true).map_err(err)?;
            self.docs
                .borrow_mut()
                .insert((path, format_key(format)), Some(v));
        }
        Ok(())
    }

    /// What one source declares at a place, and the package manager it pins.
    fn source(&self, s: &DepSource, at: At) -> (Deps, Option<(String, String)>) {
        let mut out = Deps::new();
        let mut pin = None;
        for f in self.source_files(s, at) {
            let path = self.base(at).join(&f);
            let doc = match s.format {
                Format::Text => std::fs::read_to_string(&path).ok().map(Value::String),
                other => self.doc(&path, other),
            };
            let Some(doc) = doc else { continue };
            let (deps, p) = read_source(s, &doc);
            merge(&mut out, deps, false);
            if p.is_some() {
                pin = p;
            }
        }
        (out, pin)
    }

    /// The place's declared dependencies, by ecosystem: each source in rank order, a name's
    /// first declaration staying unless the source `replaces`.
    pub fn dependencies(&self) -> BTreeMap<Ecosystem, Deps> {
        let mut out: BTreeMap<Ecosystem, Deps> = BTreeMap::new();
        for s in &self.data.dependencies {
            let (deps, _) = self.source(s, At::Package);
            merge(out.entry(s.ecosystem).or_default(), deps, s.replaces);
        }
        out
    }

    /// The package manager the place's manifest pins (the last pin found).
    pub fn pin(&self, at: At) -> Option<(String, String)> {
        let mut pin = None;
        for s in self
            .data
            .dependencies
            .iter()
            .filter(|s| s.read.iter().any(|r| r.form == Form::Pin))
        {
            if let (_, Some(p)) = self.source(s, at) {
                pin = Some(p);
            }
        }
        pin
    }

    /// Every declared fact, in order.
    pub fn facts(&self) -> BTreeMap<String, String> {
        let values = self.data.fact_values();
        let mut out = BTreeMap::new();
        for (name, decl) in &self.data.facts {
            let v = self
                .data
                .signals
                .get(name)
                .into_iter()
                .flatten()
                .find_map(|s| self.signal(s, &values[name], &out))
                .unwrap_or_else(|| decl.otherwise.clone());
            out.insert(name.clone(), v);
        }
        out
    }

    /// The value a signal gives, when it holds.
    fn signal(
        &self,
        s: &Signal,
        values: &[String],
        known: &BTreeMap<String, String>,
    ) -> Option<String> {
        let facts_hold = s
            .facts
            .iter()
            .all(|(name, want)| known.get(name).is_some_and(|v| want.as_slice().contains(v)));
        if !facts_hold {
            return None;
        }
        if s.pinned {
            return s
                .in_
                .iter()
                .find_map(|at| self.pin(*at).map(|(n, _)| n).filter(|n| values.contains(n)));
        }
        let holds = s.any.is_empty() || s.any.iter().any(|c| self.cond(c, &s.in_));
        holds.then(|| s.value.clone()).flatten()
    }

    /// Whether a condition on files holds in one of `places` (a signal's `any` item).
    pub fn holds(&self, c: &Cond, places: &[At]) -> bool {
        self.cond(c, places)
    }

    fn cond(&self, c: &Cond, places: &[At]) -> bool {
        if let Some(name) = &c.pin {
            // the first place pinning that package manager decides
            let Some((_, version)) = places
                .iter()
                .find_map(|at| self.pin(*at).filter(|(n, _)| n == name))
            else {
                return false;
            };
            return match &c.version {
                None => true,
                Some(range) => {
                    let v = crate::versions::coerce(&version);
                    !v.is_empty() && crate::versions::satisfies(&v, Some(range))
                }
            };
        }
        if let Some(name) = &c.declares {
            let Some(s) = self.data.dependency_source(name) else {
                return false;
            };
            return places.iter().any(|at| !self.source(s, *at).0.is_empty());
        }
        if !c.files.is_empty() {
            return self.own.iter().any(|f| {
                c.files.iter().any(|g| glob_match(g, f))
                    && c.regex.as_ref().is_none_or(|re| {
                        let text = std::fs::read_to_string(self.dir.join(f)).unwrap_or_default();
                        regex::Regex::new(re).is_ok_and(|r| r.is_match(&text))
                    })
            });
        }
        let Some(file) = &c.file else { return false };
        places.iter().any(|at| {
            let path = self.base(*at).join(file);
            // YAML is no manifest format: `Text` stands for it here
            let keyed = [
                (Format::Toml, &c.toml),
                (Format::Json, &c.json),
                (Format::Text, &c.yaml),
            ];
            if let Some((format, key)) = keyed
                .into_iter()
                .find_map(|(f, k)| k.as_ref().map(|k| (f, k)))
            {
                let doc = if format == Format::Text {
                    std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|t| forge_packs::yaml::parse_strict(&t).ok())
                        .map(|p| p.value)
                } else {
                    self.doc(&path, format)
                };
                let Some(doc) = doc else { return false };
                let v = if key.is_empty() {
                    Some(doc)
                } else {
                    crate::roles::navigate(&doc, key)
                };
                return v.is_some_and(|v| c.is.is_none_or(|k| is_kind(&v, k)));
            }
            if let Some(re) = &c.regex {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                return path.is_file() && regex::Regex::new(re).is_ok_and(|r| r.is_match(&text));
            }
            path.is_file()
        })
    }
}

/// Whether a value is of a kind.
pub fn is_kind(v: &Value, k: Kind) -> bool {
    match k {
        Kind::String => v.is_string(),
        Kind::List => v.is_array(),
        Kind::Table => v.is_object(),
        Kind::Null => v.is_null(),
    }
}

/// The facts of `dir` (own files: `own`, relative to it) in `repo`, from the built-in
/// ecosystem data.
pub fn facts_of(dir: &Path, repo: &Path, own: &[String]) -> BTreeMap<String, String> {
    DirCtx::new(forge_packs::ecosystem::builtin(), dir, repo, own).facts()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(files: &[(&str, &str)], fact: &str) -> String {
        let t = tempfile::tempdir().unwrap();
        let mut own = Vec::new();
        for (f, text) in files {
            let p = t.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
            own.push(f.to_string());
        }
        facts_of(t.path(), t.path(), &own)[fact].clone()
    }

    /// Every case of the design's "Python packaging" decision.
    #[test]
    fn python_pm_table() {
        let project = "[project]\nname = \"x\"\ndependencies = [\"httpx\"]\n";
        let poetry = "[tool.poetry]\nname = \"x\"\n[tool.poetry.dependencies]\npython = \"^3.12\"\ndjango = \"^5\"\n";
        let poetry_python_only =
            "[tool.poetry]\nname = \"x\"\n[tool.poetry.dependencies]\npython = \"^3.12\"\n";
        let tool_only = "[tool.ruff]\nline-length = 100\n";
        let uv_settings = "[project]\nname = \"x\"\n\n[tool.uv]\npackage = false\n";
        for (files, want) in [
            (vec![("uv.lock", ""), ("pyproject.toml", project)], "uv"),
            (
                vec![("poetry.lock", ""), ("pyproject.toml", poetry)],
                "poetry",
            ),
            (vec![("pyproject.toml", poetry)], "poetry"),
            (vec![("pyproject.toml", poetry_python_only)], "none"),
            (vec![("pdm.lock", ""), ("pyproject.toml", project)], "pdm"),
            (vec![("Pipfile.lock", "{}"), ("Pipfile", "")], "pipenv"),
            (
                vec![("Pipfile", "[packages]\nrequests = \"*\"\n")],
                "pipenv",
            ),
            (vec![("pyproject.toml", project)], "pyproject"),
            (vec![("pyproject.toml", uv_settings)], "uv"),
            (vec![("pyproject.toml", project), ("uv.toml", "")], "uv"),
            (
                vec![
                    ("pyproject.toml", project),
                    ("requirements-dev.txt", "pytest\n"),
                ],
                "pyproject",
            ),
            (vec![("requirements.txt", "flask\n")], "pip"),
            (
                vec![
                    ("requirements-dev.txt", "pytest\n"),
                    ("pyproject.toml", tool_only),
                ],
                "pip",
            ),
            (vec![("requirements/base.txt", "flask\n")], "pip"),
            (vec![("pyproject.toml", tool_only)], "none"),
            (vec![("main.py", "print(1)\n")], "none"),
            (vec![], "none"),
            (vec![("setup.py", "")], "pip"),
        ] {
            assert_eq!(case(&files, "python.pm"), want, "{files:?}");
        }
    }

    #[test]
    fn requirements_entries() {
        for (text, want) in [
            (
                "flask==3.0.0\nrequests==2.31.0 ; python_version > '3'\n",
                "pinned",
            ),
            ("flask==3.0.0\ndjango>=5\n", "unpinned"),
            ("-r base.txt\n# only options\n\n", "none"),
            ("uvicorn[standard]~=0.30\n", "unpinned"),
            ("pkg @ https://x/y.whl\n", "pinned"),
            ("requests\r\n", "unpinned"),
        ] {
            assert_eq!(
                case(&[("requirements.txt", text)], "python.requirements"),
                want,
                "{text:?}"
            );
        }
    }

    #[test]
    fn js_pm_cases() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let js = |own: &[&str]| {
            let own: Vec<String> = own.iter().map(|s| s.to_string()).collect();
            facts_of(d, d, &own)["js.pm"].clone()
        };
        assert_eq!(js(&[]), "none");
        std::fs::write(d.join("package.json"), r#"{"name": "x"}"#).unwrap();
        assert_eq!(js(&[]), "npm");
        std::fs::write(d.join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(js(&[]), "pnpm");
        std::fs::write(
            d.join("package.json"),
            r#"{"packageManager": "yarn@4.1.0"}"#,
        )
        .unwrap();
        assert_eq!(js(&[]), "yarn");
        std::fs::write(d.join("package.json"), r#"{"name": "x"}"#).unwrap();
        std::fs::write(d.join("bun.lock"), "").unwrap();
        assert_eq!(js(&[]), "bun");
        // no lock: the package manager's config
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::write(d.join("package.json"), r#"{"name": "x"}"#).unwrap();
        std::fs::write(d.join("pnpm-workspace.yaml"), "packages: []\n").unwrap();
        assert_eq!(facts_of(d, d, &[])["js.pm"], "pnpm");
    }

    /// A workspace package's own lock wins over the root's, whatever their managers.
    #[test]
    fn the_package_lock_comes_before_the_root_lock() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let pkg = root.join("p");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(root.join("bun.lock"), "").unwrap();
        std::fs::write(pkg.join("pnpm-lock.yaml"), "").unwrap();
        std::fs::write(pkg.join("package.json"), "{}").unwrap();
        assert_eq!(facts_of(&pkg, root, &[])["js.pm"], "pnpm");
    }

    #[test]
    fn yarn_lines() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let line = |pkg: &str| {
            std::fs::write(d.join("package.json"), pkg).unwrap();
            facts_of(d, d, &[])["js.yarn"].clone()
        };
        assert_eq!(line(r#"{"name": "x"}"#), "none");
        std::fs::write(d.join("yarn.lock"), "").unwrap();
        assert_eq!(line(r#"{"name": "x"}"#), "classic");
        assert_eq!(
            line(r#"{"packageManager": "yarn@4.12.0+sha512.x"}"#),
            "berry"
        );
        assert_eq!(line(r#"{"packageManager": "yarn@1.22.22"}"#), "classic");
        assert_eq!(line(r#"{"packageManager": "yarn@"}"#), "classic");
        std::fs::write(d.join(".yarnrc.yml"), "nodeLinker: node-modules\n").unwrap();
        assert_eq!(line(r#"{"packageManager": "yarn@1.22.22"}"#), "berry");
    }
}
