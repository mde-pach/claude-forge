//! Dependencies a directory declares, where the ecosystem data's dependency sources say
//! (`dependencies:` in the packs' `ecosystem.yaml`: package.json, pyproject.toml, requirements
//! files, Pipfile …). Each entry is read by the form its source names, which is code of the
//! ecosystem's pack (`forge-ecosystems`: PEP 508 requirements, npm ranges …); the names are
//! normalised as the ecosystem says (`names`). Each name maps to the lowest version its specifier
//! admits (`""` when unknown).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use forge_ecosystems::Names;
use forge_packs::ecosystem::{Data, DepSource, Format};
use forge_packs::model::Ecosystem;

pub type Deps = BTreeMap<String, String>;

/// What the dependency sources reading `file` (a path relative to its package: `pyproject.toml`,
/// `requirements/dev.txt`) declare in its parsed document (a file of format `text`: its text as
/// a string), from the built-in ecosystem data.
pub fn declared(file: &str, doc: &Value) -> Deps {
    declared_with(forge_packs::ecosystem::builtin(), file, doc)
}

/// [`declared`], with the given ecosystem data.
pub fn declared_with(data: &Data, file: &str, doc: &Value) -> Deps {
    let mut out = Deps::new();
    for s in data.dependencies.iter().filter(|s| reads(s, file)) {
        merge(
            &mut out,
            read_source(
                s,
                doc,
                forge_ecosystems::names(data.names(s.ecosystem.as_str())),
            )
            .0,
            s.replaces,
        );
    }
    out
}

/// Whether a dependency source reads `file` (relative to its package).
pub fn reads(s: &DepSource, file: &str) -> bool {
    s.files.as_slice().iter().any(|g| {
        if g.contains(['*', '?', '[', '{']) {
            forge_packs::glob::glob_match(g, file)
        } else {
            g == file
        }
    })
}

/// The ecosystem whose manifest `path` is (any directory: `svc/package.json`), from the
/// built-in ecosystem data.
pub fn manifest_ecosystem(path: &str) -> Option<Ecosystem> {
    let data = forge_packs::ecosystem::builtin();
    data.dependencies
        .iter()
        .find(|s| {
            s.files
                .as_slice()
                .iter()
                .any(|g| forge_packs::glob::glob_match(&format!("**/{g}"), path))
        })
        .map(|s| s.ecosystem.clone())
}

/// The version of package `name` installed in `dir`'s environment of `eco`, as its manifest
/// says (the ecosystem's `installed`: `node_modules/<name>/package.json`'s `version`).
pub fn installed_version(dir: &std::path::Path, eco: &str, name: &str) -> Option<String> {
    let d = forge_packs::ecosystem::builtin();
    let (env, inst) = (d.environment(eco)?, d.installed(eco)?);
    if inst.format == Format::Json {
        // the package its manifest names, which an alias can install under another folder
        let layout = forge_engine::types::PackageLayout {
            dir: env.dir.clone(),
            manifest: inst.manifest.clone(),
            version: inst.version.clone(),
            name: inst.name.clone(),
        };
        return forge_engine::types::package_in(dir, name, &layout).map(|p| p.version);
    }
    let text = std::fs::read_to_string(dir.join(&env.dir).join(name).join(&inst.manifest)).ok()?;
    let doc = parse_format_as(inst.format, &text, true).ok()?;
    crate::roles::navigate(&doc, &inst.version)?
        .as_str()
        .map(str::to_owned)
}

/// The version of package `name` the project at `dir` runs: its install's (the ecosystem's
/// `installed` manifest in its environment), else the one `declared` (the root's dependencies)
/// gives.
pub fn project_version(
    dir: &std::path::Path,
    eco: &str,
    name: &str,
    declared: &Deps,
) -> Option<String> {
    installed_version(dir, eco, name).or_else(|| declared.get(name).cloned())
}

/// A manifest's text parsed as the sources reading `file` say (`None`: it does not parse).
pub fn parse_manifest(file: &str, text: &str) -> Option<Value> {
    let data = forge_packs::ecosystem::builtin();
    let s = data.dependencies.iter().find(|s| reads(s, file))?;
    parse_format(s.format, text).ok()
}

/// A text in a manifest format (JSON: with comments, unless `strict`); the error says why it
/// is not one.
pub fn parse_format(format: Format, text: &str) -> Result<Value, String> {
    parse_format_as(format, text, false)
}

pub fn parse_format_as(format: Format, text: &str, strict: bool) -> Result<Value, String> {
    match format {
        Format::Toml => parse_toml(text).map_err(|e| format!("not valid TOML: {e}")),
        Format::Json if strict => {
            serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))
        }
        Format::Json => crate::jsonc::parse(text).map_err(|e| format!("not valid JSON: {e}")),
        Format::Text => Ok(Value::String(text.to_string())),
    }
}

/// Adds a file's declarations: the first declaration of a name stays, unless `replaces`.
pub fn merge(out: &mut Deps, add: Deps, replaces: bool) {
    for (k, v) in add {
        if replaces {
            out.insert(k, v);
        } else {
            out.entry(k).or_insert(v);
        }
    }
}

/// What one source declares in a document (each entry in turn, read by its form: the last
/// declaration of a name wins; the package manager pinned last counts, at its version), and that
/// pin (its name and version as written). A form no built-in code has reads nothing.
pub fn read_source(s: &DepSource, doc: &Value, names: Names) -> (Deps, Option<(String, String)>) {
    let mut out = Deps::new();
    let mut pin = None;
    for r in &s.read {
        let v = match &r.key {
            Some(k) => crate::roles::navigate(doc, k),
            None => Some(doc.clone()),
        };
        let (Some(v), Some(form)) = (v, forge_ecosystems::form(&r.form)) else {
            continue;
        };
        let star = r.key.as_deref().is_some_and(|k| k.contains('*'));
        let read = form(&v, star);
        for (n, ver) in read.deps {
            let name = names.normalise(&n);
            if r.skip
                .iter()
                .any(|x| x.eq_ignore_ascii_case(&n) || x.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            out.insert(name, ver);
        }
        if read.pin.is_some() {
            pin = read.pin;
        }
    }
    if let Some(p) = &pin {
        out.insert(p.name.clone(), p.version.clone());
    }
    (out, pin.map(|p| (p.name, p.written)))
}

/// A TOML file as JSON (`None` when missing or not TOML).
pub fn read_toml(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_toml(&text).ok()
}

pub use forge_packs::formats::{parse_toml, toml_to_json};

/// A JSON (or JSONC) file (`None` when missing or invalid).
pub fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    crate::jsonc::parse(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pyproject_and_poetry() {
        let t = parse_toml(
            r#"
[project]
dependencies = ["FastAPI[all]>=0.110", "sqlalchemy==2.0.30"]
[project.optional-dependencies]
x = ["httpx~=0.27"]
[dependency-groups]
dev = ["pytest>=8", {include-group = "x"}]
[tool.poetry.dependencies]
python = "^3.12"
Django = "^5.0"
celery = {version = "~5.3", extras = ["redis"]}
[tool.poetry.group.test.dependencies]
pytest-django = "4.8.0"
"#,
        )
        .unwrap();
        let d = declared("pyproject.toml", &t);
        assert_eq!(d["fastapi"], "0.110.0");
        assert_eq!(d["sqlalchemy"], "2.0.30");
        assert_eq!(d["httpx"], "0.27.0");
        assert_eq!(d["pytest"], "8.0.0");
        assert_eq!(d["django"], "5.0.0");
        assert_eq!(d["celery"], "5.3.0");
        assert_eq!(d["pytest-django"], "4.8.0");
        assert!(!d.contains_key("python"));
    }

    #[test]
    fn requirements_and_npm() {
        let d = declared(
            "requirements/dev.txt",
            &json!(
                "# c\n-r base.txt\nrequests==2.31.0 ; python_version > '3'\nflask  # web\n-e .\ngit+https://x/y\npkg @ https://x\n"
            ),
        );
        assert_eq!(d["requests"], "2.31.0");
        assert_eq!(d["flask"], "");
        assert_eq!(d["pkg"], "");
        assert_eq!(d.len(), 3);
        let n = declared(
            "package.json",
            &json!({"dependencies": {"next": "^15.1.0", "x": "workspace:*"}, "packageManager": "pnpm@9.1.0+sha256.abc"}),
        );
        assert_eq!(n["next"], "15.1.0");
        assert_eq!(n["x"], "");
        assert_eq!(n["pnpm"], "9.1.0");
    }
}
