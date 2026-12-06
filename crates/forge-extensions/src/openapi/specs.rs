//! `openapi-specs`: the unit's OpenAPI documents, found by their content (an `openapi` / `swagger` version near the
//! top), checked as the action's `with` says:
//!
//! - `check: lint`: the run's documents through the pinned Redocly CLI (a `redocly.yaml`, or no Spectral ruleset)
//!   and the pinned Spectral CLI (a `.spectral.{yaml,yml,json}` ruleset); errors count, on the lines the change
//!   adds.
//! - `check: breaking`: each document the change touches (itself or a file it `$ref`s) through oasdiff's
//!   `breaking` against a tree of its base version; ERR-level changes count.
//!
//! Both compare with the base themselves, so their candidates are taken as they are.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Change, LineRange, Location};
use forge_sdk::files::{EntryKind, FileView};
use forge_sdk::tools::ToolCall;
use forge_sdk::{Registry, kind};
use serde::Deserialize;

use crate::support::text::{dir_of, join};
use crate::support::{Answer, Call, ExtError, regex, respond};

/// The tools.
const REDOCLY: &str = "redocly";
const SPECTRAL: &str = "spectral";
const OASDIFF: &str = "oasdiff";

/// Redocly's config, and Spectral's rulesets, at the unit's top.
const REDOCLY_CONFIG: &str = "redocly.yaml";
const SPECTRAL_RULESETS: [&str; 3] = [".spectral.yaml", ".spectral.yml", ".spectral.json"];

/// How far into a file its OpenAPI version is looked for.
const HEAD_BYTES: usize = 4096;

/// How deep the unit's directories are searched for documents.
const MAX_DEPTH: usize = 12;

/// Directories never searched for documents (installed packages).
const NOT_SEARCHED: [&str; 1] = ["node_modules"];

/// Registers `openapi-specs`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("openapi-specs", |req, ports| respond(req, ports, check));
}

/// The action's `with`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    /// Which check.
    check: Check,
}

/// What the action checks.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Check {
    /// The linters, on the lines the change adds.
    Lint,
    /// oasdiff's breaking changes against the base.
    Breaking,
}

fn check(call: &Call<'_>) -> Answer {
    let with: With = call.with()?;
    let found = match with.check {
        Check::Lint => lint(call)?,
        Check::Breaking => breaking(call)?,
    };
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// Whether `rel` is an OpenAPI or Swagger document (JSON or YAML).
fn is_spec(view: &FileView, rel: &str) -> Result<bool, ExtError> {
    if !(rel.ends_with(".json") || rel.ends_with(".yaml") || rel.ends_with(".yml")) {
        return Ok(false);
    }
    let Some(text) = view.read_text(rel)? else {
        return Ok(false);
    };
    let head = text.get(..HEAD_BYTES).unwrap_or(&text);
    Ok(regex!(r#"["']?(openapi|swagger)["']?\s*:\s*["']?[0-9]"#).is_match(head))
}

// ---------------------------------------------------------------- lint

fn lint(call: &Call<'_>) -> Result<Vec<Candidate>, ExtError> {
    let mut docs = Vec::new();
    for f in call.files() {
        if is_spec(call.unit(), f)? {
            docs.push(f.clone());
        }
    }
    if docs.is_empty() {
        return Ok(Vec::new());
    }
    let ruleset = SPECTRAL_RULESETS.iter().find(|r| call.unit().is_file(r));
    let mut found = Vec::new();
    if call.unit().is_file(REDOCLY_CONFIG) || ruleset.is_none() {
        found.extend(read(call, &ToolCall::new(REDOCLY, "lint").files(docs.clone()))?);
    }
    if let Some(ruleset) = ruleset {
        // `lint`: --ruleset {1}
        found.extend(read(call, &ToolCall::new(SPECTRAL, "lint").args([*ruleset]).files(docs.clone()))?);
    }
    Ok(found.into_iter().filter(|c| added(call.change(), c)).collect())
}

/// A lint operation's findings (its reader keeps the errors), each at its line.
fn read(call: &Call<'_>, run: &ToolCall) -> Result<Vec<Candidate>, ExtError> {
    Ok(call
        .read_tool(run)?
        .into_iter()
        .map(|f| {
            let mut c = call.at_line(f.file.as_deref().unwrap_or_default(), f.line.unwrap_or(0), f.message);
            c.code = f.code;
            c
        })
        .collect())
}

/// Whether a candidate is on a line the change adds (every candidate for the whole project).
fn added(change: Option<&Change>, c: &Candidate) -> bool {
    let Some(change) = change else { return true };
    let Location::Line { file, line } = &c.location else {
        return true;
    };
    change.added.get(file).is_some_and(|ranges| ranges.iter().any(|LineRange(a, b)| a <= line && line <= b))
}

// ---------------------------------------------------------------- breaking

fn breaking(call: &Call<'_>) -> Result<Vec<Candidate>, ExtError> {
    if call.change().is_none() {
        return Ok(Vec::new());
    }
    let mut docs = Vec::new();
    search(call.unit(), "", 0, &mut docs)?;
    let base_tree = call.req.tmp.join("openapi-base");
    let mut found = Vec::new();
    for doc in docs {
        let Some(base) = call.before(&doc)? else {
            continue;
        };
        let now = call.read(&doc)?.unwrap_or_default();
        let files = closure(call, &doc, &now, &base)?;
        if !files.iter().any(|f| call.is_changed(f)) {
            continue;
        }
        for f in &files {
            let Some(text) = call.before(f)? else {
                continue;
            };
            let path = base_tree.join(f);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|source| ExtError::Write { path: dir.to_path_buf(), source })?;
            }
            std::fs::write(&path, text).map_err(|source| ExtError::Write { path: path.clone(), source })?;
        }
        // `diff`: breaking {base}/{file} {file}, ERR-level changes; the reader's findings name no file
        let diff = ToolCall::new(OASDIFF, "diff").files([doc.clone()]).base(&base_tree);
        found.extend(call.read_tool(&diff)?.into_iter().map(|f| call.at_file(&doc, f.message)));
    }
    Ok(found)
}

/// The document and every file it `$ref`s, now or at the base, followed through those files.
fn closure(call: &Call<'_>, doc: &str, now: &str, base: &str) -> Result<BTreeSet<String>, ExtError> {
    let mut out = BTreeSet::from([doc.to_owned()]);
    let mut todo: Vec<String> = refs(dir_of(doc), now).into_iter().chain(refs(dir_of(doc), base)).collect();
    while let Some(f) = todo.pop() {
        if !out.insert(f.clone()) {
            continue;
        }
        for text in [call.read(&f)?, call.before(&f)?].into_iter().flatten() {
            todo.extend(refs(dir_of(&f), &text));
        }
    }
    Ok(out)
}

/// The files a document's `$ref`s name, unit-relative (relative refs only; URLs and in-document refs left out).
fn refs(dir: &str, text: &str) -> Vec<String> {
    regex!(r#"\$ref["']?\s*:\s*["']?([^"'#\s,}]+)"#)
        .captures_iter(text)
        .map(|c| c[1].to_owned())
        .filter(|r| !r.contains("://"))
        .filter_map(|r| normalise(&join(dir, r.trim_start_matches("./"))))
        .collect()
}

/// A `/`-separated path with `.` and `..` resolved; `None` when it leaves the unit.
fn normalise(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The OpenAPI documents under `dir`, leaving out hidden and installed-package directories.
fn search(view: &FileView, dir: &str, depth: usize, out: &mut Vec<String>) -> Result<(), ExtError> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    for e in view.entries(dir)? {
        if e.name.starts_with('.') {
            continue;
        }
        let path = join(dir, &e.name);
        match e.kind {
            EntryKind::Dir if !NOT_SEARCHED.contains(&e.name.as_str()) => search(view, &path, depth + 1, out)?,
            EntryKind::File if is_spec(view, &path)? => out.push(path),
            _ => {}
        }
    }
    Ok(())
}
