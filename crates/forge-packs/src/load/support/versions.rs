//! A tool's operations and version ranges, and the templates the ranges give (spec 06).

use std::collections::BTreeMap;

use forge_core::version::Version;

use crate::ids::OpName;
use crate::issues::ptr;
use crate::load::Ctx;
use crate::model::support::{OpFiles, Operation, VersionSpan, Versions};
use crate::model::tool_reader::{Reader, ReportFile};
use crate::wire::tool as wt;

/// A tool version: semver, or a shorter dotted version (`2.16`) read as its semver (`2.16.0`).
pub(super) fn version(s: &str, file: &crate::issues::FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<Version> {
    let dotted = s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    match Version::parse(s) {
        Ok(v) => Some(v),
        Err(_) if dotted && Version::coerce(s).is_some() => Version::coerce(s),
        Err(e) => {
            ctx.issues.error(file, pointer, format!("the version {s:?} does not parse: {e}"));
            None
        }
    }
}

/// The operations; 06.148: a formatting operation reads standard input and takes one file, and a tool has
/// at most one.
pub(super) fn operations(
    w: &wt::ToolFile,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<OpName, Operation> {
    let mut operations = BTreeMap::new();
    for (name, op) in w.operations.iter().flatten() {
        let p = ptr("/operations", name);
        let Ok(n) = OpName::parse(name).map_err(|e| ctx.issues.error(file, p.clone(), e.to_string())) else {
            continue;
        };
        let operation = op.clone();
        if operation.formats && (!operation.stdin || operation.files != OpFiles::One) {
            ctx.issues.error(
                file,
                ptr(&p, "formats"),
                "an operation that formats reads standard input and takes one file (`stdin: true`, `files: one`)",
            );
        } else if operation.formats && operations.values().any(|o: &Operation| o.formats) {
            ctx.issues.error(file, ptr(&p, "formats"), "a tool has one operation that formats");
        }
        operations.insert(n, operation);
    }
    operations
}

/// `versions`: the verified version and the ranges, each naming declared operations; the ranges are
/// checked together once each reads.
pub(super) fn versions(
    v: &wt::Versions,
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<Versions> {
    let verified = version(&v.verified, file, "/versions/verified".into(), ctx)?;
    let spans: Vec<VersionSpan> = v
        .ranges
        .iter()
        .enumerate()
        .filter_map(|(i, r)| version_span(r, ptr("/versions/ranges", i), operations, file, ctx))
        .collect();
    if spans.len() == v.ranges.len() {
        check_ranges(&spans, operations, file, ctx);
    }
    Some(Versions { verified, spans, before: v.before.clone() })
}

/// One version range; `None` when a bound does not parse.
fn version_span(
    r: &wt::Range,
    p: String,
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<VersionSpan> {
    let from = version(&r.from, file, ptr(&p, "from"), ctx)?;
    let to = match &r.to {
        Some(t) => Some(version(t, file, ptr(&p, "to"), ctx)?),
        None => None,
    };
    let mut ops = BTreeMap::new();
    for (name, words) in &r.ops {
        match OpName::parse(name) {
            Ok(n) if operations.contains_key(&n) => {
                ops.insert(n, words.clone());
            }
            _ => ctx.issues.error(
                file,
                ptr(&ptr(&p, "ops"), name),
                format!("the operation {name} is not declared in operations"),
            ),
        }
    }
    Some(VersionSpan {
        from,
        to,
        source: r.source.clone(),
        ops,
        config: r.config.clone(),
        migration: r.migration.clone(),
    })
}

/// The placeholder names a reader declares for its operation's template (06.38): its `writes`, `{report}` when it
/// reads a report, and the run's `{scratch}`, `{cache}` and `{dir}`.
const READER_NAMES: &[&str] = &["scratch", "cache", "dir"];

/// 06.33: the ranges are consecutive, oldest first, with no gap or overlap; only the last is open; each gives a
/// template (words or `null`) for every declared operation.
fn check_ranges(
    spans: &[VersionSpan],
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) {
    for (i, s) in spans.iter().enumerate() {
        let p = ptr("/versions/ranges", i);
        let last = i + 1 == spans.len();
        match &s.to {
            None if !last => ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} is open but not the last (06.33)", s.from),
            ),
            Some(to) if *to <= s.from => ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} ends before it starts (06.33)", s.from),
            ),
            _ => {}
        }
        if let (Some(to), Some(next)) = (&s.to, spans.get(i + 1))
            && *to != next.from
        {
            ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} ends at {to}, the next starts at {} (06.33)", s.from, next.from),
            );
        }
        for name in operations.keys().filter(|n| !s.ops.contains_key(*n)) {
            ctx.issues.error(
                file,
                ptr(&p, "ops"),
                format!("the range from {} gives no template for {name} (06.33)", s.from),
            );
        }
    }
}

/// 06.38: every placeholder of a template is declared by its operation (or by the operation's reader), and every
/// declared parameter, file and base is used.
pub(super) fn check_templates(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
    let Some(v) = &w.versions else { return };
    let none = Operation::default();
    for (i, r) in v.ranges.iter().enumerate() {
        for (name, words) in r.ops.iter().filter_map(|(n, w)| Some((n, w.as_ref()?))) {
            let decl = w.operations.as_ref().and_then(|o| o.get(name)).unwrap_or(&none);
            let reader = w.read.as_ref().and_then(|rd| rd.get(name));
            let provided: Vec<&str> = w.provided.iter().flatten().map(|(k, _)| k.as_str()).collect();
            for y in template_problems(name, words, decl, reader, &provided) {
                ctx.issues.error(file, ptr(&ptr(&ptr("/versions/ranges", i), "ops"), name), format!("{y} (06.38)"));
            }
        }
    }
}

/// What one template of the operation `name` uses that `decl` or its reader does not declare, then what they declare
/// that it does not use.
fn template_problems(
    name: &str,
    words: &[String],
    decl: &Operation,
    reader: Option<&Reader>,
    provided: &[&str],
) -> Vec<String> {
    // `{name:--flag}` names `name`; an environment value (03.69) and a provided value (06.151) are always declared
    let used: Vec<&str> = words
        .iter()
        .flat_map(|x| forge_core::template::placeholders(x))
        .map(|n| n.split_once(':').map_or(n, |(n, _)| n))
        .filter(|n| !n.starts_with("environment.") && !provided.contains(n))
        .collect();
    let file = match decl.files {
        OpFiles::One => Some("file"),
        OpFiles::Many => Some("files"),
        OpFiles::None => None,
    };
    let needs =
        (1..=decl.params).map(|k| k.to_string()).chain(file.map(Into::into)).chain(decl.base.then(|| "base".into()));
    let mut why: Vec<String> = used
        .iter()
        .filter(|n| !declares(decl, reader, n))
        .map(|n| format!("{{{n}}} is not declared by the operation {name}"))
        .collect();
    why.extend(
        needs
            .filter(|n| !used.contains(&n.as_str()))
            .map(|n| format!("{{{n}}} is declared by the operation {name} but not used")),
    );
    why.dedup();
    why
}

/// Whether the placeholder `n` is declared by the operation `decl` or its reader.
fn declares(decl: &Operation, reader: Option<&Reader>, n: &str) -> bool {
    match n {
        "args" => decl.rest,
        "file" => decl.files == OpFiles::One,
        "files" => decl.files == OpFiles::Many,
        "base" => decl.base,
        "report" => reader.is_some_and(|r| r.report != ReportFile::Output),
        // the calling rule's state directory (04.131)
        "state_dir" => true,
        n => n.parse::<u32>().map_or_else(
            |_| reader.is_some_and(|r| READER_NAMES.contains(&n) || r.writes.contains_key(n)),
            |k| k >= 1 && k <= decl.params,
        ),
    }
}
