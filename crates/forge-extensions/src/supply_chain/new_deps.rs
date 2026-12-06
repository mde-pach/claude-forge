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

use std::collections::{BTreeMap, BTreeSet, HashSet};

use forge_core::version::{Prerelease, Version, VersionRange};
use forge_core::world::http::HttpError;
use forge_sdk::action::{ActionResponse, Attribution, Candidate, NoteKind};
use forge_sdk::files::FileView;
use forge_sdk::{Registry, kind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::support::formats::toml;
use crate::support::text::{dir_of, join};
use crate::support::{Answer, Call, ExtError, note, regex, respond};

/// The data the code reads.
const DATA: &str = "new-deps";

/// The largest registry document read (a package with thousands of versions).
const BODY_LIMIT: u64 = 256 * 1024 * 1024;

/// Seconds in a day, for the cooldown's message.
const DAY: u64 = 86_400;

/// pyproject.toml's keys holding lists of PEP 508 requirement strings (`*`: every entry of a table).
const REQUIREMENT_KEYS: &[&str] =
    &["project.dependencies", "project.optional-dependencies.*", "dependency-groups.*", "tool.uv.dev-dependencies"];

/// pyproject.toml's keys holding Poetry's name → constraint tables (`python` is no dependency).
const CONSTRAINT_KEYS: &[&str] =
    &["tool.poetry.dependencies", "tool.poetry.dev-dependencies", "tool.poetry.group.*.dependencies"];

/// The names a constraint table holds that are no package.
const NOT_PACKAGES: &[&str] = &["python"];

/// package.json's sections of dependencies, first one first.
const NPM_SECTIONS: &[&str] = &["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"];

/// Registers `new-deps`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("new-deps", |req, ports| respond(req, ports, check)).data::<Data>(DATA);
}

/// `data/new-deps.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Data {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Ecosystem {
    Pypi,
    Npm,
}

impl Ecosystem {
    fn id(self) -> &'static str {
        match self {
            Ecosystem::Pypi => "pypi",
            Ecosystem::Npm => "npm",
        }
    }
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

    /// Whether a time (seconds since the epoch) is within the cooldown.
    fn recent(&self, at: u64) -> bool {
        self.cooldown > 0 && self.now.saturating_sub(at) < self.cooldown
    }
}

fn check(call: &Call<'_>) -> Answer {
    let Some(_) = call.change() else {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    };
    let with: With = call.with()?;
    let data: Data = call.data(DATA)?;
    let eco = with.ecosystem.id();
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
        Ecosystem::Pypi => pypi(&mut run)?,
        Ecosystem::Npm => npm(&mut run)?,
    }
    let mut response = ActionResponse::ran(run.found, Attribution::ByFile);
    if let Some(why) = run.unreachable {
        response = response.with_note(note(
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

// ---------------------------------------------------------------- PyPI

/// PEP 503: lower case, each run of `-`, `_` and `.` one `-`.
fn norm(n: &str) -> String {
    regex!(r"[-_.]+").replace_all(n, "-").to_lowercase()
}

/// The values at a dotted key of a document (`*`: every entry of a table).
fn at_key<'v>(doc: &'v Map<String, Value>, key: &str) -> Vec<&'v Value> {
    let mut parts = key.split('.');
    let first = parts.next().unwrap_or("");
    let mut cur: Vec<&Value> = if first == "*" { doc.values().collect() } else { doc.get(first).into_iter().collect() };
    for part in parts {
        cur = cur
            .into_iter()
            .flat_map(|x| -> Vec<&Value> {
                match (part, x) {
                    ("*", Value::Object(o)) => o.values().collect(),
                    (k, Value::Object(o)) => o.get(k).into_iter().collect(),
                    _ => Vec::new(),
                }
            })
            .collect();
    }
    cur
}

/// A value as a list: an array's items, a single value alone.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

/// The object at `key` of `m`; empty when there is none.
fn table<'v>(m: &'v Map<String, Value>, key: &str) -> &'v Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    m.get(key).and_then(Value::as_object).unwrap_or(&EMPTY)
}

/// Poetry's constraint tables of a pyproject.toml.
fn constraint_tables(doc: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    CONSTRAINT_KEYS.iter().flat_map(|k| at_key(doc, k)).filter_map(Value::as_object).collect()
}

/// Normalised names a private index (or a source that is not an index) serves.
fn private(doc: &Map<String, Value>) -> HashSet<String> {
    let mut out = HashSet::new();
    let tool = table(doc, "tool");
    let uv = table(tool, "uv");
    let explicit: Vec<&Value> = items(uv.get("index"))
        .into_iter()
        .filter_map(|i| {
            let i = i.as_object()?;
            i.get("explicit").and_then(Value::as_bool).unwrap_or(false).then(|| i.get("name")).flatten()
        })
        .collect();
    for (name, src) in table(uv, "sources") {
        for s in items(Some(src)) {
            if let Value::Object(s) = s
                && (s.get("index").is_some_and(|i| explicit.contains(&i))
                    || ["path", "git", "url", "workspace"].iter().any(|k| s.contains_key(*k)))
            {
                out.insert(norm(name));
            }
        }
    }
    let poetry = table(tool, "poetry");
    let sources: Vec<&Value> = items(poetry.get("source"))
        .into_iter()
        .filter_map(|s| {
            let s = s.as_object()?;
            (s.get("priority").and_then(Value::as_str) == Some("explicit")).then(|| s.get("name")).flatten()
        })
        .collect();
    for t in constraint_tables(doc) {
        for (name, spec) in t {
            for s in items(Some(spec)) {
                if let Value::Object(s) = s
                    && (s.get("source").is_some_and(|x| sources.contains(&x))
                        || ["path", "git", "url"].iter().any(|k| s.contains_key(*k)))
                {
                    out.insert(norm(name));
                }
            }
        }
    }
    out
}

/// The dependency names of a pyproject.toml, sorted (a requirement naming a URL is not looked up).
fn py_deps(doc: Option<&Map<String, Value>>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(doc) = doc else { return out };
    for k in REQUIREMENT_KEYS {
        for v in at_key(doc, k) {
            for item in items(Some(v)) {
                let strings: Vec<&str> = match item {
                    Value::String(s) => vec![s.as_str()],
                    Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                    _ => Vec::new(),
                };
                for s in strings {
                    if s.split(';').next().unwrap_or("").contains('@') {
                        continue;
                    }
                    if let Some(c) = regex!(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)").captures(s) {
                        out.insert(c[1].to_owned());
                    }
                }
            }
        }
    }
    for t in constraint_tables(doc) {
        out.extend(t.keys().filter(|k| !NOT_PACKAGES.iter().any(|x| norm(x) == norm(k))).cloned());
    }
    out
}

/// What PyPI says of a project: whether every release file is yanked, and the first upload.
struct PypiFacts {
    all_yanked: bool,
    first_upload: Option<u64>,
}

fn pypi_facts(doc: &Value) -> PypiFacts {
    let (mut files, mut yanked) = (0usize, 0usize);
    let mut first: Option<u64> = None;
    for rel in doc.get("releases").and_then(Value::as_object).into_iter().flat_map(Map::values) {
        for f in items(Some(rel)) {
            files += 1;
            if f.get("yanked")
                .is_some_and(|y| y.as_bool().unwrap_or(false) || y.as_str().is_some_and(|s| !s.is_empty()))
            {
                yanked += 1;
            }
            let up = f
                .get("upload_time_iso_8601")
                .or_else(|| f.get("upload_time"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            if let Some(t) = up.and_then(parse_iso8601) {
                first = Some(first.map_or(t, |x| x.min(t)));
            }
        }
    }
    PypiFacts { all_yanked: files > 0 && yanked == files, first_upload: first }
}

fn pypi(run: &mut Run<'_>) -> Result<(), ExtError> {
    for path in changed_named(run.call, "pyproject.toml") {
        let Some(text) = run.call.read(path)? else {
            continue;
        };
        let Some(Value::Object(now)) = toml(&text) else {
            continue;
        };
        let base = run.call.before(path)?.and_then(|t| toml(&t));
        let then: HashSet<String> = py_deps(base.as_ref().and_then(Value::as_object)).iter().map(|n| norm(n)).collect();
        let skip = private(&now);
        for name in py_deps(Some(&now)) {
            if then.contains(&norm(&name)) || skip.contains(&norm(&name)) {
                continue;
            }
            let pat = regex::Regex::new(&format!(r#"(?i)(^|["'\s]){}(["'\s\[<>=!~;,]|$)"#, regex::escape(&name)))
                .map_err(|e| ExtError::Unusable { what: format!("the name {name}"), why: e.to_string() })?;
            let line = line_of(&text, |l| pat.is_match(l));
            let url = format!("{}/pypi/{name}/json", run.base);
            match run.get(&url) {
                Lookup::Unreachable(e) => run.unreachable = Some(e),
                Lookup::Missing => run.found.push(run.call.at_line(
                    path,
                    line,
                    format!("{name} does not exist on PyPI; check the name (a hallucinated or typo-squatted package?)"),
                )),
                Lookup::Found(doc) => {
                    let f = pypi_facts(&doc);
                    if f.all_yanked {
                        run.found.push(run.call.at_line(
                            path,
                            line,
                            format!("{name}: every release on PyPI is yanked"),
                        ));
                    }
                    if let Some(first) = f.first_upload.filter(|t| run.recent(*t)) {
                        run.found.push(run.call.at_line(
                            path,
                            line,
                            format!(
                                "{name} was first uploaded {}, less than {} days ago; a new package needs the user's review before it is used",
                                date_of(first),
                                days_half_even(run.cooldown)
                            ),
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- npm

/// The dependencies of a package.json: name → spec, first section first.
fn npm_deps(text: Option<&str>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(Ok(Value::Object(pkg))) = text.map(serde_json::from_str::<Value>) else {
        return out;
    };
    for s in NPM_SECTIONS {
        for (k, v) in table(&pkg, s) {
            if let Some(v) = v.as_str()
                && !out.iter().any(|(n, _)| n == k)
            {
                out.push((k.clone(), v.to_owned()));
            }
        }
    }
    out
}

/// The registry name and range of a spec; `None` when it is not a registry spec.
fn registry_spec(name: &str, spec: &str) -> Option<(String, String)> {
    let s = spec.trim();
    if s.starts_with("npm:") {
        let c = regex!(r"^npm:((?:@[^/@]+/)?[^@]+)(?:@(.*))?$").captures(s)?;
        let range = c.get(2).map(|m| m.as_str()).filter(|r| !r.is_empty()).unwrap_or("*");
        return Some((c[1].to_owned(), range.to_owned()));
    }
    if regex!(r"^(workspace|file|link|portal|patch|catalog|git|git\+[a-z]+|github|gitlab|bitbucket|https?):")
        .is_match(s)
        || regex!(r"^[^@\s]+/\S+$").is_match(s)
        || s.starts_with('.')
        || s.starts_with('/')
    {
        return None;
    }
    Some((name.to_owned(), if s.is_empty() { "*" } else { s }.to_owned()))
}

/// The registries `.npmrc` names: the default one, and each scope's.
#[derive(Default)]
struct NpmRegistries {
    default: Option<String>,
    scopes: Vec<(String, String)>,
}

/// The `.npmrc` of the package's directory, then the repository's.
fn npm_registries(call: &Call<'_>, dir: &str) -> Result<NpmRegistries, ExtError> {
    let mut out = NpmRegistries::default();
    let repo = FileView::new(&call.req.root);
    for text in [call.read(&join(dir, ".npmrc"))?, repo.read_text(".npmrc")?].into_iter().flatten() {
        for raw in text.lines() {
            let l = regex!(r"[#;].*$").replace(raw, "");
            let l = l.trim();
            if let Some(c) = regex!(r"^(@[^:\s]+):registry\s*=\s*(\S+)").captures(l)
                && !out.scopes.iter().any(|(s, _)| s == &c[1])
            {
                out.scopes.push((c[1].to_owned(), c[2].to_owned()));
            }
            if let Some(c) = regex!(r"^registry\s*=\s*(\S+)").captures(l)
                && out.default.is_none()
            {
                out.default = Some(c[1].to_owned());
            }
        }
    }
    Ok(out)
}

/// Whether a registry URL is npm's public one.
fn is_npmjs(url: &str) -> bool {
    regex!(r"^https?://registry\.npmjs\.(org|com)/?$").is_match(url)
        || regex!(r"^https?://registry\.yarnpkg\.com/?$").is_match(url)
}

/// What npm says of a package: each version's deprecation, its dist-tags, when it was created.
struct NpmFacts {
    versions: Vec<(String, Option<String>)>,
    tags: Vec<(String, String)>,
    created: Option<u64>,
}

fn npm_facts(doc: &Value) -> NpmFacts {
    let obj = |k: &str| doc.get(k).and_then(Value::as_object);
    let versions = obj("versions")
        .into_iter()
        .flatten()
        .map(|(v, m)| (v.clone(), m.get("deprecated").and_then(Value::as_str).map(str::to_owned)))
        .collect();
    let tags =
        obj("dist-tags").into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect();
    let created = obj("time").and_then(|t| t.get("created")).and_then(Value::as_str).and_then(parse_iso8601);
    NpmFacts { versions, tags, created }
}

/// The newest version the range allows, releases first.
fn newest<'v>(versions: &'v [(String, Option<String>)], range: &str) -> Option<&'v str> {
    let range = VersionRange::parse(range).ok()?;
    let pick = |pre: Prerelease| {
        versions
            .iter()
            .filter_map(|(v, _)| Some((Version::parse(v).ok()?, v.as_str())))
            .filter(|(v, s)| (pre == Prerelease::Included || !s.contains('-')) && range.contains(v, pre))
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|x| x.1)
    };
    pick(Prerelease::Excluded).or_else(|| pick(Prerelease::Included))
}

fn npm(run: &mut Run<'_>) -> Result<(), ExtError> {
    for file in changed_named(run.call, "package.json") {
        let Some(text) = run.call.read(file)? else {
            continue;
        };
        let now = npm_deps(Some(&text));
        let then = npm_deps(run.call.before(file)?.as_deref());
        let regs = npm_registries(run.call, dir_of(file))?;
        for (key, spec) in &now {
            if then.iter().any(|(k, _)| k == key) {
                continue;
            }
            let Some((name, range)) = registry_spec(key, spec) else {
                continue;
            };
            let scope = name.starts_with('@').then(|| name.split('/').next().unwrap_or(""));
            let reg_url = scope
                .and_then(|s| regs.scopes.iter().find(|(k, _)| k == s).map(|(_, v)| v.clone()))
                .or_else(|| regs.default.clone());
            if reg_url.as_deref().is_some_and(|u| !is_npmjs(u)) {
                continue;
            }
            let quoted = format!("\"{key}\"");
            let line = line_of(&text, |l| l.contains(&quoted));
            let url = format!("{}/{}", run.base, name.replacen('/', "%2f", 1));
            let facts = match run.get(&url) {
                Lookup::Unreachable(e) => {
                    run.unreachable = Some(e);
                    continue;
                }
                Lookup::Missing => {
                    run.found.push(run.call.at_line(
                        file,
                        line,
                        format!("{name} does not exist on the npm registry; check the name (a hallucinated or typo-squatted package?)"),
                    ));
                    continue;
                }
                Lookup::Found(doc) => npm_facts(&doc),
            };
            let v = facts
                .tags
                .iter()
                .find(|(t, _)| *t == range)
                .map(|(_, v)| v.as_str())
                .or_else(|| newest(&facts.versions, &range));
            if let Some(v) = v
                && let Some((_, Some(dep))) = facts.versions.iter().find(|(x, _)| x == v)
                && !dep.is_empty()
            {
                let dep = dep.split_whitespace().collect::<Vec<_>>().join(" ");
                run.found.push(run.call.at_line(file, line, format!("{name}@{v} is deprecated: {dep}")));
            }
            if v.is_none() && !facts.versions.is_empty() {
                run.found.push(run.call.at_line(file, line, format!("{name}: no published version matches {range}")));
            }
            if let Some(created) = facts.created.filter(|t| run.recent(*t)) {
                run.found.push(run.call.at_line(
                    file,
                    line,
                    format!(
                        "{name} was first published {}, less than {} days ago; a new package needs the user's review before it is used",
                        date_of(created),
                        days_half_up(run.cooldown)
                    ),
                ));
            }
        }
    }
    Ok(())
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
