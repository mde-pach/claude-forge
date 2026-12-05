//! `package-add` and `package-manager`: commands that install packages, read with their
//! grammars (§9.7).
//!
//! An install is a command or subcommand that `does: install | add | sync | tool-install`
//! (`pip install`, `uv add`, `npm ci`, `pipx install`), at a command position (through wrappers
//! and runners: `sudo pip install`, `uv run pip install`, `python -m pip install`). Its packages
//! are its positionals that are not local paths (`.`, `./pkg`, `/x`, `~/x`, `file:`, `link:`) and
//! its `with` options' values; its `requirements` options name files, an `editable` option a
//! local package, a `dry_run` option installs nothing. It is aimed at another environment than
//! the project's with an `elsewhere` option (before or after its subcommand) or subcommand, an
//! `interpreter` option naming a path outside the repository, a command of an `environment` (or
//! its runner) run by a path outside the repository (`/tmp/venv/bin/pip`), `VIRTUAL_ENV=` outside
//! the repository, or when it runs from outside the repository.
//!
//! - `package-add` flags an install that names a package.
//! - `package-manager` holds what goes into the project's packages to the way the target's fact
//!   (`python.pm`, `js.pm`) names. Where it names a command's `manager`, the commands `managed_by`
//!   that fact other than the manager's own `add`, `sync` and `change` are refused: an `install`
//!   naming something (a package, a requirements file, a local path), another manager's `add`,
//!   `sync` or `change`, and an environment made in the repository (`venv`). The detail is the
//!   manager's `detail`, else its `add` or `sync` for what the command would have done. Where the
//!   fact's value is `declared` (dependencies declared in files, no manager), an `install` naming a
//!   package is refused, its detail the declaration's. Installs aimed elsewhere pass (`package-add`
//!   still asks about those).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use forge_packs::cli::{Cli, Declared, Does, Manager};

use crate::args::Args;
use crate::ctx::GuardCtx;
use crate::grammar::Call;
use crate::parse::{Dir, Parsed, SimpleCommand, normalize};

#[derive(Debug, Clone)]
pub struct Install<'a> {
    pub call: Call,
    pub does: Does,
    pub packages: Vec<&'a str>,
    pub requirements: Vec<&'a str>,
    /// An `editable` option, or a local path.
    pub local: bool,
    pub dry_run: bool,
    /// Aimed at an environment that is not the project's.
    pub elsewhere: bool,
}

/// A path, or an argument with one of the command's `local` prefixes (§9.7).
fn is_local(a: &str, prefixes: &[String]) -> bool {
    a.starts_with(['.', '/', '~']) || prefixes.iter().any(|p| a.starts_with(p.as_str()))
}

/// The command at position `p`, read with its grammar.
fn call_at(parsed: &Parsed, cmd: &SimpleCommand, p: usize, ctx: &GuardCtx) -> Option<Call> {
    Call::at(
        &parsed.grammar,
        &cmd.words,
        p,
        &cmd.dir,
        ctx.home.as_deref(),
    )
}

/// Whether the command at `p` (or a runner before it) is an environment's, run by a path outside
/// the repository: that environment is not the project's.
fn other_environment(parsed: &Parsed, cmd: &SimpleCommand, p: usize, ctx: &GuardCtx) -> bool {
    cmd.starts.iter().filter(|&&q| q <= p).any(|&q| {
        let word = cmd.words[q].text.as_str();
        word.contains('/')
            && parsed
                .grammar
                .get(cmd.name_at(q))
                .is_some_and(|c| c.environment)
            && !inside(ctx, &cmd.dir, word)
    })
}

/// The install at command position `p`, if there is one (`change` included: it rewrites the
/// declared packages).
pub fn install_at<'a>(
    parsed: &Parsed,
    cmd: &'a SimpleCommand,
    p: usize,
    ctx: &GuardCtx,
) -> Option<Install<'a>> {
    let call = call_at(parsed, cmd, p, ctx)?;
    let does = call.does()?;
    if !matches!(
        does,
        Does::Install | Does::Add | Does::Sync | Does::Change | Does::ToolInstall
    ) {
        return None;
    }
    let w = &cmd.words;
    let opts = call.options().clone();
    let has = |list: &[String], o: &str| {
        list.iter().any(|x| {
            x == o
                || (x.starts_with("--")
                    && o.strip_prefix(x.as_str())
                        .is_some_and(|r| r.starts_with('=')))
        })
    };
    let args = Args::read(&w[call.at.min(w.len())..], |o| opts.takes_value(o));
    let mut inst = Install {
        does,
        packages: vec![],
        requirements: vec![],
        local: false,
        dry_run: args.options.iter().any(|(o, _)| has(&opts.dry_run, o)),
        elsewhere: call.subcommand().is_some_and(|s| s.elsewhere)
            || call.pre.iter().any(|&i| {
                has(&opts.elsewhere, &w[i].text) || has(&call.cli.options.elsewhere, &w[i].text)
            }),
        call,
    };
    for &(o, v) in &args.options {
        if let Some(v) = v.filter(|_| has(&opts.requirements, o)) {
            inst.requirements.push(v);
        } else if has(&opts.editable, o) {
            inst.local = true;
        } else if let Some(v) = v.filter(|_| has(&opts.with, o)) {
            inst.packages.push(v);
        } else if has(&opts.elsewhere, o) {
            inst.elsewhere = true;
        } else if let Some(v) = v.filter(|v| has(&opts.interpreter, o) && v.contains('/')) {
            if !inside(ctx, &cmd.dir, v) {
                inst.elsewhere = true;
            }
        }
    }
    let prefixes = inst.call.cli.local.clone();
    for a in &args.positionals {
        if is_local(a, &prefixes) {
            inst.local = true;
        } else {
            inst.packages.push(a);
        }
    }
    if other_environment(parsed, cmd, p, ctx) {
        inst.elsewhere = true;
    }
    if let Some(var) = inst.call.cli.environment_var.clone()
        && let Some((_, v)) = cmd.assigns.iter().find(|(n, _)| *n == var)
        && !inside(ctx, &cmd.dir, v)
    {
        inst.elsewhere = true;
    }
    if let Dir::Known(d) = &cmd.dir
        && !ctx.in_repo(d)
    {
        inst.elsewhere = true;
    }
    Some(inst)
}

/// Whether `path`, from `dir`, is inside the repository (unknown: assumed inside).
fn inside(ctx: &GuardCtx, dir: &Dir, path: &str) -> bool {
    let p = if let Some(rest) = path.strip_prefix("~/") {
        match &ctx.home {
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
    normalize(Path::new(&p)).starts_with(&ctx.root)
}

fn installs<'a>(parsed: &'a Parsed, ctx: &'a GuardCtx) -> impl Iterator<Item = Install<'a>> {
    parsed.commands.iter().flat_map(move |c| {
        c.starts
            .iter()
            .filter_map(move |&p| install_at(parsed, c, p, ctx))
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
pub fn package_add(parsed: &Parsed, ctx: &GuardCtx) -> Option<String> {
    installs(parsed, ctx)
        .find(|i| i.does != Does::Change && !i.dry_run && !i.packages.is_empty())
        .map(|i| format!("it adds {}", list(&i.packages)))
}

/// The manager's command for what an install would have done: add its packages, take a
/// requirements file, or install the project itself.
fn manager_detail(m: &Manager, requirements: &[&str], names: &[String]) -> String {
    let add = m.add.as_deref().unwrap_or_default();
    let sync = m.sync.as_deref().unwrap_or(add);
    if names.is_empty() && requirements.is_empty() {
        return format!("`{sync}` installs the project itself");
    }
    if requirements.is_empty() || m.requirements.is_some() {
        let mut c = add.to_string();
        for r in requirements {
            c.push_str(&format!(
                " {} {r}",
                m.requirements.as_deref().unwrap_or_default()
            ));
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

/// What the command at position `p` puts into the project's packages another way than the
/// manager `m` (the command `manager`) owns: the detail of the refusal.
fn bypass_at(
    parsed: &Parsed,
    cmd: &SimpleCommand,
    p: usize,
    ctx: &GuardCtx,
    fact: &str,
    (manager, m): (&str, &Manager),
) -> Option<(String, String)> {
    if let Dir::Known(d) = &cmd.dir
        && !ctx.in_repo(d)
    {
        return None;
    }
    let call = call_at(parsed, cmd, p, ctx)?;
    if call.cli.managed_by.as_deref() != Some(fact) {
        return None;
    }
    let does = call.does()?;
    if call.name == manager && matches!(does, Does::Add | Does::Sync | Does::Change) {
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
            let i = install_at(parsed, cmd, p, ctx)?;
            let named = !i.packages.is_empty() || !i.requirements.is_empty() || i.local;
            if i.dry_run || i.elsewhere || (does == Does::Install && !named) {
                return None;
            }
            let names: Vec<String> = i.packages.iter().map(|p| shell_quote(p)).collect();
            Some((
                reason,
                detail(&|| match does {
                    Does::Sync => format!("`{sync}` installs the project's environment"),
                    _ => manager_detail(m, &i.requirements, &names),
                }),
            ))
        }
        Does::Venv => {
            let target = cmd.words[call.at.min(cmd.words.len())..]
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
    let spec = d.spec.as_deref().and_then(|s| regex::Regex::new(s).ok());
    let pinned = quoted(&|p| {
        if p.contains(pin) {
            p.to_string()
        } else {
            // the requirement before its version constraint, extras kept
            let name = spec
                .as_ref()
                .and_then(|re| re.find(p))
                .map_or(p, |m| &p[..m.start()]);
            format!("{}{pin}<version>", name.trim())
        }
    });
    let names: Vec<String> = packages.iter().map(|p| shell_quote(p)).collect();
    d.detail
        .replace("{packages}", &quoted(&|p| p.to_string()))
        .replace("{pinned}", &pinned)
        .replace("{names}", &names.join(" "))
}

/// `package-manager`: the reason and the detail for packages put into the project's packages
/// around the way its `fact` names.
pub fn package_manager(parsed: &Parsed, ctx: &GuardCtx, fact: &str) -> Option<(String, String)> {
    let value = ctx.facts.get(fact)?;
    let candidates: Vec<(String, Arc<Cli>)> = parsed.grammar.managing(fact);
    let names = |n: &str, values: &[String]| {
        if values.is_empty() {
            n == value
        } else {
            values.iter().any(|v| v == value)
        }
    };
    let manager = candidates.iter().find_map(|(n, c)| {
        c.manager
            .as_ref()
            .filter(|m| m.fact == fact && names(n, &m.values))
            .map(|m| (n.as_str(), m))
    });
    if let Some(m) = manager {
        return parsed.commands.iter().find_map(|c| {
            c.starts
                .iter()
                .find_map(|&p| bypass_at(parsed, c, p, ctx, fact, m))
        });
    }
    let declared = candidates
        .iter()
        .flat_map(|(_, c)| c.declared.iter())
        .find(|d| d.fact == fact && d.values.iter().any(|v| v == value))?;
    let i = installs(parsed, ctx).find(|i| {
        i.does == Does::Install
            && i.call.cli.managed_by.as_deref() == Some(fact)
            && !i.dry_run
            && !i.elsewhere
            && !i.packages.is_empty()
    })?;
    Some((
        declared.reason.clone(),
        declared_detail(declared, &i.packages),
    ))
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.=@/:+,[]".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{s}'")
    }
}
