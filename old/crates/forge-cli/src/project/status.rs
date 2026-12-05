//! `forge status` and `forge explain`.

use forge_detect::list_repo_files;
use forge_packs::glob::glob_to_regex;
use forge_packs::model::{Level, Origin, PackSource};
use forge_render::changes::role_summary;
use forge_render::report::{
    ToolProbe, audit_rules, enforcement, enforcement_summary, format_audits, with_audit,
};
use serde::Serialize;
use serde_json::json;

use super::io::Error;
use super::{
    Ctx, FORGE_VERSION, Flags, base_of, context, load_packs, person_notes, pin_differences,
    precommit,
};

#[derive(Debug, Serialize)]
struct RoleFiles {
    name: String,
    summary: String,
    patterns: Vec<String>,
    sources: Vec<String>,
    matching: usize,
    notes: Vec<String>,
    rules: Vec<String>,
}

/// An active rule its `when.facts` leave out on this machine (§6.1): judged as the checker
/// judges it when the rule runs, so it stays in the plan and the lock.
#[derive(Debug, Serialize)]
struct GatedHere {
    id: String,
    fact: String,
    value: String,
    needs: Vec<String>,
}

fn gated_here(ctx: &Ctx) -> Vec<GatedHere> {
    if ctx.level != Level::Project {
        return Vec::new();
    }
    let facts = forge_check::facts::Facts::new(&ctx.base);
    ctx.plan
        .active
        .iter()
        .filter_map(|st| {
            let u = facts.unmet(&st.rule, st.dirs.as_deref())?;
            Some(GatedHere {
                id: st.rule.id.clone(),
                fact: u.fact,
                value: u.value,
                needs: u.want,
            })
        })
        .collect()
}

fn role_files(ctx: &Ctx) -> Vec<RoleFiles> {
    if ctx.level != Level::Project || ctx.plan.roles.is_empty() {
        return Vec::new();
    }
    let files = list_repo_files(&ctx.base);
    ctx.plan
        .roles
        .iter()
        .map(|r| {
            let inc: Vec<_> = r
                .patterns
                .iter()
                .filter(|p| !p.exclude)
                .map(|p| glob_to_regex(&p.glob))
                .collect();
            let exc: Vec<_> = r
                .patterns
                .iter()
                .filter(|p| p.exclude)
                .map(|p| glob_to_regex(&p.glob))
                .collect();
            let matching = files
                .iter()
                .filter(|f| {
                    inc.iter().any(|re| re.is_match(f).unwrap_or(false))
                        && !exc.iter().any(|re| re.is_match(f).unwrap_or(false))
                })
                .count();
            let mut sources: Vec<String> = Vec::new();
            for p in &r.patterns {
                if !sources.contains(&p.source) {
                    sources.push(p.source.clone());
                }
            }
            RoleFiles {
                name: r.name.clone(),
                summary: role_summary(r),
                patterns: ctx.plan.role_globs[&r.name].clone(),
                sources,
                matching,
                notes: r.notes.clone(),
                rules: r.rules.clone(),
            }
        })
        .collect()
}

/// The remote's default branch (origin/HEAD), else "main".
fn default_branch(ctx: &Ctx) -> String {
    std::process::Command::new("git")
        .args([
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ])
        .current_dir(&ctx.base)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .strip_prefix("origin/")
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "main".into())
}

pub fn status(flags: &Flags, json_out: bool, probe: &dyn ToolProbe) -> Result<u8, Error> {
    let ctx = context(flags)?;
    let p = &ctx.plan;
    let audits = if ctx.level == Level::Project {
        audit_rules(p, probe)
    } else {
        Vec::new()
    };
    let missing = probe.missing_tools(p);
    let rules = enforcement(p, &audits, &missing);
    let versions = probe.tool_versions(p);
    let ch = ctx.changes()?;
    let notes = person_notes(&ctx, probe);
    let mut drift: Vec<String> = Vec::new();
    drift.extend(
        ch.drift
            .iter()
            .map(|d| format!("{d} modified since the last apply")),
    );
    drift.extend(
        ch.conflicts
            .iter()
            .map(|c| format!("{c} is not a forge file")),
    );
    drift.extend(
        ch.rules_changed
            .iter()
            .map(|id| format!("rule {id} changed since the last apply")),
    );
    drift.extend(
        ch.capabilities_changed
            .iter()
            .map(|id| format!("capability {id} changed since the last apply")),
    );
    drift.extend(ch.roles_changed.iter().cloned());
    for e in &ch.missing_entries {
        drift.push(format!("{}: missing {} {}", e.file, e.path, e.value));
    }
    for f in &ch.block_drift {
        drift.push(format!(
            "{f}: forge's pre-commit block modified since the last apply"
        ));
    }
    for b in &ch.blocks {
        drift.push(format!(
            "{}: forge's pre-commit block is missing or out of date (apply updates it)",
            b.path
        ));
    }
    drift.extend(ch.overridden.iter().cloned());
    // the project's tool configs: a change apply makes, or one the project makes itself (§11.1)
    for e in &ctx.tools.edits {
        drift.push(format!(
            "{}: {} (apply does it)",
            e.path,
            if e.before.is_some() {
                "does not take Forge's settings of the project's rules"
            } else {
                "missing: the tool's config with Forge's settings"
            }
        ));
    }
    drift.extend(ctx.tools.manual.iter().cloned());
    if ctx.migration.is_some() {
        drift.push(
            "the repository has forge 0.5's layout (forge apply moves it to the new one)".into(),
        );
    }
    if ctx.lock.is_some() && (!ch.writes.is_empty() || !ch.deletes.is_empty()) {
        drift.push(format!(
            "{} file(s) differ from what apply would write (forge diff)",
            ch.writes.len() + ch.deletes.len()
        ));
    }
    let pre = (ctx.level == Level::Project).then(|| precommit::state(&ctx));
    let setup = super::offers::pending(&ctx);
    let pins = pin_differences(&ctx);
    let caps = super::capabilities::statuses(&ctx);
    let here = gated_here(&ctx);
    if json_out {
        let enforced = rules.iter().filter(|r| r.enforced).count();
        let v = json!({
            "forge_version": FORGE_VERSION,
            "level": ctx.level.as_str(),
            "base": ctx.base,
            "applied": ctx.lock.as_ref().map(|l| l.forge.clone()),
            "packs": p.packs,
            "inactive_packs": p.removed_packs,
            "counts": {"active": rules.len(), "enforced": enforced, "not_enforced": rules.len() - enforced},
            "rules": rules,
            "off": p.disabled,
            "undecided": p.undecided,
            "just_me": p.active.iter().filter(|st| st.just_me).map(|st| &st.rule.id).collect::<Vec<_>>(),
            "gated": p.gated,
            "gated_here": here,
            "switched_off": p.switched_off,
            "deprecated": p.deprecated,
            "capabilities": caps,
            "capability_engine": super::capabilities::engine_off().unwrap_or_else(|| "on".into()),
            "inactive_capabilities": p.inactive_capabilities,
            "audits": audits,
            "missing_tools": missing,
            "tool_versions": versions,
            "tool_pins": pins.iter().map(|(t, l, o)| json!({"tool": t, "locked": l, "forge": o})).collect::<Vec<_>>(),
            "pre_commit": pre,
            "drift": drift,
            "setup": setup,
            "files": role_files(&ctx),
            "notes": notes,
            "warnings": p.warnings,
        });
        println!("{}", serde_json::to_string_pretty(&v).expect("JSON"));
        return Ok(0);
    }
    println!(
        "forge {FORGE_VERSION}: {} level, {}",
        ctx.level,
        ctx.base.display()
    );
    match &ctx.lock {
        Some(l) => println!("applied with forge {}", l.forge),
        None => println!("not applied yet (run forge apply)"),
    }
    println!();
    println!("Packs:");
    for pk in &p.packs {
        println!("  {} ({})", pk.id, pk.why);
    }
    for pk in &p.removed_packs {
        println!("  {}: not active ({})", pk.id, pk.why);
    }
    for w in &p.warnings {
        println!("forge: {w}");
    }
    println!();
    println!("Rules: {}", enforcement_summary(&rules));
    for st in &p.active {
        let local = if st.rule.origin == Origin::Local {
            " (local)"
        } else {
            ""
        };
        let mine = if st.just_me { " (just me)" } else { "" };
        println!("  {}{local}{mine}", st.rule.id);
        for e in &st.enforced {
            println!("    {}", with_audit(e, &st.rule.id, &audits));
        }
        for n in &st.not_enforced {
            println!("    {n}");
        }
    }
    if !p.disabled.is_empty() {
        println!("\nOff:");
        for d in &p.disabled {
            println!("  {}: {}", d.id, d.reason);
        }
    }
    if !p.undecided.is_empty() {
        println!(
            "\nUndecided (enforced for the project until someone decides; forge apply asks): {}",
            p.undecided.join(", ")
        );
    }
    if !p.gated.is_empty() {
        println!("\nInactive (version gate):");
        for g in &p.gated {
            println!("  {}: needs {}", g.id, g.needs);
        }
    }
    if !here.is_empty() {
        println!("\nLeft out here (facts on this machine):");
        for g in &here {
            println!(
                "  {}: {} is {} (it needs {})",
                g.id,
                g.fact,
                g.value,
                g.needs.join(" or ")
            );
        }
    }
    if !p.switched_off.is_empty() {
        println!("\nSwitched off by packs:");
        for o in &p.switched_off {
            let by = if o.rules.is_empty() {
                String::new()
            } else {
                format!("; not asked for by {}", o.rules.join(", "))
            };
            println!("  {} {} ({}): {}{by}", o.tool, o.expects, o.pack, o.reason);
        }
    }
    for d in &p.deprecated {
        println!("  {}: deprecated, replaced by {}", d.id, d.replaced_by);
    }
    if !caps.is_empty() || !p.inactive_capabilities.is_empty() {
        println!("\nCapabilities ({}):", super::capabilities::engine_line());
        for c in &caps {
            println!("  {}", super::capabilities::line(c));
        }
        for c in &p.inactive_capabilities {
            println!("  {}: not active ({})", c.id, c.why);
        }
    }
    let roles = role_files(&ctx);
    if !roles.is_empty() {
        println!("\nFiles:");
        for r in roles {
            let none = if r.matching == 0 {
                "; matches no file here"
            } else {
                ""
            };
            println!("  @{}: {}{none}", r.name, r.summary);
            for n in r.notes {
                println!("    {n}");
            }
        }
    }
    if !audits.is_empty() {
        println!("\nAudit:");
        println!("  {}", format_audits(&audits).replace('\n', "\n  "));
    }
    println!();
    if drift.is_empty() {
        println!("Drift: none");
    } else {
        println!("Drift:");
        for d in &drift {
            println!("  {d}");
        }
    }
    if ctx.level == Level::Project {
        if setup.is_empty() {
            println!("Setup: complete");
        } else {
            println!("Setup (forge apply offers it):");
            for s in &setup {
                println!("  {s}");
            }
        }
    }
    if missing.is_empty() {
        println!("Missing tools: none");
    } else {
        println!("Missing tools:");
        for m in &missing {
            println!("  {m}");
        }
    }
    if ctx.level == Level::Project {
        if versions.is_empty() {
            println!("Tool versions: nothing reported");
        } else {
            println!("Tool versions:");
            for v in &versions {
                println!("  {v}");
            }
        }
        if ctx.lock.is_some() {
            if pins.is_empty() {
                println!("Tool pins: as this Forge pins them");
            } else {
                println!("Tool pins (forge.lock, then this Forge's; forge apply rewrites them):");
                for (t, locked, ours) in &pins {
                    let side = |v: &str| {
                        if v.is_empty() {
                            "not pinned".to_string()
                        } else {
                            v.to_string()
                        }
                    };
                    println!("  {t}: {} -> {}", side(locked), side(ours));
                }
            }
        }
        println!();
        let pre = pre.expect("project");
        match (&pre.file, pre.installed) {
            (Some(f), true) => {
                println!("Pre-commit: {f}{}", if pre.forge { " (forge)" } else { "" })
            }
            _ => println!("Pre-commit: {}", precommit::not_checked(&ctx, &pre)),
        }
        println!(
            "CI step, pull requests: claude-forge check --since origin/{}",
            default_branch(&ctx)
        );
        println!("CI step, the default branch: claude-forge check --all");
    }
    if !notes.is_empty() {
        println!("\nNotes:");
        for n in &notes {
            println!("  {n}");
        }
    }
    Ok(0)
}

pub fn explain(id: &str, flags: &Flags, probe: &dyn ToolProbe) -> Result<u8, Error> {
    let level = if flags.user {
        Level::User
    } else {
        Level::Project
    };
    let base = base_of(level).ok();
    let set = match &base {
        Some(b) => load_packs(level, b)?,
        None => load_packs(Level::User, std::path::Path::new("."))?,
    };
    if let Some(cap) = set.capability(id) {
        return explain_capability(cap.clone(), &set, base.as_deref(), flags);
    }
    let rule = set
        .local_rules
        .iter()
        .find(|r| r.id == id)
        .or_else(|| {
            set.packs
                .values()
                .flat_map(|p| &p.rules)
                .find(|r| r.id == id)
        })
        .ok_or_else(|| Error::new(format!("forge: unknown rule or capability {id}")))?
        .clone();
    let pack_source = set.packs.get(&rule.pack).map(|p| p.source);
    let text = match (rule.origin, pack_source) {
        (Origin::Pack, Some(PackSource::Builtin)) => {
            forge_packs::builtin_file(&rule.file).map(|b| String::from_utf8_lossy(b).into_owned())
        }
        _ => base
            .as_ref()
            .and_then(|b| std::fs::read_to_string(b.join(&rule.file)).ok()),
    }
    .unwrap_or_default();
    println!("# {}", rule.file);
    print!("{text}");
    println!();
    if base.is_none() {
        println!("Not in a git repository: no project-specific enforcement to show.");
        return Ok(0);
    }
    let ctx = context(flags)?;
    let p = &ctx.plan;
    if let Some(d) = p.disabled.iter().find(|d| d.id == id) {
        println!("Off here: {}", d.reason);
    } else if let Some(g) = p.gated.iter().find(|g| g.id == id) {
        println!("Not active here: the rule needs {}.", g.needs);
    } else if let Some(g) = gated_here(&ctx).into_iter().find(|g| g.id == id) {
        println!(
            "Left out here: {} is {} on this machine; the rule needs {}.",
            g.fact,
            g.value,
            g.needs.join(" or ")
        );
    } else if let Some(st) = p.active.iter().find(|s| s.rule.id == id) {
        println!("Enforced here:");
        let audits = if ctx.level == Level::Project {
            audit_rules(p, probe)
        } else {
            Vec::new()
        };
        for e in &st.enforced {
            println!("  {}", with_audit(e, &st.rule.id, &audits));
        }
        for n in &st.not_enforced {
            println!("  {n}");
        }
        if st.enforced.is_empty() {
            println!("  nowhere");
        }
        if ctx.level == Level::Project {
            let mine: Vec<_> = audits.iter().filter(|a| a.rule == id).collect();
            if !mine.is_empty() {
                println!("{}", format_audits(mine));
            }
        }
    } else {
        println!(
            "Not active here: pack {} is not active at {} level.",
            rule.pack, ctx.level
        );
    }
    Ok(0)
}

/// `forge explain <capability id>`: the file, then whether it is active here, available on this
/// machine, and how it is delivered (§20).
fn explain_capability(
    cap: forge_packs::model::Capability,
    set: &forge_packs::PackSet,
    base: Option<&std::path::Path>,
    flags: &Flags,
) -> Result<u8, Error> {
    let pack_source = set.packs.get(&cap.pack).map(|p| p.source);
    let text = match (cap.origin, pack_source) {
        (Origin::Pack, Some(PackSource::Builtin)) => {
            forge_packs::builtin_file(&cap.file).map(|b| String::from_utf8_lossy(b).into_owned())
        }
        _ => base.and_then(|b| std::fs::read_to_string(b.join(&cap.file)).ok()),
    }
    .unwrap_or_default();
    println!("# {}", cap.file);
    print!("{text}");
    println!();
    if base.is_none() || flags.user {
        println!("Not in a git repository: capabilities are given at project level only.");
        return Ok(0);
    }
    let ctx = context(flags)?;
    let p = &ctx.plan;
    if let Some(d) = p.disabled.iter().find(|d| d.id == cap.id) {
        println!("Off here: {}", d.reason);
    } else if let Some(off) = p.inactive_capabilities.iter().find(|c| c.id == cap.id) {
        println!("Not active here: {}.", off.why);
    } else if p.capabilities.iter().any(|c| c.id == cap.id) {
        let st = super::capabilities::statuses(&ctx)
            .into_iter()
            .find(|s| s.id == cap.id)
            .expect("an active capability has a status");
        println!("Active here: {}", super::capabilities::line(&st));
    } else {
        println!("Not active here: pack {} is not active.", cap.pack);
    }
    Ok(0)
}
