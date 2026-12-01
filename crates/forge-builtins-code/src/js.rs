//! JavaScript packages: lock file sources (the original `javascript.sh`).

use std::sync::Arc;

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, NoteKind, Report};

use crate::Options;
use crate::ctx::Extra;
use crate::util::{last_line, note};
use forge_check::builtins::CheckBuiltin;

/// `forge_lockfile_lint`: the pinned lockfile-lint on each in-scope package-lock.json: every
/// package resolves from registry.npmjs.org, over https, with a sha512 integrity.
pub struct LockfileLint(pub Arc<Options>);

impl CheckBuiltin for LockfileLint {
    fn name(&self) -> &'static str {
        "lockfile_lint"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, _args: &[String]) -> Report {
        let mut r = Report::default();
        let locks: Vec<String> = x
            .scope_files(&ctx.root)
            .into_iter()
            .filter(|f| {
                (f == "package-lock.json" || f.ends_with("/package-lock.json"))
                    && ctx.root.join(f).is_file()
            })
            .collect();
        if locks.is_empty() {
            return r;
        }
        let bin = match crate::tools::pinned(&self.0, "lockfile-lint") {
            Ok(b) => b,
            Err(n) => {
                r.notes.push(n.for_rule(ctx.rule.clone()));
                return r;
            }
        };
        for f in locks {
            let out = crate::tools::command(&bin)
                .args([
                    "--type",
                    "npm",
                    "--allowed-hosts",
                    "npm",
                    "--validate-https",
                    "--validate-integrity",
                    "--path",
                    &f,
                ])
                .current_dir(&ctx.root)
                .env("NO_COLOR", "1")
                .output();
            let out = match out {
                Ok(o) => o,
                Err(e) => {
                    r.notes.push(note(
                        ctx,
                        NoteKind::ForgeFailure,
                        format!("lockfile-lint could not run ({e})"),
                    ));
                    return r;
                }
            };
            if out.status.success() {
                continue;
            }
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let found = lockfile_lint_findings(&text);
            if found.is_empty() {
                r.notes.push(note(
                    ctx,
                    NoteKind::ForgeFailure,
                    format!("lockfile-lint could not run ({})", last_line(&out)),
                ));
                return r;
            }
            for (pkg, what, want, got) in found {
                r.findings.push(
                    Finding::error(
                        &ctx.rule,
                        format!("{pkg}: {what} (expected {want}, actual {got})"),
                    )
                    .at(&f, Some(0)),
                );
            }
        }
        r
    }
}

/// lockfile-lint's "detected … for package: <pkg>" blocks: package, problem, expected, actual.
fn lockfile_lint_findings(text: &str) -> Vec<(String, String, String, String)> {
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("regex");
    let hash = regex::Regex::new(r"-[0-9a-f]{40}$").expect("regex");
    let text = ansi.replace_all(text, "");
    let mut out = vec![];
    let (mut pkg, mut what, mut want) = (String::new(), String::new(), String::new());
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("detected ") {
            let (w, p) = rest.split_once(" for package: ").unwrap_or((rest, rest));
            what = w.to_string();
            pkg = hash.replace(p, "").into_owned();
        } else if let Some(v) = l.trim_start().strip_prefix("expected: ") {
            want = v.to_string();
        } else if let Some(v) = l.trim_start().strip_prefix("actual: ") {
            out.push((pkg.clone(), what.clone(), want.clone(), v.to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockfile_lint_output() {
        let out = "detected invalid host(s) for package: left-pad@1.3.0-0123456789abcdef0123456789abcdef01234567\n    expected: registry.npmjs.org\n    actual: evil.example.com\n\n \u{1b}[31merror\u{1b}[0m";
        assert_eq!(
            lockfile_lint_findings(out),
            vec![(
                "left-pad@1.3.0".to_string(),
                "invalid host(s)".to_string(),
                "registry.npmjs.org".to_string(),
                "evil.example.com".to_string()
            )]
        );
    }
}
