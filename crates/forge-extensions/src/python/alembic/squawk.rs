//! `squawk-alembic`: Squawk on the SQL each revision's upgrade renders (`alembic upgrade <down>:<rev> --sql`,
//! offline), keeping the codes that break the running app during a deploy (the data `squawk`'s `blocking`). Merge
//! revisions are left out. With `with: {revisions: heads}` (the whole project) the head revisions are linted, else
//! the run's revision files.

use forge_core::world::proc::Invocation;
use forge_sdk::action::{ActionResponse, Attribution, Note, NoteKind};
use forge_sdk::{Registry, kind};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{MIGRATIONS, down_revision_of, heads, revision_of, targets};
use crate::support::text::last_line;
use crate::support::tools::{Ran, invocation, run};
use crate::support::{Answer, Call, ExtError, note, regex, respond};

/// The data the code reads.
const DATA: &str = "squawk";

/// The tools.
const ALEMBIC: &str = "alembic";
const SQUAWK: &str = "squawk";

/// Squawk's exits: clean, findings.
const SQUAWK_OK: &[i32] = &[0, 1];

/// What makes Squawk skip a statement: neutralised, so a revision cannot opt out of the check.
const IGNORE: (&str, &str) = ("squawk-ignore", "squawk-IGNORE");

/// Registers `squawk-alembic`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("squawk-alembic", |req, ports| respond(req, ports, check)).data::<SquawkData>(DATA);
}

/// `data/squawk.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SquawkData {
    /// The Squawk codes that break the running app during a deploy.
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

/// One Squawk diagnostic.
struct Hit {
    line: u32,
    code: String,
    message: String,
}

fn check(call: &Call<'_>) -> Answer {
    let blocking = call.data::<SquawkData>(DATA)?.blocking;
    let files = match call.with::<With>()?.revisions {
        Revisions::Heads => heads(call, call.role(MIGRATIONS)?)?,
        Revisions::Run => targets(call)?,
    };
    let mut found = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let Some(text) = call.read(f)? else { continue };
        let Some(range) = range(&text) else { continue };
        let inv: Invocation = invocation(call.req, ALEMBIC)?.args(["upgrade", &range, "--sql"]).cwd(call.req.unit_dir());
        let sql = run(call.ports, ALEMBIC, &inv)?;
        if !sql.exited_with(&[0]) {
            notes.push(note(
                NoteKind::Machine,
                format!("{f} is not linted: alembic upgrade {range} --sql failed ({})", last_line(&sql.stderr)),
            ));
            continue;
        }
        let out = squawk(call, n, &sql.stdout)?;
        if !out.exited_with(SQUAWK_OK) {
            return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile)
                .with_note(note(NoteKind::ForgeFailure, out.failed().to_string())));
        }
        let hits: Vec<Hit> = parse(&out.stdout).into_iter().filter(|h| blocking.contains(&h.code)).collect();
        if hits.is_empty() {
            continue;
        }
        let mut msg = format!(
            "the SQL that alembic upgrade {range} --sql renders breaks the running app during a deploy (line numbers are in that SQL):"
        );
        for h in hits {
            msg.push_str(&format!("\n  line {}: {}: {}", h.line, h.code, h.message));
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

/// Squawk on `sql`, written as the call's `n`th file.
fn squawk(call: &Call<'_>, n: usize, sql: &str) -> Result<Ran, ExtError> {
    let dir = call.req.tmp.join("squawk");
    std::fs::create_dir_all(&dir).map_err(|source| ExtError::Write { path: dir.clone(), source })?;
    let config = dir.join("squawk.toml");
    std::fs::write(&config, "").map_err(|source| ExtError::Write { path: config.clone(), source })?;
    let file = dir.join(format!("revision-{n}.sql"));
    std::fs::write(&file, sql.replace(IGNORE.0, IGNORE.1)).map_err(|source| ExtError::Write { path: file.clone(), source })?;
    let inv = invocation(call.req, SQUAWK)?.args(["--reporter", "gcc", "-c"]).arg(&config).arg(&file).cwd(&dir);
    run(call.ports, SQUAWK, &inv)
}

/// Squawk's gcc report (`path:line:column: level: code message`, lines from 0).
fn parse(text: &str) -> Vec<Hit> {
    text.lines()
        .filter_map(|l| {
            let c = regex!(r"^.*:([0-9]+):[0-9]+: (?:warning|error): (\S+) (.*)$").captures(l)?;
            let line = c[1].parse::<u32>().ok()?.saturating_add(1);
            Some(Hit { line, code: c[2].to_owned(), message: c[3].to_owned() })
        })
        .collect()
}
