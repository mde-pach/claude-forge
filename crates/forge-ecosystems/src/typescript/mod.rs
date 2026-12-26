//! The `typescript` pack's ecosystem code (`npm`): pnpm's lock, whose three formats write a version in as many ways;
//! TypeScript's language servers.

mod tsscan;
mod tsserver;
mod types;

use forge_core::pattern::{Fixed, fixed};
use forge_sdk::Registry;
use forge_sdk::ecosystem::Written;
use forge_sdk::kind;
use serde_json::Value;

/// Registers the typescript pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("pnpm-lock", pnpm_lock)
        .add::<kind::TypeService>("typescript", types::TYPESCRIPT)
        .add::<kind::TypeService>("tsserver", types::TSSERVER);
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
