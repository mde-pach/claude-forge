//! What apply refuses or asks before it plans: Claude Code's and Forge's versions, the selector's consent, the
//! undecided rules.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use forge_apply::desired::CLAUDE_CODE_MIN;
use forge_capabilities::{SelectorConfig, SelectorKey, SelectorStore};
use forge_core::FORGE_VERSION;
use forge_core::ids::RuleId;
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_core::world::proc::Invocation;
use forge_launcher::{LockState, read_lock_state};
use forge_model::{Plan, ProjectSays};

use super::{ApplyFlags, DecidedEntry};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::Entry;
use crate::port::{Question, Reply, Terminal};
use crate::project::Target;

/// The first `<major>.<minor>.<patch>` of `text` (12.6).
fn first_version(text: &str) -> Option<Version> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|word| {
            let parts: Vec<&str> = word.trim_matches('.').split('.').collect();
            (parts.len() >= 3 && parts[..3].iter().all(|p| !p.is_empty()))
                .then(|| Version::parse(&parts[..3].join(".")).ok())
                .flatten()
        })
        .next()
}

/// 12.6: a Claude Code older than this Forge needs is refused before anything is planned or written.
pub(super) fn claude_code_refusal(ctx: &Context<'_>) -> Result<(), AppError> {
    let world = ctx.world;
    let Ok(minimum) = Version::parse(CLAUDE_CODE_MIN) else {
        return Ok(());
    };
    let Some(claude) = world.env.path_dirs().into_iter().map(|d| d.join("claude")).find(|p| p.is_file()) else {
        // No `claude` on the search path: 12.6 refuses it, but nothing to compare here yet; see the crate README.
        return Ok(());
    };
    let found = world
        .proc
        .run(&Invocation::new(&claude).arg("--version"))
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| first_version(&o.stdout_text()));
    match found {
        Some(v) if v < minimum => {
            Err(AppError::Other(format!("Claude Code {v} is too old; forge needs claude >= {CLAUDE_CODE_MIN}")))
        }
        Some(_) => Ok(()),
        None => Err(AppError::Other(format!("Claude Code not found; forge needs claude >= {CLAUDE_CODE_MIN}"))),
    }
}

/// 12.40: with `--upgrade`, an installed Forge older than the pinned one is refused.
pub(super) fn upgrade_refusal(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Option<Exit>, AppError> {
    if !flags.upgrade || flags.target == Target::User {
        return Ok(None);
    }
    let root = crate::project::repository(ctx.world)?;
    let (LockState::Pins(pinned), Ok(installed)) =
        (read_lock_state(&root), forge_core::ids::ReleaseVersion::parse(FORGE_VERSION))
    else {
        return Ok(None);
    };
    if pinned.version().cmp(installed.version()) == Ordering::Greater {
        ctx.out.tell(&format!(
            "this project pins Forge {pinned}, newer than the installed {FORGE_VERSION}; update Forge first (forge self update)"
        ));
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

/// 07.25: the undecided rules, a pack at a time, a child pack before its parent.
pub(super) fn ask_decisions(ctx: &Context<'_>, plan: &Plan<'_, '_>) -> Vec<DecidedEntry> {
    let mut by_pack: BTreeMap<String, Vec<RuleId>> = BTreeMap::new();
    let rules =
        plan.rules().filter(|r| r.is_active() && r.binding.project == ProjectSays::Undecided).map(|r| &r.rule.id);
    let policies =
        plan.policies().filter(|p| p.is_active() && p.binding.project == ProjectSays::Undecided).map(|p| &p.policy.id);
    for id in rules.chain(policies) {
        let pack = id.pack().map(|p| p.to_string()).unwrap_or_default();
        by_pack.entry(pack).or_default().push(id.clone());
    }
    let mut packs: Vec<(String, Vec<RuleId>)> = by_pack.into_iter().collect();
    packs.sort_by(|(a, _), (b, _)| b.matches('/').count().cmp(&a.matches('/').count()).then(a.cmp(b)));
    let mut out = Vec::new();
    for (pack, ids) in packs {
        let question = format!(
            "{pack}: {} rules undecided. Enforce them? [p]roject / [e]ach person / [o]ff / [c]hoose per rule",
            ids.len()
        );
        match ask_one(ctx, &question, &['p', 'e', 'o', 'c']) {
            Some('c') => {
                for id in &ids {
                    let q = format!("{id}: Enforce it? [p]roject / [e]ach person / [o]ff");
                    if let Some(k) = ask_one(ctx, &q, &['p', 'e', 'o']) {
                        out.extend(answer(ctx, k, std::slice::from_ref(id)));
                    }
                }
            }
            Some(k) => out.extend(answer(ctx, k, &ids)),
            None => {}
        }
    }
    out
}

fn ask_one(ctx: &Context<'_>, text: &str, keys: &[char]) -> Option<char> {
    match ctx.prompt.ask(&Question::Choice { text, keys }) {
        Reply::Key(k) if keys.contains(&k) => Some(k),
        _ => None,
    }
}

fn answer(ctx: &Context<'_>, key: char, ids: &[RuleId]) -> Vec<DecidedEntry> {
    let off_reason = || match ctx.prompt.ask(&Question::Line("Why off?")) {
        Reply::Text(t) if !t.trim().is_empty() => t.trim().to_owned(),
        _ => "off at forge apply".to_owned(),
    };
    let reason = (key == 'o').then(off_reason);
    ids.iter()
        .map(|id| {
            let id = id.to_string();
            match key {
                'p' => DecidedEntry { entry: Entry::Project(id), personal_too: false },
                'e' => DecidedEntry { entry: Entry::Personal(id), personal_too: true },
                _ => DecidedEntry { entry: Entry::Off(id, reason.clone().unwrap_or_default()), personal_too: false },
            }
        })
        .collect()
}
