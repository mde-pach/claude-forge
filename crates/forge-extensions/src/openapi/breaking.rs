//! `openapi-breaking`: each OpenAPI document the change touches (itself or a file it `$ref`s) through oasdiff's
//! `breaking` against a tree of its base version; ERR-level changes count. It compares with the base itself, so its
//! candidates are taken as they are.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution, Change};
use forge_sdk::tools::ToolCall;

use super::specs::is_spec;
use crate::support::text::{dir_of, join};
use crate::support::{Answer, Call, ExtError, regex};

/// The tool.
const OASDIFF: &str = "oasdiff";

/// The documents the change touches break no client of their base version.
pub(crate) fn check(call: &Call<'_>, change: &Change) -> Answer {
    let mut docs = Vec::new();
    for f in &call.req.listing {
        if is_spec(call.unit(), f)? {
            docs.push(f.clone());
        }
    }
    let base_tree = call.req.tmp.join("openapi-base");
    let mut found = Vec::new();
    for doc in docs {
        let Some(base) = call.before(&doc)? else {
            continue;
        };
        let now = call.read(&doc)?.unwrap_or_default();
        let files = closure(call, &doc, &now, &base)?;
        if !files.iter().any(|f| change.is_changed(f)) {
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
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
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
        .filter_map(|r| join(dir, &r))
        .collect()
}
