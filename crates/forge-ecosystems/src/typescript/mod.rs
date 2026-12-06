//! The `typescript` pack's ecosystem code (`npm`): package.json's ranges and pinned package manager, the locks of
//! npm, pnpm, Yarn and Bun, and npm's scoped names; versions as npm ranges.

mod tsscan;
mod types;

use std::sync::LazyLock;

use forge_sdk::Registry;
use forge_sdk::ecosystem::{
    Declared, FormInput, FormRead, InstallLayout, KeyAt, Locked, NamesCode, Pin, Unreadable, Unwritable, WriteDepsInput,
    WrittenFile,
};
use forge_sdk::kind;
use forge_sdk::version::DepVersion;
use regex::Regex;
use serde_json::Value;

/// Registers the typescript pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("ranges", ranges)
        .add::<kind::Form>("pin", pin)
        .add::<kind::LockReader>("npm-lock", npm_lock)
        .add::<kind::LockReader>("pnpm-lock", pnpm_lock)
        .add::<kind::LockReader>("yarn-lock", yarn_lock)
        .add::<kind::LockReader>("bun-lock", bun_lock)
        .add::<kind::Names>("scoped", SCOPED)
        .add::<kind::TypeService>("typescript", types::TYPESCRIPT)
        .add::<kind::WriteDeps>("package-json-deps", package_json_deps);
}

/// Names `scoped`: as written; `@scope/*` names any package of the scope, installed in the scope's directory.
const SCOPED: NamesCode = NamesCode { normalise: str::to_owned, wildcard: scope_prefix, layout: InstallLayout::Scoped };

fn scope_prefix(name: &str) -> Option<&str> {
    name.strip_suffix('*').filter(|s| s.ends_with('/'))
}

/// Form `ranges`: name → an npm range (a `*` key: a list of such tables); an entry that is not a string is no
/// dependency.
fn ranges(input: &FormInput<'_>) -> FormRead {
    let tables: Vec<&Value> = match (input.value, input.at) {
        (Value::Array(a), KeyAt::Star) => a.iter().collect(),
        (other, _) => vec![other],
    };
    let deps = tables
        .into_iter()
        .flat_map(|t| t.as_object().into_iter().flatten())
        .filter_map(|(name, spec)| {
            spec.as_str().map(|range| Declared { name: name.clone(), version: DepVersion::npm_lowest(range) })
        })
        .collect();
    FormRead { deps, pin: None }
}

/// Form `pin`: the package manager pinned, `name@version` (`pnpm@9.1.0+sha…`), or `{name, version}`.
fn pin(input: &FormInput<'_>) -> FormRead {
    let pin = read_pin(input.value).map(|(name, written)| {
        let version = match DepVersion::npm_lowest(&written) {
            DepVersion::Unknown => DepVersion::coerce(&written),
            known => known,
        };
        Pin { name, written, version }
    });
    FormRead { deps: Vec::new(), pin }
}

fn read_pin(v: &Value) -> Option<(String, String)> {
    static SPEC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(@?[^@\s]+)@([^+\s]*)").expect("a valid regex"));
    let spec = match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => {
            let name = v.get("name")?.as_str()?;
            format!("{name}@{}", v.get("version").and_then(Value::as_str).unwrap_or(""))
        }
        _ => return None,
    };
    let c = SPEC.captures(&spec)?;
    Some((c[1].to_owned(), c[2].to_owned()))
}

fn locked(name: &str, version: &str) -> Locked {
    Locked { name: name.to_owned(), version: DepVersion::coerce(version) }
}

/// Lock reader `bun-lock`: bun.lock (JSONC), `packages: {name: ["name@1.2.3", …]}`, nested resolutions skipped.
fn bun_lock(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let v = forge_core::jsonc::parse(text).map_err(|e| Unreadable(e.to_string()))?;
    let mut out = Vec::new();
    for (name, entry) in v.get("packages").and_then(Value::as_object).into_iter().flatten() {
        if name.contains('/') && !name.starts_with('@') {
            continue;
        }
        let spec = entry.get(0).and_then(Value::as_str).unwrap_or("");
        if let Some(at) = spec.rfind('@').filter(|&at| at > 0) {
            out.push(locked(name, &spec[at + 1..]));
        }
    }
    Ok(out)
}

/// Lock reader `npm-lock`: package-lock.json, v2/v3 `packages["node_modules/<name>"]`, else v1 `dependencies`.
fn npm_lock(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let v: Value = serde_json::from_str(text).map_err(|e| Unreadable(e.to_string()))?;
    let version = |p: &Value| p.get("version").and_then(Value::as_str).map(str::to_owned);
    let mut out: Vec<Locked> = v
        .get("packages")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(key, p)| {
            let name = key.strip_prefix("node_modules/").filter(|n| !n.contains("/node_modules/"))?;
            Some(locked(name, &version(p)?))
        })
        .collect();
    if out.is_empty() {
        out = v
            .get("dependencies")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(name, p)| Some(locked(name, &version(p)?)))
            .collect();
    }
    Ok(out)
}

/// Lock reader `pnpm-lock`: pnpm-lock.yaml, each importer's dependencies (`{specifier, version: "1.2.3(peer@x)"}`,
/// or a plain version in lock format 5), the root importer first.
fn pnpm_lock(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let v = forge_core::yaml::parse_strict(text).map_err(|e| Unreadable(e.to_string()))?.value;
    let mut importers: Vec<&Value> = Vec::new();
    match v.get("importers").and_then(Value::as_object) {
        Some(imp) => {
            importers.extend(imp.get("."));
            importers.extend(imp.iter().filter(|(k, _)| *k != ".").map(|(_, v)| v));
        }
        None => importers.push(&v),
    }
    let mut out = Vec::new();
    for imp in importers {
        for key in ["dependencies", "devDependencies", "optionalDependencies"] {
            for (name, d) in imp.get(key).and_then(Value::as_object).into_iter().flatten() {
                let ver = match d {
                    Value::String(s) => s.as_str(),
                    _ => d.get("version").and_then(Value::as_str).unwrap_or(""),
                };
                let ver = ver.split('(').next().unwrap_or("");
                if ver.starts_with(|c: char| c.is_ascii_digit()) {
                    out.push(locked(name, ver));
                }
            }
        }
    }
    Ok(out)
}

/// Lock reader `yarn-lock`: yarn.lock, classic (`version "1.2.3"`) and Berry (`version: 1.2.3`).
fn yarn_lock(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let mut out = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some(head) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
            names = head
                .split(", ")
                .filter_map(|spec| {
                    let spec = spec.trim().trim_matches('"');
                    let at = spec.get(1..)?.find('@')? + 1;
                    Some(spec[..at].to_owned())
                })
                .collect();
            continue;
        }
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("version ").or_else(|| t.strip_prefix("version: ")) {
            let ver = rest.trim().trim_matches('"');
            out.extend(names.drain(..).map(|n| locked(&n, ver)));
        }
    }
    Ok(out)
}

/// The manifest a rule test's project declares its npm packages in.
const PACKAGE_JSON: &str = "package.json";

/// Write-deps `package-json-deps` (resolution 156): the case's `package.json` (else a minimal private package)
/// with each package added to `dependencies` at its exact version.
pub fn package_json_deps(input: &WriteDepsInput<'_>) -> Result<Vec<WrittenFile>, Unwritable> {
    let mut doc: Value = match input.files.get(PACKAGE_JSON) {
        Some(text) => serde_json::from_str(text).map_err(|e| Unwritable(format!("{PACKAGE_JSON}: {e}")))?,
        None => serde_json::json!({"name": "forge-test", "version": "0.0.0", "private": true}),
    };
    let root = doc.as_object_mut().ok_or_else(|| Unwritable(format!("{PACKAGE_JSON} is not an object")))?;
    // a package the manifest declares already keeps the case's own range (the case may test it)
    let declared: Vec<String> = ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"]
        .iter()
        .filter_map(|t| root.get(*t).and_then(Value::as_object))
        .flat_map(|t| t.keys().cloned())
        .collect();
    let deps = root
        .entry("dependencies")
        .or_insert_with(|| Value::Object(serde_json::Map::new()))
        .as_object_mut()
        .ok_or_else(|| Unwritable(format!("{PACKAGE_JSON}: dependencies is not an object")))?;
    for d in input.deps.iter().filter(|d| !declared.contains(&d.name)) {
        deps.insert(d.name.clone(), Value::String(d.version.clone()));
    }
    let mut text = serde_json::to_string_pretty(&doc).map_err(|e| Unwritable(e.to_string()))?;
    text.push('\n');
    Ok(vec![WrittenFile { path: PACKAGE_JSON.to_owned(), text }])
}
