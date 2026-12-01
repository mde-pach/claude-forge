//! `forge_keys`: the running rule's `keys` targets (§6.2, §10.5), checked by
//! [`forge_helpers::keys`] on the change: each finding is what the change broke, so the checker
//! takes them as they are (§10.4). The check a rule's keys targets run as is
//! [`forge_packs::keys::check_of`].

use std::io::Write;
use std::sync::OnceLock;

use forge_core::builtin::Scope;
use forge_core::{Finding, NoteKind, Report};
use forge_helpers::keys::{Place, Run, Tree};
use forge_packs::keys::KeysTarget;
use forge_packs::model::Target;

use super::{Invocation, Registry, RunMode, finish};
use crate::scope::Excluded;

pub(super) fn register(r: &mut Registry) {
    r.register_raw("keys", keys);
}

/// The tree as the builtin's context has it.
struct World<'a> {
    inv: &'a Invocation<'a>,
    files: OnceLock<Vec<String>>,
}

impl Tree for World<'_> {
    fn now(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.inv.root().join(path)).ok()
    }

    fn base(&self, path: &str) -> Option<String> {
        if self.is_changed(path) {
            self.inv
                .base_copy(path)
                .and_then(|p| std::fs::read_to_string(p).ok())
        } else {
            self.now(path)
        }
    }

    fn changed(&self) -> &[String] {
        &self.inv.ctx.changed
    }

    fn all(&self) -> bool {
        self.inv.ctx.scope == Scope::All
    }

    fn files(&self) -> Vec<String> {
        self.files
            .get_or_init(|| {
                let git = crate::change::Git::new(self.inv.root());
                let out = git
                    .run(&["ls-files", "-z", "-co", "--exclude-standard"])
                    .unwrap_or_default();
                let excluded = Excluded::of(&self.inv.roles);
                crate::change::split_z(&out)
                    .filter(|f| !excluded.contains(f))
                    .collect()
            })
            .clone()
    }
}

/// Whether an accept entry holds for a finding: its text, its message, or the forms the
/// builtins it replaced wrote (`<path>: <message>`, `<path>:0 <message>`).
pub(super) fn accepted(accepted: &[String], f: &Finding) -> bool {
    let text = f.agent_text();
    let path = f.path.as_deref().unwrap_or("");
    accepted.iter().map(|a| a.trim()).any(|a| {
        a == text
            || a == f.message
            || (!path.is_empty()
                && (a == format!("{path}: {}", f.message)
                    || a == format!("{path}:0 {}", f.message)))
    })
}

/// The places of a target: its `files`, then its tool's config places (§16.2).
fn places(inv: &Invocation<'_>, t: &KeysTarget) -> Vec<Place> {
    let mut out: Vec<Place> = t.files.iter().map(Place::of).collect();
    if let Some(tool) = &t.config
        && let Some(c) = crate::adapters::Adapters::of(inv.root())
            .get(tool)
            .and_then(|a| a.config.clone())
    {
        for f in &c.files {
            out.push(Place {
                file: format!("**/{f}"),
                format: None,
                table: None,
                always: true,
            });
        }
        if let Some(tb) = &c.table {
            out.push(Place {
                file: format!("**/{}", tb.file),
                format: None,
                table: Some(tb.key.clone()),
                always: tb.ends_search,
            });
        }
    }
    out
}

/// A target's `setup`: in the agent's turn, the offer step's edit on a file the change created,
/// as `forge apply` makes it (§3.5); the agent reads `<file>: added <what>.` as advice.
fn setup(
    inv: &Invocation<'_>,
    world: &World<'_>,
    t: &KeysTarget,
) -> Result<Option<Finding>, String> {
    let Some(s) = &t.setup else { return Ok(None) };
    if inv.mode != RunMode::Turn {
        return Ok(None);
    }
    let step = forge_packs::offer::builtin_step(&s.offer, &s.step)?;
    let file = step
        .toml
        .as_ref()
        .map(|x| &x.file)
        .or(step.json.as_ref().map(|x| &x.file))
        .or(step.yaml_items.as_ref().map(|x| &x.file))
        .ok_or_else(|| format!("offer {} step {}: no file edit", s.offer, s.step))?;
    if !world.created(file) {
        return Ok(None);
    }
    let Some(before) = world.now(file) else {
        return Ok(None);
    };
    let after = if let Some(x) = &step.toml {
        forge_helpers::edits::toml_keys(&before, &x.table, &x.keys)
    } else if let Some(x) = &step.json {
        forge_helpers::edits::json_key(&before, &x.key, &x.value, &x.unless)
    } else if let Some(x) = &step.yaml_items {
        forge_helpers::edits::yaml_items(&before, &x.list, &x.key, &x.block)
    } else {
        None
    };
    let Some(after) = after else { return Ok(None) };
    if std::fs::write(inv.root().join(file), &after).is_err() {
        return Ok(None);
    }
    let added = step.added.as_deref().unwrap_or("what Forge sets up");
    Ok(Some(Finding::advice(
        inv.rule().to_owned(),
        format!("{file}: added {added}."),
    )))
}

/// `forge_keys`: the running rule's keys targets on the change.
fn keys(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    let Some(rule) = inv.check.as_ref().map(|c| c.rule.clone()) else {
        inv.note(
            NoteKind::ForgeFailure,
            "forge_keys runs a rule's keys targets, and knows no rule here",
        );
        return 0;
    };
    // compared with the base here: its findings are the change's as they are
    inv.cx.mark_attributed();
    let world = World {
        inv,
        files: OnceLock::new(),
    };
    let run = Run {
        tree: &world,
        rule: inv.rule(),
        cooldown: crate::shell::COOLDOWN_SECONDS,
    };
    let mut report = Report::default();
    let mut hints: Vec<String> = Vec::new();
    for t in rule.enforce.iter().filter_map(|t| match t {
        Target::Keys(k) => Some(k),
        _ => None,
    }) {
        match setup(inv, &world, t) {
            Ok(Some(f)) => report.findings.push(f),
            Ok(None) => {}
            Err(e) => inv.note(NoteKind::ForgeFailure, e),
        }
        let o = forge_helpers::keys::check(t, &places(inv, t), &run);
        let found: Vec<Finding> = o
            .findings
            .into_iter()
            .filter(|f| !accepted(&inv.ctx.accepted, f))
            .collect();
        if !found.is_empty()
            && let Some(h) = &t.hint
            && !hints.contains(h)
        {
            hints.push(h.clone());
        }
        report.findings.extend(found);
        report.notes.extend(o.notes);
    }
    let fails = report.fails();
    let mut buf = Vec::new();
    let code = finish(inv, report, &mut buf);
    let _ = out.write_all(&buf);
    if fails {
        for h in hints {
            let _ = writeln!(out, "{h}");
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earlier_accept_forms_still_hold() {
        let f =
            Finding::error("x/y", "tool.ruff.lint.ignore adds E501").at("pyproject.toml", Some(3));
        for a in [
            "pyproject.toml:3 tool.ruff.lint.ignore adds E501",
            "tool.ruff.lint.ignore adds E501",
            "pyproject.toml: tool.ruff.lint.ignore adds E501",
            "pyproject.toml:0 tool.ruff.lint.ignore adds E501",
        ] {
            assert!(accepted(&[a.to_owned()], &f), "{a}");
        }
        assert!(!accepted(&["pyproject.toml: other".to_owned()], &f));
    }
}
