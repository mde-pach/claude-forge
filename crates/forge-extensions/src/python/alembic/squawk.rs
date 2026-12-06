//! `squawk-alembic`: Squawk on the SQL each revision's upgrade renders (`alembic upgrade <down>:<rev> --sql`,
//! offline: alembic's `upgrade-sql` operation, its output passed through), read by squawk's `lint` reader, which
//! keeps the codes that break the running app during a deploy (the data `squawk`'s `blocking`). Merge revisions are
//! left out. With `with: {revisions: heads}` (the whole project) the head revisions are linted, else
//! the run's revision files.

use forge_sdk::action::{ActionResponse, Attribution, Note, NoteKind};
use forge_sdk::tools::{RunDir, ToolCall};
use forge_sdk::{Registry, kind};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{MIGRATIONS, down_revision_of, heads, revision_of, targets};
use crate::support::{Answer, Call, ExtError, note, regex, respond};

/// The data the code reads.
const DATA: &str = "squawk";

/// The tools.
const ALEMBIC: &str = "alembic";
const SQUAWK: &str = "squawk";

/// Registers `squawk-alembic`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("squawk-alembic", |req, ports| respond(req, ports, check)).data::<SquawkData>(DATA);
}

/// `data/squawk.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SquawkData {
    /// The Squawk codes that break the running app during a deploy.
    #[expect(
        dead_code,
        reason = "the data's schema: squawk's `lint` reader keeps these codes (`keep: squawk.blocking`)"
    )]
    blocking: Vec<String>,
}

/// The action's `with`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    /// Which revisions are linted.
    #[serde(default)]
    revisions: Revisions,
}

/// Which revisions are linted.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Revisions {
    /// The run's revision files (else the heads').
    #[default]
    Run,
    /// The head revisions.
    Heads,
}

fn check(call: &Call<'_>) -> Answer {
    let files = match call.with::<With>()?.revisions {
        Revisions::Heads => heads(call, call.role(MIGRATIONS)?)?,
        Revisions::Run => targets(call)?,
    };
    let dir = call.req.tmp.join("squawk");
    std::fs::create_dir_all(&dir).map_err(|source| ExtError::Write { path: dir.clone(), source })?;
    let mut found = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let Some(text) = call.read(f)? else { continue };
        let Some(range) = range(&text) else { continue };
        let sql = call.pass_tool(&ToolCall::new(ALEMBIC, "upgrade-sql").args([range.clone()]))?;
        if !sql.exited_with(&[0]) {
            notes.push(note(
                NoteKind::Machine,
                format!("{f} is not linted: alembic upgrade {range} --sql failed ({})", sql.last_line()),
            ));
            continue;
        }
        let file = dir.join(format!("revision-{n}.sql"));
        std::fs::write(&file, &sql.stdout).map_err(|source| ExtError::Write { path: file.clone(), source })?;
        // the reader keeps the blocking codes (`keep: squawk.blocking`) and neutralises squawk-ignore comments
        let hits = call.read_tool(
            &ToolCall::new(SQUAWK, "lint").files([file.display().to_string()]).dir(RunDir::Own(dir.clone())),
        )?;
        if hits.is_empty() {
            continue;
        }
        let mut msg = format!(
            "the SQL that alembic upgrade {range} --sql renders breaks the running app during a deploy (line numbers are in that SQL):"
        );
        for h in hits {
            msg.push_str(&format!("\n  line {}: {}", h.line.unwrap_or(0), h.message));
        }
        found.push(call.at_file(f, msg));
    }
    let mut response = ActionResponse::ran(found, Attribution::ByFile);
    response.notes = notes;
    Ok(response)
}

/// The revision range a revision's upgrade covers (`<down>:<rev>`, or `<rev>` for the first); `None` for a file
/// without a revision, or a merge revision.
fn range(text: &str) -> Option<String> {
    let rev = revision_of(text)?;
    let down = down_revision_of(text);
    if down.starts_with('(') || down.starts_with('[') {
        return None;
    }
    if down.is_empty() || down.starts_with("None") {
        return Some(rev);
    }
    let d = regex!(r#"^['"]([^'"]*)['"].*$"#).replace(&down, "$1");
    Some(format!("{d}:{rev}"))
}
