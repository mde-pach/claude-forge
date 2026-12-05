//! `package-add` (spec 04.113) and `package-manager` (04.114): commands that install packages, read through their
//! models.
//!
//! An install is a command or subcommand that `does: install | add | sync | change | tool-install`, at a command
//! position. Its packages are its positionals that are not local paths (`.`, `./x`, `/x`, `~/x`, its model's
//! `local` prefixes) and its `with` options' values; `requirements` options name files, an `editable` option a local
//! package, a `dry_run` option installs nothing. It is aimed elsewhere with an `elsewhere` option or subcommand, an
//! `interpreter` outside the repository, an `environment` command run by a path outside the repository, its
//! `environment_var` set outside the repository, or when it runs outside the repository.

use std::path::{Path, PathBuf};

use forge_packs::ids::FactName;

use super::Inputs;
use crate::context::Context;
use crate::line::{Args, Call, Dir, SimpleCommand, normalize};
use crate::model::{
    CommandModel, CommandModels, Declared, Does, Manager, ModelTrait, OptionClass, Target,
};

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
    /// The options given before or after the subcommand, as written.
    pub options: Vec<&'a str>,
    /// What it installs from.
    pub source: Source,
    /// Where it installs.
    pub target: Target,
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
        let opts = self.call.options();
        self.options
            .iter()
            .any(|o| opts.is(class, o) || self.call.model.options.is(class, o))
    }
}

/// Whether `a` names a local package: a path, or one of the model's `local` prefixes.
fn is_local(a: &str, prefixes: &[String]) -> bool {
    a.starts_with(['.', '/', '~']) || prefixes.iter().any(|p| a.starts_with(p.as_str()))
}

/// Whether the command at `p` (or a runner before it) is an environment's, run by a path outside the repository.
fn other_environment(
    models: &CommandModels,
    cmd: &SimpleCommand,
    p: usize,
    ctx: &Context<'_>,
) -> bool {
    cmd.positions.iter().filter(|&&q| q <= p).any(|&q| {
        let word = cmd.words[q].text.as_str();
        word.contains('/')
            && models
                .get(cmd.name_at(q))
                .is_some_and(|m| m.has(ModelTrait::Environment))
            && !inside(ctx, &cmd.dir, word)
    })
}

/// The install at command position `p`, if there is one.
pub(super) fn install_at<'a>(
    models: &'a CommandModels,
    cmd: &'a SimpleCommand,
    p: usize,
    ctx: &Context<'_>,
) -> Option<Install<'a>> {
    let call = Call::at(models, &cmd.words, p, &cmd.dir, ctx.home)?;
    let does = call.does().filter(|d| d.installs())?;
    let w = &cmd.words;
    let opts = call.options();
    let model_opts = &call.model.options;
    let args = Args::read(&w[call.rest.min(w.len())..], |o| opts.takes_value(o));
    let pre: Vec<&'a str> = call.pre.iter().map(|&i| w[i].text.as_str()).collect();
    let mut target = match call.subcommand().map(|s| s.target) {
        Some(Target::Elsewhere) => Target::Elsewhere,
        _ if pre.iter().any(|o| {
            opts.is(OptionClass::Elsewhere, o) || model_opts.is(OptionClass::Elsewhere, o)
        }) =>
        {
            Target::Elsewhere
        }
        _ => Target::Project,
    };
    let mut source = if args
        .options
        .iter()
        .any(|(o, _)| opts.is(OptionClass::DryRun, o))
    {
        Source::DryRun
    } else {
        Source::Registry
    };
    let mut packages = Vec::new();
    let mut requirements = Vec::new();
    for &(o, v) in &args.options {
        if let Some(v) = v.filter(|_| opts.is(OptionClass::Requirements, o)) {
            requirements.push(v);
        } else if opts.is(OptionClass::Editable, o) {
            if source == Source::Registry {
                source = Source::Local;
            }
        } else if let Some(v) = v.filter(|_| opts.is(OptionClass::With, o)) {
            packages.push(v);
        } else if opts.is(OptionClass::Elsewhere, o) {
            target = Target::Elsewhere;
        } else if let Some(v) =
            v.filter(|v| opts.is(OptionClass::Interpreter, o) && v.contains('/'))
            && !inside(ctx, &cmd.dir, v)
        {
            target = Target::Elsewhere;
        }
    }
    for a in &args.positionals {
        if is_local(a, &call.model.local) {
            if source == Source::Registry {
                source = Source::Local;
            }
        } else {
            packages.push(*a);
        }
    }
    if other_environment(models, cmd, p, ctx) {
        target = Target::Elsewhere;
    }
    if let Some(var) = &call.model.environment_var
        && let Some((_, v)) = cmd.assigns.iter().find(|(n, _)| n == var)
        && !inside(ctx, &cmd.dir, v)
    {
        target = Target::Elsewhere;
    }
    if let Dir::Known(d) = &cmd.dir
        && !ctx.in_repo(d)
    {
        target = Target::Elsewhere;
    }
    let mut options = pre;
    options.extend(args.options.iter().map(|(o, _)| *o));
    Some(Install {
        call,
        does,
        packages,
        requirements,
        options,
        source,
        target,
    })
}

/// Whether `path`, from `dir`, is inside the repository (unknown: assumed inside).
fn inside(ctx: &Context<'_>, dir: &Dir, path: &str) -> bool {
    let p = if let Some(rest) = path.strip_prefix("~/") {
        match ctx.home {
            Some(h) => h.join(rest),
            None => return true,
        }
    } else if path.starts_with('/') {
        PathBuf::from(path)
    } else if path.contains('$') {
        return true;
    } else {
        match dir {
            Dir::Known(d) => d.join(path),
            Dir::Unknown => return true,
        }
    };
    normalize(Path::new(&p)).starts_with(ctx.root)
}

fn installs<'a>(inputs: &'a Inputs<'a>) -> impl Iterator<Item = Install<'a>> + 'a {
    inputs.commands.iter().flat_map(move |c| {
        c.positions
            .iter()
            .filter_map(move |&p| install_at(inputs.models, c, p, inputs.ctx))
    })
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// `package-add`: the first install that adds a named package.
pub(super) fn package_add(inputs: &Inputs<'_>) -> Option<String> {
    installs(inputs)
        .find(|i| i.does != Does::Change && i.source != Source::DryRun && !i.packages.is_empty())
        .map(|i| format!("it adds {}", list(&i.packages)))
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
    let files = list(requirements);
    if names.is_empty() {
        format!("add the packages {files} lists with `{add}`")
    } else {
        format!(
            "`{add} {}`, and the packages {files} lists",
            names.join(" ")
        )
    }
}

/// What the command at `p` puts into the project's packages another way than the manager `m` owns.
fn bypass_at(
    inputs: &Inputs<'_>,
    cmd: &SimpleCommand,
    p: usize,
    fact: &FactName,
    (manager, m): (&CommandModel, &Manager),
) -> Option<(String, String)> {
    let ctx = inputs.ctx;
    if let Dir::Known(d) = &cmd.dir
        && !ctx.in_repo(d)
    {
        return None;
    }
    let call = Call::at(inputs.models, &cmd.words, p, &cmd.dir, ctx.home)?;
    if call.model.managed_by.as_ref() != Some(fact) {
        return None;
    }
    let does = call.does()?;
    if call.model.name == manager.name && matches!(does, Does::Add | Does::Sync | Does::Change) {
        return None;
    }
    let reason = m.reason.replace("{other}", &call.name);
    let detail = |computed: &dyn Fn() -> String| match &m.detail {
        Some(d) => d
            .replace("{command}", &call.typed)
            .replace("{other}", &call.name),
        None => computed(),
    };
    let sync = m.sync.as_deref().or(m.add.as_deref()).unwrap_or_default();
    match does {
        Does::Install | Does::Add | Does::Sync | Does::Change => {
            let i = install_at(inputs.models, cmd, p, ctx)?;
            let named =
                !i.packages.is_empty() || !i.requirements.is_empty() || i.source == Source::Local;
            if i.source == Source::DryRun
                || i.target == Target::Elsewhere
                || (does == Does::Install && !named)
            {
                return None;
            }
            let names: Vec<String> = i
                .packages
                .iter()
                .map(|p| forge_core::shell::quote(p))
                .collect();
            Some((
                reason,
                detail(&|| match does {
                    Does::Sync => format!("`{sync}` installs the project's environment"),
                    _ => manager_detail(m, &i.requirements, &names),
                }),
            ))
        }
        Does::Venv => {
            let target = cmd.words[call.rest.min(cmd.words.len())..]
                .iter()
                .map(|x| x.text.as_str())
                .find(|a| !a.starts_with('-'));
            if target.is_some_and(|d| !inside(ctx, &cmd.dir, d)) {
                return None;
            }
            Some((
                reason,
                detail(&|| format!("`{sync}` creates and fills the project's environment")),
            ))
        }
        _ => None,
    }
}

/// The detail of a declaration's refusal, from its template.
fn declared_detail(d: &Declared, packages: &[&str]) -> String {
    let quoted = |f: &dyn Fn(&str) -> String| -> String {
        let all: Vec<String> = packages.iter().map(|p| format!("`{}`", f(p))).collect();
        list(&all.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let pin = d.pin.as_deref().unwrap_or_default();
    let pinned = quoted(&|p| {
        if !pin.is_empty() && p.contains(pin) {
            p.to_owned()
        } else {
            // the requirement before its version constraint, extras kept
            let name = d
                .spec
                .as_ref()
                .and_then(|re| re.find(p))
                .map_or(p, |m| &p[..m.start()]);
            format!("{}{pin}<version>", name.trim())
        }
    });
    let names: Vec<String> = packages
        .iter()
        .map(|p| forge_core::shell::quote(p))
        .collect();
    d.detail
        .replace("{packages}", &quoted(&|p| p.to_owned()))
        .replace("{pinned}", &pinned)
        .replace("{names}", &names.join(" "))
}

/// `package-manager`: the reason and the detail for packages put into the project's packages around the way the
/// `fact` names.
pub(super) fn package_manager(inputs: &Inputs<'_>, fact: &FactName) -> Option<(String, String)> {
    let value = inputs.ctx.world.fact(fact)?;
    let names_value = |name: &str, values: &[String]| {
        if values.is_empty() {
            name == value
        } else {
            values.contains(&value)
        }
    };
    let manager = inputs.models.managing(fact).find_map(|c| {
        c.manager
            .as_ref()
            .filter(|m| &m.fact == fact && names_value(c.name.as_str(), &m.values))
            .map(|m| (c, m))
    });
    if let Some(m) = manager {
        return inputs.commands.iter().find_map(|c| {
            c.positions
                .iter()
                .find_map(|&p| bypass_at(inputs, c, p, fact, m))
        });
    }
    let declared = inputs
        .models
        .managing(fact)
        .flat_map(|c| c.declared.iter())
        .find(|d| &d.fact == fact && d.values.contains(&value))?;
    let i = installs(inputs).find(|i| {
        i.does == Does::Install
            && i.call.model.managed_by.as_ref() == Some(fact)
            && i.source != Source::DryRun
            && i.target == Target::Project
            && !i.packages.is_empty()
    })?;
    Some((
        declared.reason.clone(),
        declared_detail(declared, &i.packages),
    ))
}
