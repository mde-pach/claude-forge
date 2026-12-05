//! The setup `forge apply` offers a project (§3.5), as the active packs' offers
//! (`<pack>/offers/<name>.yaml`, [`forge_packs::offer`]) and the project's own
//! (`.forge/offers/`), less those `forge.yaml` disables. This is only the engine: it judges
//! each offer's conditions, makes its steps' edits (generic forms: [`edits`]; a pack's offer
//! actions, pytest's settings and the JavaScript test runners' configs, by their declared names:
//! [`forge_extensions::offer`]), shows them as a diff, asks once (`--yes` accepts), then writes the edits and runs the commands in
//! order, a failed command stopping the offer there. Declined, or without a terminal and
//! without `--yes`, a setup offer is left for `forge status` to report ([`pending`]). The setup
//! is the person's: the agent is never sent to add it (a change is held only to what it broke,
//! §10.5); once there, the project's own tools enforce it and the rules keep the agent from
//! turning it off.

use forge_helpers::edits;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::IsTerminal;
use std::path::Path;

use forge_detect::facts::ProjectFacts;
use forge_extensions::offer::{Redo, Service, and};
use forge_packs::model::Level;
use forge_packs::offer::{self as def, OfferStage, OfferStep, OfferWhen};

use super::io::{Error, confirm, show_diff, write_text};
use super::{Ctx, Flags};

/// What one offer does, in order; a command that fails stops it there.
pub enum Step {
    /// A file written: `added` says what for the person (none: the file is created).
    Write {
        file: String,
        before: Option<String>,
        after: String,
        added: Option<String>,
        /// What it says once written, in place of `added`'s text.
        done: Option<String>,
        /// The edit made on the file as it is when it runs, when it is no longer `before` (an
        /// earlier step's command or an earlier offer changed it): its text, None: nothing to
        /// write. Without one, a changed file is left as it is.
        redo: Option<Redo>,
    },
    /// A command run in the project; it says what it did, that there was nothing to do, or why
    /// it failed.
    Run(Box<dyn Fn(&Path) -> Ran>),
}

pub enum Ran {
    Done(String),
    Nothing,
    Failed(String),
}

/// An offer made here: its texts rendered, its steps ready.
pub struct Offer {
    /// Whose setup (`uv`, `npm`, `pytest`, `test runner`).
    pub name: String,
    /// What it does, as the question and `forge status` say it.
    pub what: String,
    /// Why, in the question: what fails loudly once it is there.
    pub why: Option<String>,
    pub steps: Vec<Step>,
    texts: def::OfferTexts,
    /// Placeholders of its texts (`{from}`).
    vars: BTreeMap<&'static str, String>,
}

/// What one step contributes: the `what` texts (each with the files its `{files}` names),
/// reasons and steps.
#[derive(Default)]
struct Part {
    pub what: Vec<(String, Vec<String>)>,
    pub why: Vec<String>,
    pub steps: Vec<Step>,
    pub vars: BTreeMap<&'static str, String>,
}

impl Part {
    fn edits(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::Write { .. }))
    }
}

/// The setup offers for this project, in the order apply asks them.
pub fn offers(ctx: &Ctx) -> Vec<Offer> {
    offers_of(ctx, OfferStage::Setup)
}

fn offers_of(ctx: &Ctx, stage: OfferStage) -> Vec<Offer> {
    let env = Env::new(ctx);
    selected(ctx, stage)
        .into_iter()
        .filter_map(|o| build(&env, o))
        .collect()
}

/// The offers of the stage the active packs have, less those forge.yaml does not enforce for
/// the project: an offer changes the project's files, so it is never one person's.
fn selected(ctx: &Ctx, stage: OfferStage) -> Vec<&def::Offer> {
    use forge_packs::model::Decided;
    if ctx.level != Level::Project {
        return Vec::new();
    }
    let active: Vec<&str> = ctx.plan.packs.iter().map(|p| p.id.as_str()).collect();
    ctx.set
        .select_offers(&active, ctx.level)
        .into_iter()
        .filter(|o| {
            o.stage == stage
                && ctx.config.as_ref().is_none_or(|c| {
                    matches!(c.decided(&o.id), Decided::Project | Decided::Undecided)
                })
        })
        .collect()
}

/// What the accepted offers did: whether one was made, and the project's files they changed.
#[derive(Debug, Default)]
pub struct Made {
    pub any: bool,
    pub files: Vec<String>,
}

/// Asks the offers of the stage in order, each made from the repository as the earlier ones
/// left it (an earlier offer edits the same manifest, adds the dependency a later one checks).
fn ask_each(ctx: &Ctx, flags: &Flags, stage: OfferStage) -> Result<Made, Error> {
    let mut made = Made::default();
    for o in selected(ctx, stage) {
        if let Some(o) = build(&Env::new(ctx), o)
            && let Some(files) = make(ctx, flags, o)?
        {
            made.any = true;
            for f in files {
                if !made.files.contains(&f) {
                    made.files.push(f);
                }
            }
        }
    }
    Ok(made)
}

/// The tool whose config `file` an active offer writes (a `tool_config` step), for `forge init`.
pub fn tool_config_of(ctx: &Ctx, file: &str) -> Option<String> {
    let active: Vec<&str> = ctx.plan.packs.iter().map(|p| p.id.as_str()).collect();
    ctx.set
        .select_offers(&active, ctx.level)
        .into_iter()
        .flat_map(|o| &o.steps)
        .filter_map(|s| s.tool_config.as_ref())
        .find(|t| t.file == file)
        .map(|t| t.tool.clone())
}

/// What `forge status` reports: each setup offer still open, `<name>: <what>`.
pub fn pending(ctx: &Ctx) -> Vec<String> {
    offers(ctx)
        .into_iter()
        .map(|o| format!("{}: {}", o.name, o.what))
        .collect()
}

/// Asks each setup offer and makes the accepted ones.
pub fn ask(ctx: &Ctx, flags: &Flags) -> Result<Made, Error> {
    ask_each(ctx, flags, OfferStage::Setup)
}

/// Asks the offers whose files change the plan (`stage: plan`), before it is written.
pub fn ask_plan(ctx: &Ctx, flags: &Flags) -> Result<Made, Error> {
    if flags.dry_run {
        return Ok(Made::default());
    }
    ask_each(ctx, flags, OfferStage::Plan)
}

/// `{name}` placeholders replaced.
fn render(t: &str, vars: &BTreeMap<&'static str, String>) -> String {
    forge_core::template::fill(
        t,
        &|n| vars.get(n).cloned(),
        forge_core::template::Unknown::Keep,
    )
}

/// The project's files it changed when it made any step (its writes, and the manifests and
/// locks its commands changed), else None.
fn make(ctx: &Ctx, flags: &Flags, o: Offer) -> Result<Option<Vec<String>>, Error> {
    let mut vars = o.vars.clone();
    vars.insert("name", o.name.clone());
    vars.insert("what", o.what.clone());
    vars.insert("why", o.why.clone().unwrap_or_default());
    if !flags.yes && !std::io::stdin().is_terminal() {
        let t = o
            .texts
            .incomplete
            .as_deref()
            .unwrap_or("the project's {name} setup is incomplete; re-run with --yes to {what}");
        println!("forge: {}", render(t, &vars));
        return Ok(None);
    }
    for s in &o.steps {
        if let Step::Write {
            file,
            before,
            after,
            ..
        } = s
        {
            show_diff(before.as_deref(), Some(after), file);
        }
    }
    let question = match (&o.texts.ask, &o.why) {
        (Some(t), _) => render(t, &vars),
        (None, Some(w)) => format!("{} ({w})?", o.what),
        (None, None) => format!("{}?", o.what),
    };
    if !confirm(&question, flags.yes)? {
        return Ok(None);
    }
    // what its commands may change, as it was: a failed command leaves none of the offer
    let kept = keep_files(&ctx.base, &o);
    let mut done = Vec::new();
    let mut written: Vec<String> = Vec::new();
    for s in &o.steps {
        match s {
            Step::Write {
                file,
                before,
                after,
                added,
                done: said,
                redo,
            } => {
                let path = ctx.base.join(file);
                let now = std::fs::read_to_string(&path).ok();
                // the file as planned, else the edit made again on it as it is now
                let text = if now == *before {
                    Some(after.clone())
                } else {
                    redo.as_ref().and_then(|r| (r.0)(now.as_deref()))
                };
                let Some(text) = text else { continue };
                write_text(&path, &text, false)?;
                written.push(file.clone());
                done.push(match (said, added) {
                    (Some(d), _) => render(d, &vars),
                    (None, None) => format!("{file} created"),
                    (None, Some(a)) => format!("{file}: added {a}"),
                });
            }
            Step::Run(run) => match run(&ctx.base) {
                Ran::Done(d) => done.push(d),
                Ran::Nothing => {}
                Ran::Failed(why) => {
                    put_back(&ctx.base, &kept);
                    println!("forge: {why}");
                    done.clear();
                    written.clear();
                    break;
                }
            },
        }
    }
    // as the project's formatters would write them
    written.dedup();
    super::apply::format_written(ctx, &written);
    if !done.is_empty() {
        vars.insert("done", done.join(", "));
        let t = o
            .texts
            .done
            .as_deref()
            .unwrap_or("{done}; commit them with Forge's files");
        println!("forge: {}", render(t, &vars));
    }
    if done.is_empty() {
        return Ok(None);
    }
    // the files its commands changed: those it kept a copy of that differ now
    for (f, was) in &kept {
        if std::fs::read(ctx.base.join(f)).ok() != *was && !written.contains(f) {
            written.push(f.clone());
        }
    }
    Ok(Some(written))
}

/// The files an offer's commands may change, with their content now (None: absent): the
/// manifests the ecosystem data's dependency sources name and the locks and manifests of the
/// builtin data `lock`, at the project's root (a name with wildcards, the root's files it
/// matches), and the files the offer's own steps write. Only an offer with a command has any.
fn keep_files(base: &Path, o: &Offer) -> Vec<(String, Option<Vec<u8>>)> {
    if !o.steps.iter().any(|s| matches!(s, Step::Run(_))) {
        return Vec::new();
    }
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut globs: Vec<String> = Vec::new();
    let mut add = |n: &str| {
        if n.contains('/') {
            return;
        }
        if n.contains(['*', '?', '[', '{']) {
            globs.push(n.to_string());
        } else {
            names.insert(n.to_string());
        }
    };
    for d in &forge_packs::ecosystem::builtin().dependencies {
        for f in d.files.as_slice() {
            add(f);
        }
    }
    let locks: BTreeMap<String, serde_json::Value> =
        forge_packs::builtin_data::read("lock", Some(base)).unwrap_or_default();
    for l in locks.values() {
        for f in l["files"].as_array().into_iter().flatten() {
            add(f.as_str().unwrap_or_default());
        }
        for k in ["default", "manifest"] {
            add(l[k].as_str().unwrap_or_default());
        }
    }
    if !globs.is_empty() {
        for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if globs.iter().any(|g| forge_packs::glob::glob_match(g, &n)) {
                names.insert(n);
            }
        }
    }
    for s in &o.steps {
        if let Step::Write { file, .. } = s {
            names.insert(file.clone());
        }
    }
    names.remove("");
    names
        .into_iter()
        .map(|f| {
            let now = std::fs::read(base.join(&f)).ok();
            (f, now)
        })
        .collect()
}

/// The kept files put back as they were: rewritten, or removed when they were absent.
fn put_back(base: &Path, kept: &[(String, Option<Vec<u8>>)]) {
    for (f, before) in kept {
        let p = base.join(f);
        let now = std::fs::read(&p).ok();
        if now == *before {
            continue;
        }
        let _ = match before {
            Some(b) => std::fs::write(&p, b),
            None => std::fs::remove_file(&p),
        };
    }
}

/// The repository as the offers read it, each part read once.
struct Env<'a> {
    pub ctx: &'a Ctx,
    facts: OnceCell<Option<ProjectFacts>>,
    files: OnceCell<Vec<String>>,
    services: OnceCell<Vec<Service>>,
}

impl<'a> Env<'a> {
    fn new(ctx: &'a Ctx) -> Env<'a> {
        Env {
            ctx,
            facts: OnceCell::new(),
            files: OnceCell::new(),
            services: OnceCell::new(),
        }
    }

    pub fn base(&self) -> &Path {
        &self.ctx.base
    }

    pub fn read(&self, f: &str) -> Option<String> {
        std::fs::read_to_string(self.ctx.base.join(f)).ok()
    }

    pub fn rule_active(&self, id: &str) -> bool {
        self.ctx.plan.active.iter().any(|st| st.rule.id == id)
    }

    pub fn pack_active(&self, id: &str) -> bool {
        self.ctx.plan.packs.iter().any(|p| p.id == id)
    }

    fn files(&self) -> &[String] {
        self.files
            .get_or_init(|| forge_detect::list_repo_files(&self.ctx.base))
    }

    fn facts(&self) -> Option<&ProjectFacts> {
        self.facts
            .get_or_init(|| {
                forge_detect::facts::read_project_facts(&self.ctx.base, self.files()).ok()
            })
            .as_ref()
    }

    /// The dependencies the root declares in an ecosystem: name → version.
    pub fn declared(&self, eco: &str) -> forge_detect::deps::Deps {
        self.facts()
            .map(|f| f.root.deps(eco).clone())
            .unwrap_or_default()
    }

    /// The services the code depends on: the packs' offer code of kind `services`'s.
    pub fn services(&self) -> &[Service] {
        self.services.get_or_init(|| {
            forge_extensions::offer::services(&self.ctx.base, self.ctx.config.as_ref())
        })
    }

    /// The repository's files of a role, as the active rules see it.
    pub fn role_files(&self, role: &str) -> Vec<String> {
        use forge_packs::glob::glob_to_regex;
        let Some(globs) = self.ctx.plan.role_globs.get(role) else {
            return Vec::new();
        };
        let (exc, inc): (Vec<_>, Vec<_>) = globs.iter().partition(|g| g.starts_with('!'));
        let inc: Vec<_> = inc.iter().map(|g| glob_to_regex(g)).collect();
        let exc: Vec<_> = exc.iter().map(|g| glob_to_regex(&g[1..])).collect();
        self.files()
            .iter()
            .filter(|f| {
                inc.iter().any(|re| re.is_match(f).unwrap_or(false))
                    && !exc.iter().any(|re| re.is_match(f).unwrap_or(false))
            })
            .cloned()
            .collect()
    }

    /// The command of the first active pack of `with`.
    pub fn command(&self, with: &indexmap::IndexMap<String, Vec<String>>) -> Option<Vec<String>> {
        with.iter()
            .find(|(pack, _)| self.pack_active(pack))
            .map(|(_, argv)| argv.clone())
    }

    /// Whether every condition holds; `made`: the earlier steps that make an edit.
    fn holds(&self, w: Option<&OfferWhen>, made: &[&str]) -> bool {
        let Some(w) = w else { return true };
        let base = &self.ctx.base;
        (w.rules.is_empty() || w.rules.iter().any(|r| self.rule_active(r)))
            && (w.packs.is_empty() || w.packs.iter().any(|p| self.pack_active(p)))
            && w.exists.iter().all(|f| base.join(f).is_file())
            && (w.exists_any.is_empty() || w.exists_any.iter().any(|f| base.join(f).is_file()))
            && !w.absent.iter().any(|f| base.join(f).exists())
            && w.after.iter().all(|a| made.contains(&a.as_str()))
            && (w.roles.is_empty() || w.roles.iter().any(|r| !self.role_files(r).is_empty()))
            && (!w.services || !self.services().is_empty())
            && w.unconfigured.as_ref().is_none_or(|tool| {
                forge_check::adapters::Adapters::of(base)
                    .get(tool)
                    .is_some_and(|a| !forge_detect::place::configures(&a, base, base))
            })
            && (w.facts.is_empty()
                || self
                    .facts()
                    .is_some_and(|f| forge_packs::model::facts_hold(&w.facts, |n| f.root.fact(n))))
            && w.lacks.iter().all(|d| {
                let name = forge_ecosystems::names_of(d.ecosystem.as_str()).normalise(&d.name);
                !self.declared(d.ecosystem.as_str()).contains_key(&name)
            })
            && w.pins.as_ref().is_none_or(|p| self.pins(p))
    }

    /// Whether the root's manifest pins the package manager in the range.
    fn pins(&self, p: &def::Pins) -> bool {
        use forge_packs::ecosystem::{At, Cond};
        let Ok(data) = forge_packs::ecosystem::of(&self.ctx.base) else {
            return false;
        };
        let own = self
            .facts()
            .map(|f| f.root.files.clone())
            .unwrap_or_default();
        let base = &self.ctx.base;
        let dir = forge_detect::signals::DirCtx::new(&data, base, base, &own);
        let cond = Cond {
            pin: Some(p.name.clone()),
            version: p.version.clone(),
            ..Cond::default()
        };
        dir.holds(&cond, &[At::Root])
    }
}

/// The repository as a pack's offer action reads it, for one offer (its templates).
struct ActionEnv<'a, 'e> {
    env: &'e Env<'a>,
    offer: &'e def::Offer,
}

impl forge_extensions::offer::Env for ActionEnv<'_, '_> {
    fn base(&self) -> &Path {
        self.env.base()
    }
    fn read(&self, file: &str) -> Option<String> {
        self.env.read(file)
    }
    fn rule_active(&self, id: &str) -> bool {
        self.env.rule_active(id)
    }
    fn declared(&self, ecosystem: &str) -> forge_detect::deps::Deps {
        self.env.declared(ecosystem)
    }
    fn services(&self) -> &[Service] {
        self.env.services()
    }
    fn command(&self, with: &indexmap::IndexMap<String, Vec<String>>) -> Option<Vec<String>> {
        self.env.command(with)
    }
    fn template(&self, name: &str) -> Option<Vec<u8>> {
        forge_packs::offer_file(self.offer, self.env.base(), name)
    }
}

/// A pack's offer action's part as a step's: its edits, its commands run as `add`'s.
fn action_part(p: forge_extensions::offer::Part) -> Part {
    use forge_extensions::offer::Edit;
    let steps = p
        .edits
        .into_iter()
        .map(|e| match e {
            Edit::Write {
                file,
                before,
                after,
                added,
                redo,
            } => Step::Write {
                file,
                before,
                after,
                added,
                done: None,
                redo,
            },
            Edit::Add {
                command,
                packages,
                failed,
            } => add_step(&command, &packages, failed),
        })
        .collect();
    Part {
        what: p.what.into_iter().map(|w| (w, Vec::new())).collect(),
        why: p.why,
        steps,
        vars: BTreeMap::new(),
    }
}

/// The offer `o` makes here, when its conditions hold and one of its steps has something to do.
fn build(env: &Env, o: &def::Offer) -> Option<Offer> {
    if !env.holds(o.when.as_ref(), &[]) {
        return None;
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut made: Vec<&str> = Vec::new();
    for s in &o.steps {
        if !env.holds(s.when.as_ref(), &made) {
            continue;
        }
        let Some(part) = step(env, o, s) else {
            continue;
        };
        if part.edits()
            && let Some(id) = &s.id
        {
            made.push(id);
        }
        parts.push(part);
    }
    if parts.iter().all(|p| p.steps.is_empty()) {
        return None;
    }
    // each `what` once, in order, `{files}` naming the files of every step that has it
    let mut whats: Vec<(String, Vec<String>)> = Vec::new();
    let mut whys: Vec<String> = Vec::new();
    let mut vars = BTreeMap::new();
    let mut steps = Vec::new();
    for p in parts {
        for (w, files) in p.what {
            match whats.iter_mut().find(|(t, _)| *t == w) {
                Some((_, fs)) => fs.extend(files),
                None => whats.push((w, files)),
            }
        }
        for w in p.why {
            if !whys.contains(&w) {
                whys.push(w);
            }
        }
        vars.extend(p.vars);
        steps.extend(p.steps);
    }
    if env.services().iter().next().is_some() {
        let names: Vec<String> = env.services().iter().map(|s| s.name.clone()).collect();
        vars.insert("services", and(&names));
    }
    let what: Vec<String> = whats
        .into_iter()
        .map(|(t, files)| render(&t.replace("{files}", &and(&files)), &vars))
        .collect();
    // the offer's reason: its template with the steps' (one without `{why}` stands alone)
    let why = match &o.why {
        Some(t) if !whys.is_empty() || !t.contains("{why}") => {
            Some(render(&t.replace("{why}", &and(&whys)), &vars))
        }
        None if !whys.is_empty() => Some(render(&and(&whys), &vars)),
        _ => None,
    };
    Some(Offer {
        name: o.name.clone(),
        what: and(&what),
        why,
        steps,
        texts: o.texts.clone().unwrap_or_default(),
        vars,
    })
}

/// A file write as one step's part: its `what` (`what_created` for a file it creates) and why;
/// `redo`: the edit made again on the file as it is when it runs.
fn write_part(
    s: &OfferStep,
    file: &str,
    before: Option<String>,
    after: String,
    redo: Option<Redo>,
) -> Part {
    let created = before.is_none();
    let what = match (&s.what_created, created) {
        (Some(w), true) => Some(w),
        _ => s.what.as_ref(),
    };
    let added = if created && s.what_created.is_some() {
        None
    } else {
        s.added.clone()
    };
    Part {
        what: what
            .map(|w| (w.clone(), vec![file.to_string()]))
            .into_iter()
            .collect(),
        why: s.why.iter().cloned().collect(),
        steps: vec![Step::Write {
            file: file.to_string(),
            before,
            after,
            added,
            done: s.done.clone(),
            redo,
        }],
        vars: BTreeMap::new(),
    }
}

/// A command's part: its `what` and why, and the step.
fn run_part(s: &OfferStep, run: Box<dyn Fn(&Path) -> Ran>) -> Part {
    Part {
        what: s.what.iter().map(|w| (w.clone(), Vec::new())).collect(),
        why: s.why.iter().cloned().collect(),
        steps: vec![Step::Run(run)],
        vars: BTreeMap::new(),
    }
}

/// The part one step contributes, when it has something to do.
fn step(env: &Env, o: &def::Offer, s: &OfferStep) -> Option<Part> {
    let base = env.base();
    if let Some(t) = &s.toml {
        let before = env.read(&t.file);
        if before.is_none() && base.join(&t.file).exists() {
            return None;
        }
        let after = edits::toml_keys(before.as_deref().unwrap_or(""), &t.table, &t.keys)?;
        let t2 = t.clone();
        let redo = Redo::new(move |now| edits::toml_keys(now.unwrap_or(""), &t2.table, &t2.keys));
        return Some(write_part(s, &t.file, before, after, Some(redo)));
    }
    if let Some(j) = &s.json {
        let before = env.read(&j.file)?;
        let after = edits::json_key(&before, &j.key, &j.value, &j.unless)?;
        let j2 = j.clone();
        let redo = Redo::new(move |now| edits::json_key(now?, &j2.key, &j2.value, &j2.unless));
        return Some(write_part(s, &j.file, Some(before), after, Some(redo)));
    }
    if let Some(l) = &s.lines {
        return lines_part(env, s, l);
    }
    if let Some(y) = &s.yaml_items {
        let before = env.read(&y.file)?;
        let after = edits::yaml_items(&before, &y.list, &y.key, &y.block)?;
        let y2 = y.clone();
        let redo = Redo::new(move |now| edits::yaml_items(now?, &y2.list, &y2.key, &y2.block));
        return Some(write_part(s, &y.file, Some(before), after, Some(redo)));
    }
    if let Some(t) = &s.template {
        if base.join(&t.file).exists() {
            return None;
        }
        let text = forge_packs::offer_file(o, base, &t.from)?;
        return Some(write_part(
            s,
            &t.file,
            None,
            String::from_utf8_lossy(&text).into_owned(),
            None,
        ));
    }
    if let Some(t) = &s.tool_config {
        let (pack, text) = super::apply::tool_config_file(env.ctx, &t.tool, &t.file)?;
        let mut part = write_part(s, &t.file, None, text, None);
        part.vars.insert("from", pack);
        return Some(part);
    }
    if let Some(argv) = &s.run {
        let argv = argv.clone();
        let done = s.done.clone();
        let failed = s.failed.clone();
        return Some(run_part(
            s,
            Box::new(move |dir| match command(&argv, dir) {
                Ok(()) => done.clone().map_or(Ran::Nothing, Ran::Done),
                Err(e) => Ran::Failed(with_failed(e, failed.as_deref())),
            }),
        ));
    }
    if let Some(t) = &s.tool {
        return Some(run_part(s, tool_run(t, s)));
    }
    if let Some(f) = &s.delete {
        let f = f.clone();
        let done = s.done.clone().unwrap_or_else(|| format!("{f} deleted"));
        return Some(run_part(
            s,
            Box::new(move |dir| {
                let p = dir.join(&f);
                if !p.exists() {
                    return Ran::Nothing;
                }
                match std::fs::remove_file(&p) {
                    Ok(()) => Ran::Done(done.clone()),
                    Err(_) => Ran::Failed(format!("{f} could not be deleted; delete it yourself")),
                }
            }),
        ));
    }
    if let Some(a) = &s.add {
        let cmd = env.command(&a.with)?;
        let specs = packages(env, a);
        return Some(add_part(s, &cmd, &specs, s.failed.as_deref()));
    }
    let (name, value) = s.action.first()?;
    let act = forge_extensions::offer::action(name)?;
    match act(&ActionEnv { env, offer: o }, s, value) {
        Ok(part) => part.map(action_part),
        Err(e) => {
            eprintln!("forge: offer {}: {name}: {e}", o.id);
            None
        }
    }
}

/// `lines`, on its file or on each file of a role's.
fn lines_part(env: &Env, s: &OfferStep, l: &def::Lines) -> Option<Part> {
    let base = env.base();
    let targets: BTreeSet<String> = match (&l.file, &l.per) {
        (Some(f), _) => [f.clone()].into(),
        (None, Some(per)) => env
            .role_files(&per.role)
            .into_iter()
            .map(|path| {
                let dir = path
                    .rsplit_once('/')
                    .map_or(String::new(), |(d, _)| format!("{d}/"));
                per.first
                    .iter()
                    .map(|t| t.replace("{path}", &path).replace("{dir}", &dir))
                    .find(|c| base.join(c).is_file())
                    .unwrap_or_else(|| per.otherwise.clone())
            })
            .collect(),
        (None, None) => return None,
    };
    let mut parts: Vec<Part> = Vec::new();
    for file in targets {
        let before = env.read(&file);
        if before.is_none() && base.join(&file).exists() {
            continue;
        }
        let Some(after) = edits::lines(before.as_deref(), l) else {
            continue;
        };
        let l2 = l.clone();
        let redo = Redo::new(move |now| edits::lines(now, &l2));
        parts.push(write_part(s, &file, before, after, Some(redo)));
    }
    if parts.is_empty() {
        return None;
    }
    // one file it creates is said so; several files, as one edit
    let created_one = parts.len() == 1
        && parts[0]
            .steps
            .iter()
            .any(|st| matches!(st, Step::Write { before: None, .. }));
    let mut out = Part::default();
    let files: Vec<String> = parts
        .iter()
        .flat_map(|p| p.what.iter().flat_map(|(_, f)| f.clone()))
        .collect();
    let what = if created_one {
        s.what_created.as_ref().or(s.what.as_ref())
    } else {
        s.what.as_ref()
    };
    out.what = what.map(|w| (w.clone(), files)).into_iter().collect();
    out.why = s.why.iter().cloned().collect();
    out.steps = parts.into_iter().flat_map(|p| p.steps).collect();
    Some(out)
}

/// The packages an `add` gives its command: each package, with the Compose dependency
/// services' Testcontainers modules as extras of the first, or as packages of their own.
fn packages(env: &Env, a: &def::AddDeps) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = a
        .packages
        .iter()
        .map(|p| (p.name().to_string(), p.spec().to_string()))
        .collect();
    let Some(m) = &a.services else { return out };
    let kinds: BTreeSet<&str> = env
        .services()
        .iter()
        .filter_map(|s| s.kind.as_deref())
        .collect();
    let modules: Vec<String> = kinds
        .iter()
        .filter(|k| !m.skip.iter().any(|s| s == *k))
        .map(|k| m.rename.get(*k).cloned().unwrap_or_else(|| k.to_string()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if let Some(t) = &m.extras
        && !modules.is_empty()
        && let Some(first) = out.first_mut()
    {
        let with = t
            .replace("{package}", &first.0)
            .replace("{modules}", &modules.join(","));
        *first = (with.clone(), with);
    }
    if let Some(t) = &m.package {
        // in the services' order, as Testcontainers names its packages
        for k in kinds.iter().filter(|k| !m.skip.iter().any(|s| s == *k)) {
            let module = m.rename.get(*k).cloned().unwrap_or_else(|| k.to_string());
            let p = t.replace("{module}", &module);
            out.push((p.clone(), p));
        }
    }
    out
}

/// Dependencies added with the package manager's command: `add <names> with `<command>``,
/// done `<names> added`.
fn add_part(
    s: &OfferStep,
    cmd: &[String],
    packages: &[(String, String)],
    failed: Option<&str>,
) -> Part {
    let names: Vec<String> = packages.iter().map(|(n, _)| n.clone()).collect();
    Part {
        what: vec![(forge_extensions::offer::add_what(&names, cmd), Vec::new())],
        why: s.why.iter().cloned().collect(),
        steps: vec![add_step(cmd, packages, failed.map(str::to_owned))],
        vars: BTreeMap::new(),
    }
}

/// The command adding the packages; done `<names> added`.
fn add_step(cmd: &[String], packages: &[(String, String)], failed: Option<String>) -> Step {
    let names: Vec<String> = packages.iter().map(|(n, _)| n.clone()).collect();
    let mut argv = cmd.to_vec();
    argv.extend(packages.iter().map(|(_, spec)| spec.clone()));
    let done = format!("{} added", and(&names));
    Step::Run(Box::new(move |dir| match command(&argv, dir) {
        Ok(()) => Ran::Done(done.clone()),
        Err(e) => Ran::Failed(with_failed(e, failed.as_deref())),
    }))
}

fn with_failed(e: String, failed: Option<&str>) -> String {
    match failed {
        Some(f) => format!("{e}; {f}"),
        None => e,
    }
}

/// A command run in the project; on failure, the lines of its error output that say error
/// (else its last line).
fn command(argv: &[String], dir: &Path) -> Result<(), String> {
    let shown = argv.join(" ");
    match std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
    {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let mut err = String::from_utf8_lossy(&o.stderr).into_owned();
            if err.trim().is_empty() {
                err = String::from_utf8_lossy(&o.stdout).into_owned();
            }
            Err(format!(
                "`{shown}` failed ({})",
                forge_core::text::failure(&err)
            ))
        }
        Err(e) => Err(format!("`{shown}` could not run ({e})")),
    }
}

/// An adapter's operation as a step: after its `check` failed when it has one, done when it
/// exits 0 (and wrote `creates`). `{file}` in `done`: the first of the step's `exists_any` that
/// exists afterwards.
fn tool_run(t: &def::ToolOp, s: &OfferStep) -> Box<dyn Fn(&Path) -> Ran> {
    use forge_check::builtins::{AdapterTools, BuiltinTools, ToolRun};
    let t = t.clone();
    let done = s.done.clone();
    let failed = s.failed.clone();
    let any_files: Vec<String> = s.when.iter().flat_map(|w| w.exists_any.clone()).collect();
    Box::new(move |base| {
        let tools = AdapterTools::new(
            crate::provisioning::builtin_tools(),
            forge_tools::lock_pins(),
        );
        if let Some(check) = &t.check
            && !matches!(tools.run(base, base, &t.name, check, &[]), ToolRun::Ran(o) if o.status != 0)
        {
            return Ran::Nothing;
        }
        match tools.run(base, base, &t.name, &t.op, &[]) {
            ToolRun::Ran(o)
                if o.status == 0 && t.creates.as_ref().is_none_or(|c| base.join(c).is_file()) =>
            {
                let file = any_files
                    .iter()
                    .find(|f| base.join(f).is_file())
                    .cloned()
                    .unwrap_or_default();
                done.as_ref()
                    .map_or(Ran::Nothing, |d| Ran::Done(d.replace("{file}", &file)))
            }
            ToolRun::Ran(o) => {
                // its error output, else its output: pnpm says why on stdout
                let said = || match forge_core::text::failure(&o.stderr) {
                    w if w.trim().is_empty() => forge_core::text::failure(&o.stdout),
                    w => w,
                };
                let why = if t.error_lines {
                    o.stderr
                        .lines()
                        .chain(o.stdout.lines())
                        .rev()
                        .find(|l| l.trim_start().starts_with("error"))
                        .map(|l| l.trim().to_string())
                        .unwrap_or_else(said)
                } else {
                    said()
                };
                Ran::Failed(with_failed(
                    format!("`{}` failed ({why})", t.shown),
                    failed.as_deref(),
                ))
            }
            ToolRun::Missing(why) | ToolRun::Unsupported(why) => Ran::Failed(format!(
                "`{}` could not run ({why}); run it yourself",
                t.shown
            )),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::edits;

    /// A built-in offer's step, by offer id and step index.
    fn step(id: &str, i: usize) -> forge_packs::offer::OfferStep {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).unwrap();
        set.packs
            .values()
            .flat_map(|p| &p.offers)
            .find(|o| o.id == id)
            .unwrap_or_else(|| panic!("{id}"))
            .steps[i]
            .clone()
    }

    /// Every offer's command adding a dev dependency is one its package manager takes: pnpm's
    /// is `--save-dev` (it has no `--dev`), and at a workspace's root it would refuse without
    /// `--ignore-workspace-root-check`; npm's `install --save-dev`; yarn's and bun's `add --dev`.
    #[test]
    fn the_dev_dependency_commands_are_the_package_managers_own() {
        fn walk(v: &serde_json::Value, out: &mut Vec<(String, Vec<String>)>) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, x) in m {
                        if let Some(words) = x.as_array().and_then(|a| {
                            a.iter()
                                .map(|w| w.as_str().map(str::to_owned))
                                .collect::<Option<Vec<_>>>()
                        }) && k.starts_with("typescript/")
                        {
                            out.push((k.clone(), words));
                        }
                        walk(x, out);
                    }
                }
                serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                _ => {}
            }
        }
        let set = forge_packs::load_builtin(forge_packs::Options::default()).unwrap();
        let mut found = Vec::new();
        for o in set.packs.values().flat_map(|p| &p.offers) {
            walk(&serde_json::to_value(o).unwrap(), &mut found);
        }
        let want: &[(&str, &[&str])] = &[
            ("typescript/npm", &["npm", "install", "--save-dev"]),
            (
                "typescript/pnpm",
                &["pnpm", "add", "--save-dev", "--ignore-workspace-root-check"],
            ),
            ("typescript/yarn", &["yarn", "add", "--dev"]),
            ("typescript/bun", &["bun", "add", "--dev"]),
        ];
        let mut checked = 0;
        for (pack, words) in &found {
            if let Some((_, w)) = want.iter().find(|(p, _)| p == pack) {
                assert_eq!(words, w, "{pack}");
                checked += 1;
            }
        }
        assert!(checked >= 8, "{found:?}");
    }

    // The package managers' cooldowns, as their offers declare them, through the generic edits.
    #[test]
    fn the_cooldown_offers_add_only_what_is_missing() {
        let npmrc = step("typescript/npm/setup", 0).lines.unwrap();
        assert_eq!(edits::lines(None, &npmrc).unwrap(), "min-release-age=7\n");
        assert!(edits::lines(Some("min-release-age=1"), &npmrc).is_none());
        let engine = step("typescript/npm/setup", 1).json.unwrap();
        let add = |t: &str| edits::json_key(t, &engine.key, &engine.value, &engine.unless);
        assert_eq!(
            add("{\n  \"name\": \"shop\"\n}\n").unwrap(),
            "{\n  \"devEngines\": {\"packageManager\": {\"name\": \"npm\", \"version\": \">=11.10.0\", \"onFail\": \"warn\"}},\n  \"name\": \"shop\"\n}\n"
        );
        // a value the project set is kept
        assert!(add("{\"packageManager\": \"npm@10.0.0\"}").is_none());
        let pnpm = step("typescript/pnpm/setup", 0).lines.unwrap();
        assert_eq!(
            edits::lines(Some("packages:\n  - apps/*"), &pnpm).unwrap(),
            "packages:\n  - apps/*\nminimumReleaseAge: 10080 # 7 days\n"
        );
        let yarn = step("typescript/yarn/setup", 0);
        assert!(
            yarn.when.unwrap().pins.is_some(),
            "only where Yarn 4.10+ is pinned"
        );
        let yarn = yarn.lines.unwrap();
        assert!(edits::lines(Some("npmMinimalAgeGate: 1d\n"), &yarn).is_none());
        assert_eq!(
            edits::lines(Some("nodeLinker: pnp\n"), &yarn).unwrap(),
            "nodeLinker: pnp\nnpmMinimalAgeGate: 10080 # 7 days\n"
        );
        let bun = step("typescript/bun/setup", 0).toml.unwrap();
        assert_eq!(
            edits::toml_keys("[install]\nexact = true\n", &bun.table, &bun.keys).unwrap(),
            "[install]\nminimumReleaseAge = 604800 # 7 days\nexact = true\n"
        );
        assert_eq!(
            edits::toml_keys("", &bun.table, &bun.keys).unwrap(),
            "[install]\nminimumReleaseAge = 604800 # 7 days\n"
        );
    }
}
