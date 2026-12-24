//! `openapi-lint`: the run's OpenAPI documents through the pinned Redocly CLI (its config is there, or no Spectral
//! ruleset) and the pinned Spectral CLI (a ruleset of its is there), each tool's config files being its tool file's
//! `config.locations`; errors count, on the lines the change adds, so its candidates are taken as they are.

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Change, Location};
use forge_sdk::tools::ToolCall;

use super::specs::is_spec;
use crate::support::{Answer, Call, ExtError};

/// The tools.
const REDOCLY: &str = "redocly";
const SPECTRAL: &str = "spectral";

/// The documents among the run's files pass the project's linters.
pub(crate) fn check(call: &Call<'_>) -> Answer {
    let mut docs = Vec::new();
    for f in call.files() {
        if is_spec(call.unit(), f)? {
            docs.push(f.clone());
        }
    }
    if docs.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::SelfAttributed));
    }
    let ruleset = config_of(call, SPECTRAL)?;
    let mut found = Vec::new();
    if config_of(call, REDOCLY)?.is_some() || ruleset.is_none() {
        found.extend(call.read_tool(&ToolCall::new(REDOCLY, "lint").files(docs.clone()))?);
    }
    if let Some(ruleset) = ruleset {
        // `lint`: --ruleset {1}
        found.extend(call.read_tool(&ToolCall::new(SPECTRAL, "lint").args([ruleset]).files(docs.clone()))?);
    }
    let found = found.into_iter().map(|f| call.tool_finding(f)).filter(|c| added(call.change(), c)).collect();
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// The config file of `tool` at the unit's top, the first of its places there.
fn config_of<'c>(call: &'c Call<'_>, tool: &str) -> Result<Option<&'c str>, ExtError> {
    Ok(call.req.config(tool)?.iter().map(|p| p.file.as_str()).find(|f| call.unit().is_file(f)))
}

/// Whether a candidate is on a line the change adds (every candidate for the whole project).
fn added(change: Option<&Change>, c: &Candidate) -> bool {
    let Some(change) = change else { return true };
    let Location::Line { file, line, .. } = &c.location else {
        return true;
    };
    change.is_added(file, *line)
}
