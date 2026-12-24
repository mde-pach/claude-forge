//! `package-add` (spec 04.113) and `package-manager` (04.114): commands that install packages, read through their
//! models.
//!
//! An install is a command or subcommand that `does: install | add | sync | change | tool-install`, at a command
//! position. Its packages are its positionals that are not local paths (`.`, `./x`, `/x`, `~/x`, its model's
//! `local` prefixes) and its `with` options' values; `requirements` options name files, an `editable` option a local
//! package, a `dry_run` option installs nothing. It is aimed elsewhere with an `elsewhere` option or subcommand, an
//! `interpreter` outside the repository, an `environment` command run by a path outside the repository, its
//! `environment_var` set outside the repository, or when it runs outside the repository.

use std::borrow::Cow;

use forge_core::text::and_list;
use forge_packs::ids::FactName;
use forge_packs::model::command::{BypassHole, DeclaredHole, OtherHole};

use super::Inputs;
use crate::context::Context;
use crate::line::args::{Args, Opt};
use crate::line::{Call, Dir, SimpleCommand, names_path};
use crate::model::{Command, CommandModels, Declared, Does, Manager, OptionClass};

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
    pub fn has(&self, class: OptionClass) -> bool {
        gives(&self.call, &self.options, class)
    }

    /// Whether it changes the project's packages: it is no dry run and is not aimed elsewhere.
    pub fn changes_project(&self) -> bool {
        self.source != Source::DryRun && !self.elsewhere
    }
}

/// Whether one of `options` is of `class` for the command or its subcommand.
fn gives(call: &Call<'_>, options: &[Opt<'_>], class: OptionClass) -> bool {
    options.iter().any(|o| o.is(call.options(), class) || o.is(&call.model.options, class))
}

/// Whether `a` names a local package: a path, or one of the model's `local` prefixes.
fn is_local(a: &str, prefixes: &[String]) -> bool {
    names_path(a) || prefixes.iter().any(|p| a.starts_with(p.as_str()))
}

/// Whether the command at `p` runs in an environment outside the repository: it runs outside the repository, an
/// environment's command (it or a runner before it) is run by a path outside it, or the environment variable `var`
/// is set to a path outside it.
fn other_environment(
    models: &CommandModels,
    cmd: &SimpleCommand,
    p: usize,
    var: Option<&String>,
    ctx: &Context<'_>,
) -> bool {
    let by_path = cmd.positions.iter().filter(|&&q| q <= p).any(|&q| {
        let word = cmd.words[q].text.as_str();
        word.contains('/')
            && models.get(cmd.name_at(q)).is_some_and(|m| m.environment)
            && !inside(ctx, cmd.dirs.likely(), word)
    });
    let set = var.and_then(|var| cmd.assigns.iter().find(|(n, _)| n == var));
    outside_repo(ctx, cmd.dirs.likely()) || by_path || set.is_some_and(|(_, v)| !inside(ctx, cmd.dirs.likely(), v))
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
    let args = Args::read(&w[call.rest.min(w.len())..], opts);
    let options: Vec<Opt<'a>> = call.pre.iter().chain(&args.options).copied().collect();
    let mut elsewhere = call.subcommand().is_some_and(|s| s.elsewhere)
        || gives(&call, &options, OptionClass::Elsewhere)
        || other_environment(models, cmd, p, call.model.environment_var.as_ref(), ctx);
    let mut local = args.positionals.iter().any(|a| is_local(a, &call.model.local));
    let mut packages = Vec::new();
    let mut requirements = Vec::new();
    for o in &args.options {
        match o.value {
            Some(v) if o.is(opts, OptionClass::Requirements) => requirements.push(v),
            _ if o.is(opts, OptionClass::Editable) => local = true,
            Some(v) if o.is(opts, OptionClass::With) => packages.push(v),
            Some(v) if o.is(opts, OptionClass::Interpreter) && v.contains('/') => {
                elsewhere |= !inside(ctx, cmd.dirs.likely(), v)
            }
            _ => {}
        }
    }
    packages.extend(args.positionals.iter().filter(|a| !is_local(a, &call.model.local)));
    let source = if gives(&call, &options, OptionClass::DryRun) {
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

/// The manager's command for what an install would have done.
fn manager_detail(m: &Manager, requirements: &[&str], names: &[String]) -> String {
    let add = m.add.as_deref().unwrap_or_default();
    let sync = m.sync.as_deref().unwrap_or(add);
    if names.is_empty() && requirements.is_empty() {
        return format!("`{sync}` installs the project itself");
    }
    if requirements.is_empty() || m.requirements.is_some() {
        let mut c = add.to_owned();
        for r in requirements {
            c.push(' ');
            c.push_str(m.requirements.as_deref().unwrap_or_default());
            c.push(' ');
            c.push_str(r);
        }
        for n in names {
            c.push(' ');
            c.push_str(n);
        }
        return format!("`{c}`");
    }
    let files = and_list(requirements);
    if names.is_empty() {
        format!("add the packages {files} lists with `{add}`")
    } else {
        format!("`{add} {}`, and the packages {files} lists", names.join(" "))
    }
}

/// What the command at `p` puts into the project's packages another way than the manager `m` owns.
fn bypass_at(
    inputs: &Inputs<'_>,
    cmd: &SimpleCommand,
    p: usize,
    fact: &FactName,
    (manager, m): (&Command, &Manager),
) -> Option<(String, String)> {
    let ctx = inputs.ctx;
    if outside_repo(ctx, cmd.dirs.likely()) {
        return None;
    }
    let call = Call::at(inputs.models, &cmd.words, p)?;
    if call.model.managed_by.as_ref() != Some(fact) {
        return None;
    }
    let does = call.does()?;
    if std::ptr::eq(call.model, manager) && matches!(does, Does::Add | Does::Sync | Does::Change) {
        return None;
    }
    let reason = m.reason.fill(|OtherHole::Other| (&call.name).into());
    let detail = |computed: &dyn Fn() -> String| match &m.detail {
        Some(d) => d.fill(|hole| match hole {
            BypassHole::Command => (&call.typed).into(),
            BypassHole::Other => (&call.name).into(),
        }),
        None => computed(),
    };
    let sync = m.sync.as_deref().or(m.add.as_deref()).unwrap_or_default();
    match does {
        Does::Install | Does::Add | Does::Sync | Does::Change => {
            let i = install_at(inputs.models, cmd, p, ctx)?;
            let named = !i.packages.is_empty() || !i.requirements.is_empty() || i.source == Source::Local;
            if !i.changes_project() || (does == Does::Install && !named) {
                return None;
            }
            let names: Vec<String> = i.packages.iter().map(|p| forge_core::shell::quote(p)).collect();
            Some((
                reason,
                detail(&|| match does {
                    Does::Sync => format!("`{sync}` installs the project's environment"),
                    _ => manager_detail(m, &i.requirements, &names),
                }),
            ))
        }
        Does::Venv => {
            let args = Args::read(&cmd.words[call.rest.min(cmd.words.len())..], call.options());
            if args.positionals.first().is_some_and(|d| !inside(ctx, cmd.dirs.likely(), d)) {
                return None;
            }
            Some((reason, detail(&|| format!("`{sync}` creates and fills the project's environment"))))
        }
        Does::ToolInstall | Does::Run | Does::Exec | Does::Create | Does::Read => None,
    }
}

/// The detail of a declaration's refusal, from its template.
fn declared_detail(d: &Declared, packages: &[&str]) -> String {
    let quoted = |f: &dyn Fn(&str) -> String| -> String {
        let all: Vec<String> = packages.iter().map(|p| format!("`{}`", f(p))).collect();
        and_list(&all)
    };
    let pin = d.pin.as_deref().unwrap_or_default();
    let pinned = |p: &str| {
        if !pin.is_empty() && p.contains(pin) {
            p.to_owned()
        } else {
            // the requirement before its version constraint, extras kept
            let name = d.spec.as_ref().and_then(|re| re.find(p)).map_or(p, |m| &p[..m.start()]);
            format!("{}{pin}<version>", name.trim())
        }
    };
    d.detail.fill(|hole| {
        Cow::Owned(match hole {
            DeclaredHole::Packages => quoted(&|p| p.to_owned()),
            DeclaredHole::Pinned => quoted(&pinned),
            DeclaredHole::Names => packages.iter().map(|p| forge_core::shell::quote(p)).collect::<Vec<_>>().join(" "),
        })
    })
}

/// `package-manager`: the reason and the detail for packages put into the project's packages around the way the
/// `fact` names.
pub(super) fn package_manager(inputs: &Inputs<'_>, fact: &FactName) -> Option<(String, String)> {
    let value = inputs.ctx.world.fact(fact)?;
    let manager = inputs
        .models
        .managing(fact)
        .find_map(|(id, c)| c.manager.as_ref().filter(|m| &m.fact == fact && id.as_str() == value).map(|m| (c, m)));
    if let Some(m) = manager {
        return inputs.commands.iter().find_map(|c| c.positions.iter().find_map(|&p| bypass_at(inputs, c, p, fact, m)));
    }
    let declared = inputs
        .models
        .managing(fact)
        .flat_map(|(_, c)| c.declared.iter())
        .find(|d| &d.fact == fact && d.values.contains(&value))?;
    let i = installs(inputs.commands.iter().copied(), inputs.models, inputs.ctx)
        .filter(|i| i.call.model.managed_by.as_ref() == Some(fact))
        .find(|i| i.does == Does::Install && i.changes_project() && !i.packages.is_empty())?;
    Some((declared.reason.clone(), declared_detail(declared, &i.packages)))
}
