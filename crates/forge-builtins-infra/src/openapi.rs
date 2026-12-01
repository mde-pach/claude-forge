//! OpenAPI: the documents the linters and oasdiff read, generated clients kept in sync.

use std::sync::LazyLock;

use forge_core::{NoteKind, Report};
use regex::Regex;

use crate::cx::Cx;

macro_rules! re {
    ($name:ident, $src:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($src).expect("regex"));
    };
}

/// `forge_openapi_spec`: an OpenAPI or Swagger document (JSON or YAML with an openapi / swagger
/// version near its top).
fn is_spec(cx: &Cx<'_>, p: &str) -> bool {
    re!(SPEC, r#"["']?(openapi|swagger)["']?\s*:\s*["']?[0-9]"#);
    if !(p.ends_with(".json") || p.ends_with(".yaml") || p.ends_with(".yml")) {
        return false;
    }
    let Ok(bytes) = std::fs::read(cx.path(p)) else {
        return false;
    };
    let head = &bytes[..bytes.len().min(4096)];
    SPEC.is_match(&String::from_utf8_lossy(head))
}

/// The repository's OpenAPI documents.
fn specs(cx: &Cx<'_>) -> Vec<String> {
    let excluded = forge_check::scope::Excluded::of(&cx.check.roles);
    cx.repo_files(&["*.yaml", "*.yml", "*.json"])
        .into_iter()
        .filter(|f| !excluded.contains(f) && is_spec(cx, f))
        .collect()
}

/// `forge_openapi_specs`: the repository's OpenAPI documents, one per line, for `forge_do redocly
/// lint`, `forge_do spectral lint` and `forge_do oasdiff diff` (§16.5). Which file is a document
/// is read from its content, which no file role says yet.
pub fn openapi_specs(cx: &Cx<'_>, _args: &[String]) -> Report {
    Report {
        findings: specs(cx).into_iter().map(|f| cx.error(f)).collect(),
        notes: vec![],
    }
}

/// What `forge_openapi_sync` reads (builtin data `openapi_sync`,
/// `packs/typescript/openapi/builtins/openapi_sync.yaml`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncData {
    /// The client generators, as a package.json line names them.
    generators: Vec<String>,
    /// A generated file's header (its first lines) says a generator wrote it.
    generated: String,
    /// The generators' config files.
    configs: String,
}

/// `forge_openapi_generated`: a file whose header says one of the generators wrote it.
fn is_generated(cx: &Cx<'_>, mark: &Regex, p: &str) -> bool {
    cx.now(p).is_some_and(|t| {
        let head: Vec<&str> = t.lines().take(15).collect();
        mark.is_match(&head.join("\n"))
    })
}

/// `forge_openapi_pairs`: the "key": "value" pairs of a package.json that drive the generator.
fn pairs(text: &str, generators: &[String]) -> Vec<String> {
    re!(PAIR, r#""[^"]*"\s*:\s*"[^"]*""#);
    re!(WS, r"\s+");
    let t = text.lines().collect::<Vec<_>>().join(" ");
    PAIR.find_iter(&t)
        .map(|m| m.as_str())
        .filter(|p| generators.iter().any(|g| p.contains(g.as_str())))
        .map(|p| WS.replace_all(p, " ").into_owned())
        .collect()
}

/// `forge_openapi_sync regenerate | hand-edits`: regenerate: a changed OpenAPI document needs a
/// changed generated client file. hand-edits: a changed generated file needs a changed document
/// or generator config (builtin data `openapi_sync`: orval.config.*, openapi-ts.config.*,
/// redocly.*, or a package.json line naming the generator), when the repository tracks a
/// document. Not with --all.
pub fn openapi_sync(cx: &Cx<'_>, args: &[String]) -> Report {
    let mut r = Report::default();
    if cx.all() {
        return r;
    }
    let data: SyncData = match cx.data("openapi_sync") {
        Ok(d) => d,
        Err(r) => return r,
    };
    let names: Vec<String> = data.generators.iter().map(|g| regex::escape(g)).collect();
    let (Ok(gen_re), Ok(mark), Ok(config)) = (
        Regex::new(&format!(r#""([^"]+)"\s*:\s*"[^"]*({})"#, names.join("|"))),
        Regex::new(&data.generated),
        Regex::new(&data.configs),
    ) else {
        r.notes.push(cx.note(
            NoteKind::ForgeFailure,
            "builtin data openapi_sync: not a regular expression",
        ));
        return r;
    };
    let pkgs = cx.git_files(&["ls-files", "--", "package.json", "*/package.json"]);
    let Some(script) = pkgs
        .iter()
        .filter_map(|p| cx.now(p))
        .find_map(|t| gen_re.captures(&t).map(|c| c[1].to_string()))
    else {
        return r;
    };
    let existing = cx.existing();
    let specs: Vec<&String> = existing.iter().filter(|f| is_spec(cx, f)).collect();
    let generated: Vec<&String> = existing
        .iter()
        .filter(|f| is_generated(cx, &mark, f))
        .collect();
    match args.first().map(String::as_str) {
        Some("regenerate") => {
            if specs.is_empty() || !generated.is_empty() {
                return r;
            }
            for f in specs {
                r.findings.push(cx.at(
                    f,
                    0,
                    "the OpenAPI document changed, but no generated client file did",
                ));
            }
            r.findings.push(cx.error(format!(
                "Regenerate the client (the \"{script}\" script) and keep both changes together."
            )));
        }
        Some("hand-edits") => {
            if generated.is_empty() || !specs.is_empty() {
                return r;
            }
            if existing.iter().any(|f| config.is_match(f)) {
                return r;
            }
            // a package.json counts when its generator lines (script, dependency) changed
            for p in existing
                .iter()
                .filter(|p| *p == "package.json" || p.ends_with("/package.json"))
            {
                let now = pairs(&cx.now(p).unwrap_or_default(), &data.generators);
                let then = pairs(
                    &cx.base_path(p)
                        .and_then(|b| std::fs::read_to_string(b).ok())
                        .unwrap_or_default(),
                    &data.generators,
                );
                if now != then {
                    return r;
                }
            }
            let tracked = cx
                .git_files(&["ls-files", "--", "*.json", "*.yaml", "*.yml"])
                .iter()
                .any(|f| is_spec(cx, f));
            if !tracked {
                return r;
            }
            for f in generated {
                r.findings.push(cx.at(
                    f,
                    0,
                    "generated from the OpenAPI document (its header says so), but neither the document nor the generator config changed",
                ));
            }
            r.findings.push(cx.error(format!(
                "Change the OpenAPI document (or the server it is generated from), then regenerate with the \"{script}\" script; never edit generated files by hand."
            )));
        }
        _ => {}
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_pairs() {
        assert_eq!(
            pairs(
                "{\"scripts\": {\"gen\":  \"openapi-typescript a\"},\n \"x\": \"y\"}",
                &["openapi-typescript".to_string()]
            ),
            ["\"gen\": \"openapi-typescript a\""]
        );
    }
}
