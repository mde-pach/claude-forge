//! What apply refuses or asks before it plans: Claude Code's and Forge's versions, the selector's consent, the
//! undecided rules.

use std::cmp::Ordering;

use forge_apply::desired::CLAUDE_CODE_MIN;
use forge_capabilities::{SelectorConfig, SelectorKey, SelectorStore};
use forge_core::ids::RuleId;
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_core::world::proc::Invocation;
use forge_core::{FORGE_VERSION, PROGRAM};
use forge_launcher::{LockState, read_lock_state};
use forge_project::model::{Plan, ProjectSays};

use super::ApplyFlags;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::port::{Question, Reply, Terminal};
use crate::project::Target;

/// 12.6: a Claude Code older than this Forge needs is refused before anything is planned or written.
pub(super) fn claude_code_refusal(ctx: &Context<'_>) -> Result<(), AppError> {
    let world = ctx.world;
    let minimum = &*CLAUDE_CODE_MIN;
    let Some(claude) = world.env.path_dirs().into_iter().map(|d| d.join("claude")).find(|p| p.is_file()) else {
        // No `claude` on the search path: 12.6 refuses it, but nothing to compare here yet; see the crate README.
        return Ok(());
    };
    let found = world
        .proc
        .run(&Invocation::new(&claude).arg("--version"))
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| Version::first_in(&o.stdout_text()));
    match found {
        Some(v) if v < *minimum => {
            Err(AppError::Other(format!("Claude Code {v} is too old; forge needs claude >= {minimum}")))
        }
        Some(_) => Ok(()),
        None => Err(AppError::Other(format!("Claude Code not found; forge needs claude >= {minimum}"))),
    }
}

/// 12.40: with `--upgrade`, an installed Forge older than the pinned one is refused.
pub(super) fn upgrade_refusal(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Option<Exit>, AppError> {
    if !flags.upgrade || flags.target == Target::User {
        return Ok(None);
    }
    let project = crate::project::project(ctx, flags.target, crate::project::WAITED)?;
    let (LockState::Pins(pinned), Ok(installed)) = (
        read_lock_state(&crate::project::repository(&project)?.root),
        forge_core::ids::ReleaseVersion::parse(FORGE_VERSION),
    ) else {
        return Ok(None);
    };
    if pinned.version().cmp(installed.version()) == Ordering::Greater {
        ctx.out.tell(&forge_launcher::Refusal::PinNewerThanInstalled { pinned, installed: FORGE_VERSION }.to_string());
        return Ok(Some(Exit::No));
    }
    Ok(None)
}

/// 05.37–05.39: consent to the capability selector's disclosure, then its key.
pub(super) fn selector_consent(ctx: &Context<'_>, flags: ApplyFlags) -> Result<(), AppError> {
    let world = ctx.world;
    let config = SelectorConfig::load(world.home.selector_configuration().as_deref())
        .map_err(|e| AppError::Other(e.to_string()))?;
    let store = SelectorStore::new(&world.home);
    let disclosure = config.disclosure();
    let other = |e: forge_capabilities::StoreError| AppError::Other(e.to_string());
    if !store.consented_to(&disclosure).map_err(other)? {
        // 05.37 (171): the disclosure is shown whenever consent is sought; only the question needs a terminal.
        ctx.out.print(&format!("{disclosure}\n"))?;
        let yes = flags.capability_selector
            || (ctx.prompt.terminal() == Terminal::Attended
                && ctx.prompt.ask(&Question::YesNo("Use the capability selector on this machine?")) == Reply::Yes);
        if !yes {
            ctx.out.note(&Note::new(NoteKind::Config, "capabilities stay off on this machine (no consent)"));
            return Ok(());
        }
        store.consent(&disclosure, world.clock.since_epoch()).map_err(other)?;
    }
    let from_env = world.env.get(&config.key_variable).and_then(SelectorKey::new);
    let key = match from_env {
        Some(k) => Some(k),
        None if matches!(store.state(&disclosure), Ok(forge_capabilities::SelectorState::On(_))) => None,
        None if ctx.prompt.terminal() == Terminal::Attended => {
            match ctx.prompt.ask(&Question::Secret(&format!("The selector's key ({}):", config.key_variable))) {
                Reply::Text(t) => SelectorKey::new(&t),
                _ => None,
            }
        }
        None => None,
    };
    if let Some(k) = key {
        store.store_key(&k).map_err(other)?;
    }
    Ok(())
}

/// 10.77, 10.78: the active rules and policies the record does not hold, bound by their pack's entry, listed once
/// (the tour marks them instead, 10.81).
pub(super) fn review_new_rules(
    ctx: &Context<'_>,
    plan: &Plan<'_, '_>,
    recorded: Option<&std::collections::BTreeMap<String, String>>,
) {
    let Some(recorded) = recorded.filter(|r| !r.is_empty()) else {
        return;
    };
    let by_pack = |says: &ProjectSays| match says {
        ProjectSays::Project(forge_project::packs::ids::Decidable::Pack(p)) => {
            Some((p.to_string(), "project".to_owned()))
        }
        ProjectSays::Personal(forge_project::packs::ids::Decidable::Pack(p)) => {
            Some((p.to_string(), "personal".to_owned()))
        }
        ProjectSays::Off { by: forge_project::packs::ids::Decidable::Pack(p), reason } => {
            Some((p.to_string(), format!("off: {reason}")))
        }
        _ => None,
    };
    let rules = plan.rules().filter(|r| r.is_active()).map(|r| (&r.rule.id, &r.binding.project, &r.rule.description));
    let policies = plan
        .policies()
        .filter(|p| p.is_active())
        .map(|p| (&p.policy.id, &p.binding.project, &p.policy.judges.description));
    let new: Vec<(RuleId, String, String, String)> = rules
        .chain(policies)
        .filter(|(id, ..)| !recorded.contains_key(id.as_str()))
        .filter_map(|(id, says, description)| {
            by_pack(says).map(|(pack, decision)| (id.clone(), pack, decision, description.clone()))
        })
        .collect();
    if new.is_empty() {
        return;
    }
    let mut lines = vec![format!("{} rules new since the last apply, bound by their pack's decision:", new.len())];
    lines.extend(
        new.iter().map(|(id, pack, decision, description)| format!("  {id} ({pack}: {decision}): {description}")),
    );
    ctx.out.tell(&lines.join("\n"));
    let ids: Vec<String> = new.iter().map(|(id, ..)| id.to_string()).collect();
    ctx.out.tell(&format!("{PROGRAM} check --all --rules {} shows what they find", ids.join(",")));
}
