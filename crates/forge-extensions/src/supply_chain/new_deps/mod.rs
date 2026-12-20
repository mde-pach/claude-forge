//! `new-deps`: the dependencies a change adds exist on their registry (`with.ecosystem`: PyPI's or npm's).
//!
//! PyPI: for each changed `pyproject.toml`, the names its dependency entries (`[project]` dependencies and
//! optional-dependencies, `[dependency-groups]`, uv's and Poetry's tables) gain over the base copy are looked up: a
//! name that does not exist, every release yanked, and a first upload less than the cooldown ago are findings.
//! Names a private index serves (`[tool.uv.sources]` pinned to an explicit `[[tool.uv.index]]`, Poetry sources of
//! priority explicit; path, git and URL sources) are not looked up.
//!
//! npm: for each changed `package.json`, the names its dependency sections gain with a registry spec are looked up:
//! a name that does not exist, a deprecated version (the newest the range allows), a range no version matches, and
//! a package first published less than the cooldown ago. A scope `.npmrc` maps to another registry, or every name
//! when `.npmrc` sets another default registry, is not looked up.
//!
//! A registry that does not answer is a `machine` note: nothing is reported for the names it would have answered.
//! The registries' base URLs are the data `new-deps`'s, each replaced by its environment variable when set.

use std::collections::BTreeMap;

use forge_core::world::http::HttpError;
use forge_sdk::action::{ActionResponse, Attribution, Candidate, Note, NoteKind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::support::{Answer, Call, ExtError, regex};

mod npm;
mod pypi;

/// The data the code reads.
pub(crate) const DATA: &str = "new-deps";

/// The largest registry document read (a package with thousands of versions).
const BODY_LIMIT: u64 = 256 * 1024 * 1024;

/// Seconds in a day, for the cooldown's message.
const DAY: u64 = 86_400;

/// `data/new-deps.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Data {
    /// Each ecosystem's registry, by ecosystem id.
    registries: BTreeMap<String, RegistryData>,
}

/// A registry: its base URL, and the environment variable that replaces it (a mirror; the tests).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RegistryData {
    /// The base URL.
    url: String,
    /// The variable replacing it when set.
    #[serde(default)]
    env: Option<String>,
}

/// The ecosystem whose registry this action asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
enum Ecosystem {
    Pypi,
    Npm,
}

/// The action's `with`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    /// The ecosystem.
    ecosystem: Ecosystem,
    /// A package first published less than this many seconds ago is reported; 0: never.
    #[serde(default)]
    cooldown_seconds: u64,
}

/// What a lookup gave.
enum Lookup {
    Found(Value),
    Missing,
    Unreachable(String),
}

/// One lookup run: the registry's base URL, the time now, the cooldown, the first reason a registry did not
/// answer, the candidates.
struct Run<'c> {
    call: &'c Call<'c>,
    base: String,
    now: u64,
    cooldown: u64,
    unreachable: Option<String>,
    found: Vec<Candidate>,
}

impl Run<'_> {
    /// GETs `url` as JSON.
    fn get(&self, url: &str) -> Lookup {
        match self.call.ports.http.get_bytes(url, BODY_LIMIT) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(v) => Lookup::Found(v),
                Err(_) => Lookup::Unreachable(format!("{url} answered something that is not JSON")),
            },
            Err(HttpError::Status(404)) => Lookup::Missing,
            Err(e) => Lookup::Unreachable(e.to_string()),
        }
    }

    /// Looks `name` up at `url` and reports at `at` (path, line) that it does not exist on `registry`, or what
    /// `facts` say of its document; a registry that does not answer is kept for the note.
    fn look_up(
        &mut self,
        url: &str,
        at: (&str, u32),
        (name, registry): (&str, &str),
        facts: impl FnOnce(&Value, &Run<'_>) -> Vec<String>,
    ) {
        let messages = match self.get(url) {
            Lookup::Unreachable(e) => {
                self.unreachable = Some(e);
                return;
            }
            Lookup::Missing => vec![format!(
                "{name} does not exist on {registry}; check the name (a hallucinated or typo-squatted package?)"
            )],
            Lookup::Found(doc) => facts(&doc, self),
        };
        self.found.extend(messages.into_iter().map(|m| self.call.at_line(at.0, at.1, m)));
    }

    /// Whether a time (seconds since the epoch) is within the cooldown.
    fn recent(&self, at: u64) -> bool {
        self.cooldown > 0 && self.now.saturating_sub(at) < self.cooldown
    }
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let with: With = call.with()?;
    let data: Data = call.data(DATA)?;
    let eco: &str = with.ecosystem.into();
    let reg = data.registries.get(eco).ok_or_else(|| ExtError::Unusable {
        what: format!("the data {DATA}"),
        why: format!("it gives no registry for {eco}"),
    })?;
    let base = reg.env.as_deref().and_then(|v| call.ports.var(v)).unwrap_or(&reg.url).trim_end_matches('/').to_owned();
    let mut run = Run {
        call,
        base,
        now: call.ports.clock.since_epoch().as_secs(),
        cooldown: with.cooldown_seconds,
        unreachable: None,
        found: Vec::new(),
    };
    match with.ecosystem {
        Ecosystem::Pypi => pypi::new_deps(&mut run)?,
        Ecosystem::Npm => npm::new_deps(&mut run)?,
    }
    let mut response = ActionResponse::ran(run.found, Attribution::ByFile);
    if let Some(why) = run.unreachable {
        response = response.with_note(Note::new(
            NoteKind::Machine,
            format!("new dependencies were not looked up: the registry did not answer ({why})"),
        ));
    }
    Ok(response)
}

/// The changed files the run looks at: the run's files named `name`, still there.
fn changed_named<'c>(call: &'c Call<'_>, name: &'c str) -> impl Iterator<Item = &'c String> + 'c {
    call.files()
        .iter()
        .filter(move |f| f.rsplit('/').next() == Some(name) && !f.split('/').any(|p| p == "node_modules"))
}

/// The 1-based line of the first line matching `pat`; 0 (the file as a whole) when none does.
fn line_of(text: &str, pat: impl Fn(&str) -> bool) -> u32 {
    text.split('\n').position(pat).map_or(0, |i| u32::try_from(i + 1).unwrap_or(u32::MAX))
}

/// The object at `key` of `m`; empty when there is none.
fn table<'v>(m: &'v Map<String, Value>, key: &str) -> &'v Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    m.get(key).and_then(Value::as_object).unwrap_or(&EMPTY)
}

// ---------------------------------------------------------------- dates

/// Whole days in `secs`, a half day rounded to even (Python's `round`).
fn days_half_even(secs: u64) -> u64 {
    let (q, r) = (secs / DAY, secs % DAY);
    match (2 * r).cmp(&DAY) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + q % 2,
    }
}

/// Whole days in `secs`, a half day rounded up.
fn days_half_up(secs: u64) -> u64 {
    (secs + DAY / 2) / DAY
}

/// An ISO 8601 time (`2024-05-01T12:00:00.123Z`, an offset, or a date alone) as whole seconds since the epoch;
/// `None` before the epoch or when it does not read.
fn parse_iso8601(s: &str) -> Option<u64> {
    let c =
        regex!(r"^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d+))?)?)?\s*(Z|[+-]\d{2}:?\d{2})?$")
            .captures(s.trim())?;
    let n = |i: usize| c.get(i).map_or(0, |m| m.as_str().parse::<i64>().unwrap_or(0));
    let mut secs = days_from_civil(n(1), n(2), n(3)) * 86_400 + n(4) * 3600 + n(5) * 60 + n(6);
    if let Some(off) = c.get(8).map(|m| m.as_str()).filter(|o| *o != "Z") {
        let sign = if off.starts_with('-') { -1 } else { 1 };
        let digits: String = off.chars().filter(char::is_ascii_digit).collect();
        let h: i64 = digits.get(..2).and_then(|d| d.parse().ok()).unwrap_or(0);
        let m: i64 = digits.get(2..).and_then(|d| d.parse().ok()).unwrap_or(0);
        secs -= sign * (h * 3600 + m * 60);
    }
    u64::try_from(secs).ok()
}

/// The date (`YYYY-MM-DD`, UTC) of a time in seconds since the epoch.
fn date_of(secs: u64) -> String {
    let (y, m, d) = civil_from_days(i64::try_from(secs / DAY).unwrap_or(i64::MAX));
    format!("{y:04}-{m:02}-{d:02}")
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
