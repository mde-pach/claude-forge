//! `package-add` (spec 04.113) and `package-manager` (04.114): commands that install packages, read through their
//! models.
//!
//! An install is a command or subcommand that `does: install | add | sync | change | tool-install`, at a command
//! position. Its packages are its positionals that are not local paths (`.`, `./x`, `/x`, `~/x`, its model's
//! `local` prefixes) and its `<package>` options' values; `<requirements>` options name files, an `editable` option a
//! local package unless its value is an address (`git+https://…`), a `no-op` option installs nothing. It is aimed
//! elsewhere with an `elsewhere` option, an `<interpreter>` outside the repository, an `environment` outside it (its
//! own folder's, the one a variable names), or when it runs outside the repository.

use std::borrow::Cow;

use forge_core::template::Template;
use forge_core::text::and_list;
use forge_packs::ids::FactName;
use forge_packs::model::ecosystem::{DeclareHole, Manager, OtherHole};

use super::Inputs;
use crate::context::Context;
use crate::line::args::{Args, Opt};
use crate::line::{Call, Dir, SimpleCommand, names_path};
use crate::model::{CommandModels, Does, EnvironmentPlace, OptionKind};

/// One install a command line runs (spec 04.113).
#[derive(Debug, Clone)]
pub struct Install<'a> {
    /// The command, read through its model.
    pub call: Call<'a>,
    /// What it does.
    pub does: Does,
    /// The packages it names.
    pub packages: Vec<&'a str>,
    /// The requirements files it names.
    pub requirements: Vec<&'a str>,
    /// The options given before or after the subcommand.
    options: Vec<Opt<'a>>,
    /// What it installs from.
    pub source: Source,
    /// It installs into another environment than the project's.
    pub elsewhere: bool,
}

/// What an install takes besides named packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Nothing local.
    Registry,
    /// A local path or an editable install.
    Local,
    /// Nothing at all: a dry run.
    DryRun,
}

impl Install<'_> {
    /// Whether it gives one of its options of `class` (`locked`: it takes the lock as it is, 04.40).
    pub fn has(&self, kind: OptionKind) -> bool {
        gives(&self.call, &self.options, kind)
    }

    /// Whether it changes the project's packages: it is no dry run and is not aimed elsewhere.
    pub fn changes_project(&self) -> bool {
        self.source != Source::DryRun && !self.elsewhere
    }
}

/// Whether one of `options` is of `kind` for the command or its subcommand.
fn gives(call: &Call<'_>, options: &[Opt<'_>], kind: OptionKind) -> bool {
    options.iter().any(|o| o.is(call.options(), kind) || o.is(&call.model.options, kind))
}

/// Whether `a` names a local package: a path, or one of the model's `local` prefixes.
fn is_local(a: &str, prefixes: &[String]) -> bool {
    names_path(a) || prefixes.iter().any(|p| a.starts_with(p.as_str()))
}

/// Whether the command `call` at `p` runs in an environment outside the repository: it runs outside the repository, a
/// command of an environment's folder (it or a runner before it) is run by a path outside it, or a variable naming its
/// environment is set to a path outside it.
fn other_environment(
    models: &CommandModels,
    cmd: &SimpleCommand,
    p: usize,
    call: &Call<'_>,
    ctx: &Context<'_>,
) -> bool {
    let dir = &call.runs_in(&cmd.words, cmd.dirs.likely(), ctx.home);
    let by_path = cmd.positions.iter().filter(|&&q| q <= p).any(|&q| {
        let word = cmd.words[q].text.as_str();
        word.contains('/')
            && models.get(cmd.name_at(q)).is_some_and(|m| m.environment.contains(&EnvironmentPlace::ItsFolder))
            && !inside(ctx, cmd.dirs.likely(), word)
    });
    let set = |place: &EnvironmentPlace| match place {
        EnvironmentPlace::Variable(var) => cmd.assigns.iter().find(|(n, _)| n == var),
        EnvironmentPlace::ItsFolder => None,
    };
    let by_variable = call.model.environment.iter().filter_map(set).any(|(_, v)| !inside(ctx, cmd.dirs.likely(), v));
    outside_repo(ctx, dir) || by_path || by_variable
}

/// The install at command position `p`, if there is one.
fn install_at<'a>(
    models: &'a CommandModels,
    cmd: &'a SimpleCommand,
    p: usize,
    ctx: &Context<'_>,
) -> Option<Install<'a>> {
    let call = Call::at(models, &cmd.words, p)?;
    let does = call.does().filter(|d| d.installs())?;
    let w = &cmd.words;
    let opts = call.options();
    let args = Args::read(&w[call.rest.min(w.len())..], call.vocabulary());
    let options: Vec<Opt<'a>> = call.pre.iter().chain(&args.options).copied().collect();
    let mut elsewhere = gives(&call, &options, OptionKind::Elsewhere) || other_environment(models, cmd, p, &call, ctx);
    let mut local = args.positionals.iter().any(|a| is_local(a, &call.model.local));
    let mut packages = Vec::new();
    let mut requirements = Vec::new();
    for o in &args.options {
        match o.value {
            Some(v) if o.is(opts, OptionKind::Requirements) => requirements.push(v),
            Some(v) if o.is(opts, OptionKind::Editable) && v.contains("://") && !is_local(v, &call.model.local) => {
                packages.push(v)
            }
            _ if o.is(opts, OptionKind::Editable) => local = true,
            Some(v) if o.is(opts, OptionKind::Package) => packages.push(v),
            Some(v) if o.is(opts, OptionKind::Interpreter) && v.contains('/') => {
                elsewhere |= !inside(ctx, cmd.dirs.likely(), v)
            }
            _ => {}
        }
    }
    // 06 `operands`: `go mod download x@v` fills a cache with what it names
    let named = if call.operands().values() == 0 { args.positionals.as_slice() } else { &[] };
    packages.extend(named.iter().filter(|a| !is_local(a, &call.model.local)));
    // 06 `does`: `bun install zod` adds what `bun install` alone installs
    let does = if does == Does::Sync && !packages.is_empty() { Does::Add } else { does };
    let source = if gives(&call, &options, OptionKind::NoOp) {
        Source::DryRun
    } else if local {
        Source::Local
    } else {
        Source::Registry
    };
    Some(Install { call, does, packages, requirements, options, source, elsewhere })
}

/// Whether the command runs in a directory known to be outside the repository.
fn outside_repo(ctx: &Context<'_>, dir: &Dir) -> bool {
    matches!(dir, Dir::Known(d) if !ctx.in_repo(d))
}

/// Whether `path`, from `dir`, is inside the repository (unknown: assumed inside).
fn inside(ctx: &Context<'_>, dir: &Dir, path: &str) -> bool {
    let dir = match dir {
        Dir::Known(d) => Some(d.as_path()),
        Dir::Unknown => None,
    };
    forge_core::relpath::resolve(path, dir, ctx.home).is_none_or(|p| p.starts_with(ctx.root))
}

/// Every install `commands` run, at every command position.
pub(super) fn installs<'a>(
    commands: impl IntoIterator<Item = &'a SimpleCommand> + 'a,
    models: &'a CommandModels,
    ctx: &'a Context<'a>,
) -> impl Iterator<Item = Install<'a>> + 'a {
    commands.into_iter().flat_map(move |c| c.positions.iter().filter_map(move |&p| install_at(models, c, p, ctx)))
}

/// `package-add`: the first install that adds a named package.
pub(super) fn package_add(inputs: &Inputs<'_>) -> Option<String> {
    installs(inputs.commands.iter().copied(), inputs.models, inputs.ctx)
        .find(|i| i.does != Does::Change && i.source != Source::DryRun && !i.packages.is_empty())
        .map(|i| adds(&i.packages))
}

/// What `package-add` says of an install, or an edit of a manifest, that adds `packages` (04.113).
pub(crate) fn adds(packages: &[impl AsRef<str>]) -> String {
    format!("it adds {}", and_list(packages))
}

/// How the manager `m`, whose command `add` adds packages, adds the `packages` and what the `requirements` files list.
fn how_to_add(m: &Manager, add: &str, requirements: &[&str], packages: &[&str]) -> String {
    if requirements.is_empty() {
        return format!("`{add} {}`", quoted(packages));
    }
    match &m.requirements {
        Some(option) => {
            let files = requirements.iter().flat_map(|&file| [option, file]);
            format!("`{add} {}`", quoted(&files.chain(packages.iter().copied()).collect::<Vec<_>>()))
        }
        None if packages.is_empty() => format!("add the packages {} lists with `{add}`", and_list(requirements)),
        None => format!("`{add} {}`, and the packages {} lists", quoted(packages), and_list(requirements)),
    }
}

/// `words` as a command's arguments.
fn quoted(words: &[&str]) -> String {
    words.iter().map(|w| forge_core::shell::quote(w)).collect::<Vec<_>>().join(" ")
}

/// How the `packages` are declared by hand.
fn how_to_declare(declare: &Template<DeclareHole>, packages: &[&str]) -> String {
    declare.fill(|hole| {
        Cow::Owned(match hole {
            DeclareHole::Packages => and_list(&packages.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>()),
            DeclareHole::Names => quoted(packages),
        })
    })
}

/// The command of the manager `m` that installs the project's packages.
fn install_command(m: &Manager) -> &str {
    m.sync.as_deref().or(m.add.as_deref()).unwrap_or_default()
}

/// What is said of a command where the manager has none to name instead.
fn installs_with(call: &Call<'_>) -> String {
    format!("`{}` installs with {}", call.typed, call.name)
}

/// How the manager `m` does what the install `i` does; `None` when `i` puts nothing into the project's packages. Where
/// packages are added by hand, only an install naming one does.
fn how_to_install(m: &Manager, i: &Install<'_>) -> Option<String> {
    let lists = i.source == Source::Local || !i.requirements.is_empty();
    let named = !i.packages.is_empty() || (m.declare.is_none() && lists);
    if !i.changes_project() || (i.does == Does::Install && !named) {
        return None;
    }
    Some(match (&m.declare, &m.add) {
        (Some(declare), _) => how_to_declare(declare, &i.packages),
        (None, None) => installs_with(&i.call),
        (None, Some(_)) if i.does == Does::Sync => {
            format!("`{}` installs the project's environment", install_command(m))
        }
        (None, Some(_)) if i.packages.is_empty() && i.requirements.is_empty() => {
            format!("`{}` installs the project itself", install_command(m))
        }
        (None, Some(add)) => how_to_add(m, add, &i.requirements, &i.packages),
    })
}

/// How the manager `m` makes the environment `call` makes; `None` when that is outside the repository.
fn how_to_make_environment(m: &Manager, cmd: &SimpleCommand, call: &Call<'_>, ctx: &Context<'_>) -> Option<String> {
    let args = Args::read(&cmd.words[call.rest.min(cmd.words.len())..], call.vocabulary());
    let elsewhere = args.positionals.first().is_some_and(|d| !inside(ctx, cmd.dirs.likely(), d));
    (!elsewhere).then(|| match &m.add {
        Some(_) => format!("`{}` creates and fills the project's environment", install_command(m)),
        None => installs_with(call),
    })
}

/// What the command at `p` puts into the project's packages another way than `m`, the manager `value` of `fact`, does:
/// the reason and the detail.
fn bypass_at(
    inputs: &Inputs<'_>,
    cmd: &SimpleCommand,
    p: usize,
    fact: &FactName,
    (value, m): (&str, &Manager),
) -> Option<(String, String)> {
    let (ctx, models) = (inputs.ctx, inputs.models);
    let call = Call::at(models, &cmd.words, p)?;
    let runs_outside = outside_repo(ctx, &call.runs_in(&cmd.words, cmd.dirs.likely(), ctx.home));
    if runs_outside || models.manager_fact(call.model) != Some(fact) {
        return None;
    }
    let does = call.does()?;
    let is_manager = models.id(&call.name).is_some_and(|id| id.as_str() == value);
    let its_own_way = is_manager && matches!(does, Does::Add | Does::Sync | Does::Change);
    if its_own_way || (m.declare.is_some() && does != Does::Install) {
        return None;
    }
    let detail = match does {
        Does::Install | Does::Add | Does::Sync | Does::Change => how_to_install(m, &install_at(models, cmd, p, ctx)?),
        Does::Venv => how_to_make_environment(m, cmd, &call, ctx),
        Does::ToolInstall | Does::Run | Does::Exec | Does::Create | Does::Read => None,
    }?;
    Some((m.says.fill(|OtherHole::Other| (&call.name).into()), detail))
}

/// `package-manager`: the reason and the detail for packages put into the project's packages around the manager of an
/// ecosystem the policy's pack declares.
pub(super) fn package_manager(inputs: &Inputs<'_>) -> Option<(String, String)> {
    inputs.models.manager_facts(inputs.pack).into_iter().find_map(|fact| {
        let value = inputs.ctx.world.fact(fact)?;
        let manager = (value.as_str(), inputs.models.manager(fact, &value)?);
        let found = |c: &&SimpleCommand| c.positions.iter().find_map(|&p| bypass_at(inputs, c, p, fact, manager));
        inputs.commands.iter().find_map(found)
    })
}
