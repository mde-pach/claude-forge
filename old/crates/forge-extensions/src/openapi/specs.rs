//! OpenAPI: the documents the linters and oasdiff read.

use std::sync::LazyLock;

use forge_core::Report;
use regex::Regex;

use crate::support::cx::Cx;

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
