//! Known vulnerabilities in dependencies (the original `supply-chain.sh`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, NoteKind, Report};

use crate::Options;
use crate::support::extra::{Extra, base_copy, is_all};
use crate::support::git::note;
use forge_check::builtins::CheckBuiltin;
use forge_check::readers::{Call, Hit};

/// `forge_osv`: for each in-scope lock file of the change, the pinned osv-scanner on it and on
/// its base copy, read through its adapter (§16.5: its arguments, Forge's empty config, the
/// markdown table, the messages): each vulnerability it has now whose (package, advisory) the
/// base did not have: a version bump that keeps an advisory the package already had is not the
/// change's. Not with `--all` (no base to compare with).
pub struct Osv(pub Arc<Options>);

impl CheckBuiltin for Osv {
    fn name(&self) -> &'static str {
        "osv"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, _args: &[String]) -> Report {
        let mut r = Report::default();
        let files: Vec<&String> = x
            .files
            .iter()
            .filter(|f| ctx.root.join(f).is_file())
            .collect();
        if is_all(ctx) || files.is_empty() {
            return r;
        }
        if let Err(n) = crate::support::pinned::pinned(&self.0, "osv-scanner") {
            r.notes.push(n.for_rule(ctx.rule.clone()));
            return r;
        }
        for f in files {
            if f.ends_with(".lockb") {
                r.notes.push(note(
                    ctx,
                    NoteKind::NotEnforced,
                    format!("{f} is binary, so osv-scanner cannot read it (bun.lock, the text lock file, can be)"),
                ));
                continue;
            }
            let scan = |cwd: Option<&Path>, what: String| {
                let read = crate::support::read_op(
                    &self.0,
                    ctx,
                    x,
                    "osv-scanner",
                    "scan",
                    &Call {
                        args: vec![lock_arg(f)],
                        cwd: cwd.map(Path::to_path_buf),
                        fails: Some((
                            NoteKind::Environment,
                            format!("osv-scanner could not scan {what} ({{why}})"),
                        )),
                        ..Call::default()
                    },
                );
                if read.notes.is_empty() {
                    Ok(read.hits)
                } else {
                    Err(read.notes)
                }
            };
            let now = match scan(None, f.clone()) {
                Ok(v) => v,
                Err(n) => {
                    r.notes.extend(n);
                    continue;
                }
            };
            let then = match (base_copy(ctx, f), ctx.base.as_deref()) {
                (Some(_), Some(base)) => match scan(Some(base), format!("the base copy of {f}")) {
                    Ok(v) => v,
                    Err(n) => {
                        r.notes.extend(n);
                        continue;
                    }
                },
                _ => Vec::new(),
            };
            for h in new_vulns(&then, &now) {
                r.findings
                    .push(Finding::error(&ctx.rule, &h.message).at(f.as_str(), Some(0)));
            }
        }
        r
    }
}

/// The lock file as osv-scanner's `-L` takes it (`requirements.txt:<path>` for a
/// requirements*.txt).
fn lock_arg(lock: &str) -> String {
    let name = lock.rsplit('/').next().unwrap_or(lock);
    if name.starts_with("requirements") && name.ends_with(".txt") {
        format!("requirements.txt:{lock}")
    } else {
        lock.to_string()
    }
}

/// The vulnerabilities of `now` whose package and advisory `then` does not have (at any
/// version), once each, by package, version and advisory.
fn new_vulns<'a>(then: &[Hit], now: &'a [Hit]) -> Vec<&'a Hit> {
    let field = |h: &Hit, k: &str| h.fields.get(k).cloned().unwrap_or_default();
    let old: BTreeSet<(String, String)> = then
        .iter()
        .map(|h| (field(h, "package"), field(h, "id")))
        .collect();
    let mut new: BTreeMap<(String, String, String, String), &Hit> = BTreeMap::new();
    for h in now {
        if !old.contains(&(field(h, "package"), field(h, "id"))) {
            let key = (
                field(h, "package"),
                field(h, "version"),
                field(h, "id"),
                field(h, "fixed"),
            );
            new.entry(key).or_insert(h);
        }
    }
    new.into_values().collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Hit, new_vulns};

    /// A bump under an advisory the package already had is not new; a new advisory, or a new
    /// package with one, is.
    #[test]
    fn a_vulnerability_is_new_by_package_and_advisory() {
        let v = |p: &str, ver: &str, id: &str| Hit {
            path: None,
            line: None,
            message: format!("{p}@{ver} {id}"),
            fields: BTreeMap::from([
                ("package".to_string(), p.to_string()),
                ("version".to_string(), ver.to_string()),
                ("id".to_string(), id.to_string()),
            ]),
        };
        let then = [v("qs", "6.5.2", "GHSA-a")];
        let now = [
            v("qs", "6.5.3", "GHSA-a"),
            v("qs", "6.5.3", "GHSA-b"),
            v("ms", "2.0.0", "GHSA-a"),
        ];
        let new: Vec<&str> = new_vulns(&then, &now)
            .into_iter()
            .map(|h| h.message.as_str())
            .collect();
        assert_eq!(new, ["ms@2.0.0 GHSA-a", "qs@6.5.3 GHSA-b"]);
    }
}
