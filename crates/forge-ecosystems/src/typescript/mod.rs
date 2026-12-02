//! The `typescript` pack's ecosystem code (`npm`): package.json's ranges and pinned package
//! manager, and the locks of npm, pnpm, Yarn and Bun; versions as npm ranges.

pub mod tsscan;
pub mod types;

use std::sync::LazyLock;

use forge_packs::version::{coerce, lowest};
use regex::Regex;
use serde_json::Value;

use crate::{Pin, Read};

/// Names `scoped`: as written; `@scope/*` names any package of the scope, and a scope's
/// packages are installed in its directory.
pub fn scoped() -> crate::Names {
    crate::Names {
        wildcard: |name| name.strip_suffix('*').filter(|s| s.ends_with('/')),
        scoped: true,
        ..crate::Names::EXACT
    }
}

/// Form `ranges`: name → an npm range (a `*` key: a list of such tables); an entry that is not
/// a string is no dependency.
pub fn ranges(v: &Value, star: bool) -> Read {
    let tables: Vec<&Value> = match v {
        Value::Array(a) if star => a.iter().collect(),
        other => vec![other],
    };
    let mut deps = Vec::new();
    for t in tables {
        for (n, spec) in t.as_object().into_iter().flatten() {
            if let Some(range) = spec.as_str() {
                deps.push((n.clone(), lowest(range)));
            }
        }
    }
    Read { deps, pin: None }
}

/// Form `pin`: the package manager pinned, `name@version` (`pnpm@9.1.0+sha…`), or
/// `{name, version}`.
pub fn pin(v: &Value, _star: bool) -> Read {
    Read {
        deps: Vec::new(),
        pin: read_pin(v).map(|(name, written)| {
            let v = lowest(&written);
            let version = if v.is_empty() { coerce(&written) } else { v };
            Pin {
                name,
                written,
                version,
            }
        }),
    }
}

fn read_pin(v: &Value) -> Option<(String, String)> {
    static SPEC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(@?[^@\s]+)@([^+\s]*)").expect("regex"));
    let spec = match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => {
            let name = v.get("name")?.as_str()?;
            format!(
                "{name}@{}",
                v.get("version").and_then(Value::as_str).unwrap_or("")
            )
        }
        _ => return None,
    };
    let c = SPEC.captures(&spec)?;
    Some((c[1].to_string(), c[2].to_string()))
}

/// Lock reader `bun-lock`: bun.lock (JSONC), `packages: {name: ["name@1.2.3", …]}`, nested
/// resolutions skipped.
pub fn bun_lock(text: &str) -> Vec<(String, String)> {
    let Ok(v) = forge_packs::jsonc::parse(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, entry) in v
        .get("packages")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if name.contains('/') && !name.starts_with('@') {
            continue;
        }
        let spec = entry.get(0).and_then(Value::as_str).unwrap_or("");
        if let Some(at) = spec.rfind('@').filter(|&at| at > 0) {
            out.push((name.clone(), spec[at + 1..].to_string()));
        }
    }
    out
}

/// Lock reader `npm-lock`: package-lock.json, v2/v3 `packages["node_modules/<name>"]`, v1
/// `dependencies`.
pub fn npm_lock(text: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, p) in v
        .get("packages")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(name) = key.strip_prefix("node_modules/") else {
            continue;
        };
        if name.contains("/node_modules/") {
            continue;
        }
        if let Some(ver) = p.get("version").and_then(Value::as_str) {
            out.push((name.to_string(), ver.to_string()));
        }
    }
    if out.is_empty() {
        for (name, p) in v
            .get("dependencies")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(ver) = p.get("version").and_then(Value::as_str) {
                out.push((name.clone(), ver.to_string()));
            }
        }
    }
    out
}

/// Lock reader `pnpm-lock`: pnpm-lock.yaml, each importer's dependencies (`{specifier, version:
/// "1.2.3(peer@x)"}`, or a plain version in lock format 5), the root importer first.
pub fn pnpm_lock(text: &str) -> Vec<(String, String)> {
    let Ok(parsed) = forge_packs::yaml::parse_strict(text) else {
        return Vec::new();
    };
    let v = parsed.value;
    let mut importers: Vec<&Value> = Vec::new();
    if let Some(imp) = v.get("importers").and_then(Value::as_object) {
        importers.extend(imp.get("."));
        importers.extend(imp.iter().filter(|(k, _)| *k != ".").map(|(_, v)| v));
    } else {
        importers.push(&v);
    }
    let mut out = Vec::new();
    for imp in importers {
        for key in ["dependencies", "devDependencies", "optionalDependencies"] {
            for (name, d) in imp
                .get(key)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                let ver = match d {
                    Value::String(s) => s.as_str(),
                    _ => d.get("version").and_then(Value::as_str).unwrap_or(""),
                };
                let ver = ver.split('(').next().unwrap_or("");
                if ver.starts_with(|c: char| c.is_ascii_digit()) {
                    out.push((name.clone(), ver.to_string()));
                }
            }
        }
    }
    out
}

/// Lock reader `yarn-lock`: yarn.lock, classic (`version "1.2.3"`) and Berry (`version: 1.2.3`).
pub fn yarn_lock(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(' ') && line.ends_with(':') {
            names = line[..line.len() - 1]
                .split(", ")
                .filter_map(|spec| {
                    let spec = spec.trim().trim_matches('"');
                    let at = spec[1..].find('@')? + 1;
                    Some(spec[..at].to_string())
                })
                .collect();
            continue;
        }
        let t = line.trim_start();
        if let Some(rest) = t
            .strip_prefix("version ")
            .or_else(|| t.strip_prefix("version: "))
        {
            let ver = rest.trim().trim_matches('"');
            for n in names.drain(..) {
                out.push((n, ver.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn forms() {
        assert_eq!(
            ranges(
                &json!({"next": "^15.1.0", "x": "workspace:*", "y": {}}),
                false
            )
            .deps,
            pairs(&[("next", "15.1.0"), ("x", "")])
        );
        let p = pin(&json!("pnpm@9.1.0+sha256.abc"), false).pin.unwrap();
        assert_eq!((p.name.as_str(), p.written.as_str()), ("pnpm", "9.1.0"));
        assert_eq!(p.version, "9.1.0");
        let p = pin(&json!({"name": "yarn", "version": "4"}), false)
            .pin
            .unwrap();
        assert_eq!((p.name.as_str(), p.version.as_str()), ("yarn", "4.0.0"));
    }

    #[test]
    fn locks() {
        assert_eq!(
            yarn_lock(
                "# yarn\n\"@a/b@^1.0.0\", \"@a/b@^1.1\":\n  version \"1.2.3\"\nleft-pad@npm:^1:\n  version: 1.3.0\n"
            ),
            pairs(&[("@a/b", "1.2.3"), ("@a/b", "1.2.3"), ("left-pad", "1.3.0")])
        );
        assert_eq!(
            npm_lock(
                r#"{"packages": {"": {}, "node_modules/next": {"version": "15.1.0"}, "node_modules/a/node_modules/b": {"version": "1.0.0"}}}"#
            ),
            pairs(&[("next", "15.1.0")])
        );
        assert_eq!(
            pnpm_lock(
                "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      react:\n        specifier: ^19\n        version: 19.0.0(x@1)\n  packages/a:\n    devDependencies:\n      vitest:\n        specifier: ^3\n        version: 3.1.0\n"
            ),
            pairs(&[("react", "19.0.0"), ("vitest", "3.1.0")])
        );
        assert_eq!(
            bun_lock("{\"packages\": {\"next\": [\"next@15.1.0\", {}],},}"),
            pairs(&[("next", "15.1.0")])
        );
    }
}
