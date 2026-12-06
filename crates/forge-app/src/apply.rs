//! `forge apply` (chapter 10, 05.66–05.90, 07.25–07.28, 12.40): decisions asked, the change set written with
//! consent, setups proposed in rounds, the plan's tools provisioned, the notes printed.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use forge_apply::desired::CLAUDE_CODE_MIN;
use forge_apply::setup::{Command, accept};
use forge_apply::{Audience, ChangeSet, Consent, Proposal};
use forge_capabilities::{SelectorConfig, SelectorKey, SelectorStore};
use forge_core::FORGE_VERSION;
use forge_core::ids::{RuleId, SetupId};
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_core::world::env::Downloads;
use forge_core::world::proc::Invocation;
use forge_launcher::{LockState, Pin, read_lock_state};
use forge_model::{Plan, ProjectSays};
use forge_tools::provision::NetPolicy;

use crate::analysis::{Analysis, analyse};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{DECLINED, Entry, Recorded, record};
use crate::pipeline::enforcement_tools;
use crate::port::{Question, Reply, Terminal};
use crate::project::{Loaded, PERSONAL_FILE, PROJECT_FILE, Target};
use crate::writing::{Outcome, confirm, diff_text, notice_lines, write_changes};

/// At most this many plan-write-setup rounds in one apply (05.80).
const ROUNDS: usize = 3;

/// What `forge apply` was asked (11's setup-command flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per command-line flag (11 Formats)"
)]
pub struct ApplyFlags {
    /// The level.
    pub target: Target,
    /// `--dry-run`: print the change set, write nothing, ask nothing (10.58).
    pub dry_run: bool,
    /// `--yes`: confirm shared changes and accept proposed setups (not a hook manager's block).
    pub yes: bool,
    /// `--force`: overwrite drifted and not-Forge's files (10.6).
    pub force: bool,
    /// `--pre-commit`: consent to the commit check.
    pub pre_commit: bool,
    /// `--capability-selector` (with `--user`): consent to the selector without a terminal.
    pub capability_selector: bool,
    /// `--upgrade`: the installed Forge writes the lock whatever it pins (12.40).
    pub upgrade: bool,
}

impl ApplyFlags {
    fn asks(&self, ctx: &Context<'_>) -> bool {
        !self.dry_run && !self.yes && ctx.prompt.terminal() == Terminal::Attended
    }
}

/// `forge apply`: exit 0 when written or up to date; 1 on a stuck change, a refused consent, a failed write, or a
/// confirmation needed without a terminal (11.31).
pub fn apply(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Exit, AppError> {
    claude_code_refusal(ctx)?;
    if let Some(exit) = upgrade_refusal(ctx, flags)? {
        return Ok(exit);
    }
    if flags.target == Target::User && !flags.dry_run {
        selector_consent(ctx, flags)?;
    }
    let mut asked_decisions = false;
    let mut first = true;
    let mut exit = Exit::Done;
    let mut totals = Totals::default();
    for _ in 0..ROUNDS {
        let loaded = Loaded::load(ctx, flags.target)?;
        loaded.refuse_unknown_ids()?;
        let round = analyse(ctx, &loaded, NetPolicy::Allowed, |a| {
            if !asked_decisions && flags.target != Target::User && flags.asks(ctx) {
                let entries = ask_decisions(ctx, a.plan);
                if !entries.is_empty() {
                    return Ok(Round::Decided(entries));
                }
            }
            round(ctx, flags, a, first, &mut totals)
        })?;
        first = false;
        match round {
            Round::Decided(entries) => {
                asked_decisions = true;
                record_decisions(ctx, &loaded, &entries)?;
            }
            Round::Ended { exit: e, declined } => {
                record_decisions(ctx, &loaded, &declined)?;
                exit = e;
                break;
            }
            Round::Again { declined } => {
                record_decisions(ctx, &loaded, &declined)?;
            }
        }
    }
    totals.say(ctx);
    Ok(exit)
}

/// What every round of one apply wrote, said once at its end (05.76).
#[derive(Debug, Default)]
struct Totals {
    written: usize,
    to_commit: Vec<String>,
}

impl Totals {
    fn say(mut self, ctx: &Context<'_>) {
        self.to_commit.sort();
        self.to_commit.dedup();
        if self.written == 0 && self.to_commit.is_empty() {
            return;
        }
        let mut summary = format!("applied {} change(s)", self.written);
        if !self.to_commit.is_empty() {
            summary.push_str(&format!("; to commit: {}", self.to_commit.join(", ")));
        }
        ctx.out.tell(&summary);
    }
}

/// What one round ended with.
enum Round {
    /// The person decided: record and plan again (07.26).
    Decided(Vec<DecidedEntry>),
    /// Done; with the setups declined.
    Ended {
        exit: Exit,
        declined: Vec<DecidedEntry>,
    },
    /// A setup was accepted: plan again (05.80).
    Again { declined: Vec<DecidedEntry> },
}

/// An entry and the file it goes to.
#[derive(Debug, Clone)]
struct DecidedEntry {
    entry: Entry,
    personal_too: bool,
}

fn record_decisions(
    ctx: &Context<'_>,
    loaded: &Loaded<'_>,
    entries: &[DecidedEntry],
) -> Result<(), AppError> {
    let Some(root) = &loaded.root else {
        return Ok(());
    };
    let project: Vec<Entry> = entries.iter().map(|e| e.entry.clone()).collect();
    if let Recorded::ByHand(lines) = record(&root.join(PROJECT_FILE), &project)? {
        ctx.out.tell(&format!(
            "{PROJECT_FILE}'s decisions are a flow mapping; add these entries to it:"
        ));
        for l in lines {
            ctx.out.tell(&format!("  {l}"));
        }
    }
    let personal: Vec<Entry> = entries
        .iter()
        .filter(|e| e.personal_too)
        .map(|e| e.entry.clone())
        .collect();
    if let Recorded::ByHand(lines) = record(&root.join(PERSONAL_FILE), &personal)? {
        ctx.out.tell(&format!(
            "{PERSONAL_FILE}'s decisions are a flow mapping; add these entries to it:"
        ));
        for l in lines {
            ctx.out.tell(&format!("  {l}"));
        }
    }
    Ok(())
}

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
fn claude_code_refusal(ctx: &Context<'_>) -> Result<(), AppError> {
    let world = ctx.world;
    let Ok(minimum) = Version::parse(CLAUDE_CODE_MIN) else {
        return Ok(());
    };
    let Some(claude) = world
        .env
        .path_dirs()
        .into_iter()
        .map(|d| d.join("claude"))
        .find(|p| p.is_file())
    else {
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
        Some(v) if v < minimum => Err(AppError::Other(format!(
            "Claude Code {v} is too old; forge needs claude >= {CLAUDE_CODE_MIN}"
        ))),
        Some(_) => Ok(()),
        None => Err(AppError::Other(format!(
            "Claude Code not found; forge needs claude >= {CLAUDE_CODE_MIN}"
        ))),
    }
}

/// 12.40: with `--upgrade`, an installed Forge older than the pinned one is refused.
fn upgrade_refusal(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Option<Exit>, AppError> {
    if !flags.upgrade || flags.target == Target::User {
        return Ok(None);
    }
    let root = crate::project::repository(ctx.world)?;
    let (LockState::Pins(pinned), Ok(installed)) =
        (read_lock_state(&root), Pin::parse(FORGE_VERSION))
    else {
        return Ok(None);
    };
    if pinned.cmp_version(&installed) == Ordering::Greater {
        ctx.out.tell(&format!(
            "this project pins Forge {pinned}, newer than the installed {FORGE_VERSION}; update Forge first (forge self update)"
        ));
        return Ok(Some(Exit::No));
    }
    Ok(None)
}

/// 05.37–05.39: consent to the capability selector's disclosure, then its key.
fn selector_consent(ctx: &Context<'_>, flags: ApplyFlags) -> Result<(), AppError> {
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
                && ctx.prompt.ask(&Question::YesNo(
                    "Use the capability selector on this machine?",
                )) == Reply::Yes);
        if !yes {
            ctx.out.note(&Note::new(
                NoteKind::Config,
                "capabilities stay off on this machine (no consent)",
            ));
            return Ok(());
        }
        store
            .consent(&disclosure, world.clock.since_epoch())
            .map_err(other)?;
    }
    let from_env = world
        .env
        .get(&config.key_variable)
        .and_then(SelectorKey::new);
    let key = match from_env {
        Some(k) => Some(k),
        None if matches!(
            store.state(&disclosure),
            Ok(forge_capabilities::SelectorState::On(_))
        ) =>
        {
            None
        }
        None if ctx.prompt.terminal() == Terminal::Attended => {
            match ctx.prompt.ask(&Question::Secret(&format!(
                "The selector's key ({}):",
                config.key_variable
            ))) {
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
fn ask_decisions(ctx: &Context<'_>, plan: &Plan<'_, '_>) -> Vec<DecidedEntry> {
    let mut by_pack: BTreeMap<String, Vec<RuleId>> = BTreeMap::new();
    let rules = plan
        .rules()
        .filter(|r| r.placement.at().is_some() && r.binding.project == ProjectSays::Undecided)
        .map(|r| &r.rule.id);
    let policies = plan
        .policies()
        .filter(|p| p.placement.at().is_some() && p.binding.project == ProjectSays::Undecided)
        .map(|p| &p.policy.id);
    for id in rules.chain(policies) {
        let pack = id.pack().map(|p| p.to_string()).unwrap_or_default();
        by_pack.entry(pack).or_default().push(id.clone());
    }
    let mut packs: Vec<(String, Vec<RuleId>)> = by_pack.into_iter().collect();
    packs.sort_by(|(a, _), (b, _)| {
        b.matches('/')
            .count()
            .cmp(&a.matches('/').count())
            .then(a.cmp(b))
    });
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
                'p' => DecidedEntry {
                    entry: Entry::Project(id),
                    personal_too: false,
                },
                'e' => DecidedEntry {
                    entry: Entry::Personal(id),
                    personal_too: true,
                },
                _ => DecidedEntry {
                    entry: Entry::Off(id, reason.clone().unwrap_or_default()),
                    personal_too: false,
                },
            }
        })
        .collect()
}

/// Asks to accept a proposal; `None`: not asked (no terminal, no `--yes`).
fn propose(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    yes_accepts: bool,
    question: &str,
) -> Option<bool> {
    if flags.dry_run {
        return Some(false);
    }
    if yes_accepts && flags.yes {
        return Some(true);
    }
    match ctx.prompt.terminal() {
        Terminal::Attended => Some(ctx.prompt.ask(&Question::YesNo(question)) == Reply::Yes),
        Terminal::Absent => None,
    }
}

/// The reason a declined setup is turned off with (05.77).
fn declined_reason(ctx: &Context<'_>) -> String {
    match ctx.prompt.ask(&Question::Line(
        "Why decline it? (empty: declined at forge apply)",
    )) {
        Reply::Text(t) if !t.trim().is_empty() => t.trim().to_owned(),
        _ => DECLINED.to_owned(),
    }
}

fn command_line(c: &Command) -> String {
    match c {
        Command::AddPackages { unit, packages } => {
            let names: Vec<String> = packages
                .iter()
                .map(|p| format!("{}{}", p.name, p.version))
                .collect();
            let at = if unit.is_empty() {
                String::new()
            } else {
                format!(" (in {unit})")
            };
            format!("add development packages {}{at}", names.join(" "))
        }
        other => format!("{other:?}"),
    }
}

/// One round: the change set's proposals, consent, the write, the setups, provisioning, the notes.
fn round(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: Analysis<'_, '_, '_>,
    first: bool,
    totals: &mut Totals,
) -> Result<Round, AppError> {
    let cs: &ChangeSet = &a.prepared.changes;
    if flags.dry_run {
        // 10.58: what `forge diff` prints.
        ctx.out.print(&diff_text(cs))?;
        return Ok(Round::Ended {
            exit: Exit::Done,
            declined: Vec::new(),
        });
    }
    let mut declined = Vec::new();
    // A confirmation was needed without a terminal (11.31): the round ends with 1.
    let mut unanswered = false;
    // The change set's own proposals: the commit check and include setups.
    let mut keep: BTreeMap<Proposal, bool> = BTreeMap::new();
    for c in cs.changes() {
        let Consent::Proposal(p) = &c.consent else {
            continue;
        };
        if keep.contains_key(p) {
            continue;
        }
        let accepted = match p {
            Proposal::GitHook => {
                flags.pre_commit
                    || propose(
                        ctx,
                        flags,
                        true,
                        "Check commits with claude-forge check --changed (git's pre-commit hook)?",
                    )
                    .unwrap_or(false)
            }
            Proposal::Block => {
                flags.pre_commit
                    || propose(
                        ctx,
                        flags,
                        false,
                        &format!(
                            "Check commits with claude-forge check --changed in {}?",
                            c.path
                        ),
                    )
                    .unwrap_or(false)
            }
            Proposal::Include(setup) | Proposal::Setup(setup) => {
                match propose(
                    ctx,
                    flags,
                    true,
                    &format!("Add forge's include to {}?", c.path),
                ) {
                    Some(true) => true,
                    Some(false) => {
                        declined.push(off(setup, declined_reason(ctx)));
                        false
                    }
                    None => {
                        unanswered = true;
                        ctx.out.tell(&format!(
                            "the project's {setup} setup is incomplete; re-run with --yes to add forge's include to {}",
                            c.path
                        ));
                        false
                    }
                }
            }
        };
        keep.insert(p.clone(), accepted);
    }
    let cs = cs.clone().retain(|c| match &c.consent {
        Consent::Proposal(p) => keep.get(p).copied().unwrap_or(false),
        _ => true,
    });
    if first && cs.is_up_to_date() && a.setups.is_empty() {
        say_drift(ctx, &cs);
        provision(ctx, &a);
        print_notes(ctx, &a, true);
        if unanswered {
            return Ok(Round::Ended {
                exit: Exit::No,
                declined,
            });
        }
        ctx.out.tell("up to date");
        return Ok(Round::Ended {
            exit: Exit::Done,
            declined,
        });
    }
    // A record-only change (its version keys, 12.40) is written too.
    if !cs.is_up_to_date() {
        if let Some(exit) = confirm(ctx, &cs, flags.yes, "Write forge's entries to")? {
            return Ok(Round::Ended { exit, declined });
        }
        match write_changes(ctx, &a.loaded.bases, &cs, flags.force)? {
            Outcome::Written(w) => totals.written += w.changes,
            Outcome::Ended(exit) => return Ok(Round::Ended { exit, declined }),
        }
    }
    say_drift(ctx, &cs);
    for line in notice_lines(&cs) {
        ctx.out.tell(&line);
    }
    totals.to_commit.extend(
        cs.changes()
            .iter()
            .filter(|c| c.audience == Audience::Shared)
            .map(|c| c.path.to_string()),
    );
    // Setups (05.66–05.80): project level only, proposed in the round that wrote Forge's files; an accepted one
    // plans again (05.80).
    let mut accepted_any = false;
    // A setup proposed on the files as they were before this round's write (a config the include just created) is
    // proposed again from the new state.
    let stale = a.setups.iter().any(|p| {
        p.changes
            .iter()
            .any(|c| std::fs::read_to_string(a.loaded.bases.abs(&c.path)).ok() != c.before)
    });
    if stale && !cs.is_up_to_date() {
        return Ok(Round::Again { declined });
    }
    if flags.target != Target::User {
        for p in &a.setups {
            let mut shown = String::new();
            for c in &p.changes {
                shown.push_str(&crate::report::unified::unified(
                    &c.path.to_string(),
                    c.before.as_deref(),
                    match &c.after {
                        forge_apply::After::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    },
                ));
            }
            for cmd in &p.commands {
                shown.push_str(&format!("$ {}\n", command_line(cmd)));
            }
            let question = format!("{}?", p.question());
            if !flags.yes && ctx.prompt.terminal() == Terminal::Attended {
                ctx.out.print(&shown)?;
            }
            match propose(ctx, flags, true, &question) {
                Some(true) => match accept(p, &a.loaded.bases, a.runner) {
                    Ok(files) => {
                        accepted_any = true;
                        totals
                            .to_commit
                            .extend(files.iter().map(ToString::to_string));
                    }
                    Err(f) => ctx.out.tell(f.to_string().trim_start_matches("forge: ")),
                },
                Some(false) => declined.push(off(&p.setup, declined_reason(ctx))),
                None => ctx.out.tell(&format!(
                    "the project's {} setup is incomplete; re-run with --yes to {}",
                    p.title,
                    p.what.join(", ")
                )),
            }
        }
    }
    let exit = if unanswered {
        Exit::No
    } else {
        Exit::no_when(cs.leaves_blocks())
    };
    if accepted_any && exit == Exit::Done {
        return Ok(Round::Again { declined });
    }
    provision(ctx, &a);
    print_notes(ctx, &a, true);
    Ok(Round::Ended { exit, declined })
}

/// The drift a write leaves (entries the person overrode, blocks without markers): said, never written (10.11,
/// 10.49).
fn say_drift(ctx: &Context<'_>, cs: &ChangeSet) {
    for d in cs.drift() {
        ctx.out.tell(&d.to_string());
    }
}

fn off(setup: &SetupId, reason: String) -> DecidedEntry {
    DecidedEntry {
        entry: Entry::Off(setup.to_string(), reason),
        personal_too: false,
    }
}

/// 06.98, 06.99: installs the pins of every tool an active rule calls.
fn provision(ctx: &Context<'_>, a: &Analysis<'_, '_, '_>) {
    if ctx.world.env.downloads() == Downloads::Off {
        ctx.out.note(&Note::new(
            NoteKind::Machine,
            "Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)",
        ));
        return;
    }
    let tools: Vec<_> = a
        .plan
        .rules()
        .filter(|r| r.placement.at().is_some())
        .flat_map(|r| r.rule.enforce.iter().flat_map(enforcement_tools))
        .collect();
    let report = a.resolver.provisioner().ensure_all(tools);
    if let Some(line) = report.installed_line() {
        ctx.out.tell(line.trim_start_matches("forge: "));
    }
    for (tool, e) in &report.failures {
        ctx.out
            .note(&Note::new(NoteKind::Machine, format!("{tool}: {e}")));
    }
}

/// The notes of this apply: those hooks recorded (taken, 11.9), the desired state's warnings, the setups'.
fn print_notes(ctx: &Context<'_>, a: &Analysis<'_, '_, '_>, take: bool) {
    if take {
        for n in ctx.notes.take(&a.loaded.repo) {
            ctx.out.note(&n);
        }
    }
    for w in a
        .prepared
        .built
        .warnings
        .iter()
        .chain(&a.setup_notes)
        .chain(&a.tools.refused)
    {
        ctx.out.note(&Note::new(NoteKind::Config, w.clone()));
    }
    for n in crate::pipeline::os_notes(a.plan) {
        ctx.out.note(&n);
    }
}
