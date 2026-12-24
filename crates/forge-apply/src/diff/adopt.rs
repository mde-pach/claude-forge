//! What can only be Forge's in files no record speaks of (10.93): a clone whose record was deleted, or could not be read
//! and was made again. A permission or a level equal to the one Forge would write may be the person's: it is not taken.

use forge_core::json_edit::JsonDoc;
use forge_core::keypath::Segments;
use forge_packs::model::items::Level;
use forge_packs::model::tool_config::DialectKind;
use forge_tools::config::HasDialect;
use serde_json::Value;

use super::runs;
use crate::actual::Actual;
use crate::artifact::{Audience, Desired};
use crate::edit::block;
use crate::place::{ArtifactPath, SettingsFile};
use crate::record::{RecValue, Record, Recorded};

/// The commands of Claude Code's that run Forge: its hooks and its servers.
const RUN_BY_CLAUDE_CODE: [&str; 2] = ["hook", "serve"];

/// The recorded artifacts a level without a record is taken to have.
pub(super) fn adopted(desired: &Desired, actual: &Actual, record: &Record) -> Vec<(Audience, Recorded)> {
    let lacks = |audience| record.lacks(desired.level, audience);
    let mut out = Vec::new();
    // `forge remove` takes out what is recorded, no more (10.57)
    if desired.meta.is_none() {
        return out;
    }
    let bases = actual.bases();
    let files: &[(SettingsFile, Audience)] = match desired.level {
        Level::User => &[(SettingsFile::Settings, Audience::Machine)],
        Level::Project => &[
            (SettingsFile::Settings, Audience::Shared),
            (SettingsFile::Mcp, Audience::Shared),
            (SettingsFile::Local, Audience::Machine),
        ],
    };
    for (which, audience) in files.iter().filter(|(_, a)| lacks(*a)) {
        let file = bases.settings(*which);
        out.extend(entries(&file, actual).into_iter().map(|r| (*audience, r)));
    }
    if lacks(Audience::Shared) {
        out.extend(blocks(desired, actual).chain(includes(desired, actual)).map(|r| (Audience::Shared, r)));
    }
    out
}

fn text(actual: &Actual, file: &ArtifactPath) -> Option<String> {
    actual.text(file).ok().flatten()
}

/// The hook groups that run nothing but Forge, and the servers Forge starts.
fn entries(file: &ArtifactPath, actual: &Actual) -> Vec<Recorded> {
    let Some(doc) = text(actual, file).and_then(|t| JsonDoc::parse(Some(&t)).ok()) else { return Vec::new() };
    let forges = |command: &Value| {
        command.as_str().is_some_and(|c| RUN_BY_CLAUDE_CODE.iter().any(|subcommand| runs(c, subcommand)))
    };
    let entry = |key: [&str; 2], value: &Value| Recorded::Entry {
        file: file.clone(),
        key: Segments::new(key),
        value: RecValue::of(value),
    };
    let members = |key: &str| match doc.get(&Segments::new([key])) {
        Some(Value::Object(members)) => members,
        _ => serde_json::Map::new(),
    };
    let mut out = Vec::new();
    for (event, groups) in &members("hooks") {
        for group in groups.as_array().into_iter().flatten() {
            let hooks: Vec<&Value> = group["hooks"].as_array().into_iter().flatten().collect();
            if !hooks.is_empty() && hooks.iter().all(|h| forges(&h["command"])) {
                out.push(entry(["hooks", event], group));
            }
        }
    }
    for (name, server) in &members("mcpServers") {
        let args = server["args"].as_array().into_iter().flatten();
        if args.chain([&server["command"]]).any(forges) {
            out.push(entry(["mcpServers", name], server));
        }
    }
    out
}

fn blocks<'d>(desired: &'d Desired, actual: &'d Actual) -> impl Iterator<Item = Recorded> + 'd {
    desired.blocks.iter().filter_map(|b| {
        let found = block::find(&text(actual, &b.file)?)?;
        Some(Recorded::Block { file: b.file.clone(), manager: b.manager.clone(), hash: found.hash })
    })
}

/// The includes naming a file of Forge's own directory.
fn includes<'d>(desired: &'d Desired, actual: &'d Actual) -> impl Iterator<Item = Recorded> + 'd {
    desired.includes.iter().flat_map(|inc| {
        inc.keys.iter().filter_map(|(key, value)| {
            let forges = value.as_str().is_some_and(|path| path.split('/').any(|dir| dir == ".forge"));
            let dialect = DialectKind::of_config(inc.file.rel()).filter(|_| forges)?.dialect();
            let found = dialect.get(&text(actual, &inc.file)?, key);
            forge_tools::config::holds(found.as_ref(), value).then(|| Recorded::Include {
                file: inc.file.clone(),
                tool: inc.tool.to_string(),
                key: key.clone(),
                value: RecValue::of(value),
            })
        })
    })
}
