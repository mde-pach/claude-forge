//! The `typescript` pack's ecosystem code (`npm`): pnpm's lock, whose three formats write a version in as many ways;
//! TypeScript's language servers.

mod tsscan;
mod tsserver;
mod types;

use forge_core::pattern::{Fixed, fixed};
use forge_sdk::Registry;
use forge_sdk::ecosystem::{Unwritable, WriteDepsInput, Written, WrittenFile};
use forge_sdk::kind;
use serde_json::Value;

/// Registers the typescript pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("pnpm-lock", pnpm_lock)
        .add::<kind::TypeService>("typescript", types::TYPESCRIPT)
        .add::<kind::TypeService>("tsserver", types::TSSERVER)
        .add::<kind::WriteDeps>("npm", package_json_deps);
}

/// The version a pnpm lock resolves a dependency to: written alone (`1.2.3(peer@x)`, `1.2.3_peer@x`), or, for an alias, after the
/// package it names (`other@1.2.3`; `/other@1.2.3` in lock format 6, `/other/1.2.3_peer@x` in format 5). `None` for
/// what is no version (`link:../a`, a URL).
fn pnpm_version(resolved: &str) -> Option<&str> {
    static RESOLVED: Fixed = fixed(r"^(?:/?(?:@[^/:]+/)?[^/@:]+[@/])??(\d+\.\d+\.\d+[^(_]*)");
    Some(RESOLVED.captures(resolved)?.get(1)?.as_str())
}

/// Form `pnpm-lock`: pnpm-lock.yaml, each importer's dependencies (`{specifier, version: "1.2.3(peer@x)"}`,
/// or a plain version in lock format 5), the root importer first.
fn pnpm_lock(v: &Value) -> Vec<Written> {
    let mut importers: Vec<&Value> = Vec::new();
    match v.get("importers").and_then(Value::as_object) {
        Some(imp) => {
            importers.extend(imp.get("."));
            importers.extend(imp.iter().filter(|(k, _)| *k != ".").map(|(_, v)| v));
        }
        None => importers.push(v),
    }
    let mut out = Vec::new();
    for imp in importers {
        for key in ["dependencies", "devDependencies", "optionalDependencies"] {
            for (name, d) in imp.get(key).and_then(Value::as_object).into_iter().flatten() {
                let ver = match d {
                    Value::String(s) => s.as_str(),
                    _ => d.get("version").and_then(Value::as_str).unwrap_or(""),
                };
                out.extend(pnpm_version(ver).map(|v| Written { name: name.clone(), version: Some(v.to_owned()) }));
            }
        }
    }
    out
}

/// The manifest a rule test's project declares its npm packages in.
const PACKAGE_JSON: &str = "package.json";

/// Write-deps `npm`: the case's `package.json` (else a minimal private package)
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
