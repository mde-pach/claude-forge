//! The tests pytest runs for a change: the changed test files, and the test files named after
//! the changed modules.

use std::collections::BTreeSet;
use std::path::Path;

use forge_core::{Finding, Report};

use crate::Ext;

/// `forge_related_py_tests <files>`: the changed test files, and `tests/**/test_<module>.py` for
/// each changed module; at Stop also the test files edited during the turn
/// (`<snapshot>/touched`), even when the edit was reverted. Sorted, one per line.
pub fn related_py_tests(x: &Ext<'_>, args: &[String]) -> Report {
    let root = x.check.cwd.clone();
    let is_test =
        |b: &str| (b.starts_with("test_") || b.ends_with("_test.py")) && b.ends_with(".py");
    let mut found = BTreeSet::new();
    let turn = x.ctx.scope == forge_core::builtin::Scope::Turn && x.check.snapshot.is_some();
    if turn
        && let Some(t) = x
            .check
            .snapshot
            .as_ref()
            .and_then(|s| std::fs::read_to_string(s.join("touched")).ok())
    {
        for f in t.lines() {
            let base = f.rsplit('/').next().unwrap_or(f);
            if is_test(base) && root.join(f).is_file() {
                found.insert(f.to_string());
            }
        }
    }
    fn walk(dir: &Path, rel: &str, want: &str, out: &mut BTreeSet<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let r = format!("{rel}/{name}");
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), &r, want, out);
            } else if name == want {
                out.insert(r);
            }
        }
    }
    for f in args {
        if !f.ends_with(".py") {
            continue;
        }
        let base = f.rsplit('/').next().unwrap_or(f);
        if is_test(base) {
            if root.join(f).is_file() {
                found.insert(f.clone());
            }
        } else if base != "__init__.py" && base != "conftest.py" && root.join("tests").is_dir() {
            walk(
                &root.join("tests"),
                "tests",
                &format!("test_{base}"),
                &mut found,
            );
        }
    }
    // the lines are data for the command around the call (`set -- $(forge_related_py_tests …)`)
    Report {
        findings: found
            .into_iter()
            .map(|f| Finding::error(x.ctx.rule.clone(), f))
            .collect(),
        notes: vec![],
    }
}
