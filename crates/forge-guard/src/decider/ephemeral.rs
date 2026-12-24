//! `ephemeral-exec` (spec 04.112): a package launcher that would fetch what it runs from a registry, as the command
//! models' `does: exec | create` and `exec` say.
//!
//! Found: a launcher that always fetches; one given a `package` option before the command name (after it too with
//! `late_options`, up to `--`); a spec that is not a bare name (`name@version`, a URL; `@scope/name` is a name where
//! `scoped`, a path runs a local file where `paths`); a command installed in none of its `installed` places from the
//! directory it runs in up to the repository root. A `create` runs its `initializer`, judged the same way (always
//! fetched for a launcher that always fetches); with `templates`, `user/repo` is a template from that host. A module
//! launcher (`fetches`) is found on a module named with one of its prefixes. A command name expanded at run time
//! is found when its variable holds a launcher, or when its value is unknown and the line names one. Every command
//! position is judged.

use std::path::Path;

use super::Inputs;
use crate::line::args::{self, Arg};
use crate::line::{Call, Dir, SimpleCommand, Word, basename, names_path};
use crate::model::{Does, Exec, Installed, OptionClass, Options};
use forge_packs::model::command::InstalledHole;

enum Seen {
    /// Fetched: the detail.
    Remote(String),
    /// Fetched unless installed.
    Lookup { places: Vec<Installed>, dir: Dir, name: String, launcher: String },
}

pub(super) fn decide(inputs: &Inputs<'_>) -> Option<String> {
    inputs.commands.iter().find_map(|cmd| {
        let e = cmd.effective().filter(|&e| cmd.words[e].dynamic);
        e.and_then(|e| dynamic_name(cmd, e, inputs)).or_else(|| {
            let mut seen = Vec::new();
            for &s in cmd.positions.iter().filter(|&&s| !cmd.words[s].dynamic) {
                at(inputs, cmd, s, &mut seen);
            }
            seen.into_iter().find_map(|f| finding(f, inputs))
        })
    })
}

/// The finding for what a launcher was seen to run: none when it runs a command installed where it runs.
fn finding(seen: Seen, inputs: &Inputs<'_>) -> Option<String> {
    let ctx = inputs.ctx;
    let (places, dir, name, launcher) = match seen {
        Seen::Remote(m) => return Some(m),
        Seen::Lookup { places, dir, name, launcher } => (places, dir, name, launcher),
    };
    let Dir::Known(d) = dir else {
        return Some(format!(
            "{launcher} {name} runs in a directory that is not known in advance, so whether {name} is installed there is unknown: give `cd` a literal path"
        ));
    };
    if installed(&places, &d, &name, inputs) {
        return None;
    }
    let first = places.first().map(|i| place(i, &name)).unwrap_or_default();
    let place = if d == ctx.root {
        "in the repository root".to_owned()
    } else {
        format!("from {} up to the repository root", ctx.shown(&d))
    };
    Some(format!(
        "{name} is not installed where the command runs (no {first} {place}), so {launcher} would fetch it from a registry and run it"
    ))
}

/// Whether the line names a launcher somewhere, each of its words split at whitespace as an expansion is: a launching
/// command, followed (for one whose subcommands launch) by one of those subcommands' first words.
fn names_launcher(inputs: &Inputs<'_>) -> bool {
    let line = inputs.line;
    let given = line.commands.iter().flat_map(|c| {
        let assigned = c.assigns.iter().map(|(_, v)| v.as_str());
        assigned.chain(c.words.iter().map(|w| w.text.as_str())).chain(c.input.as_deref())
    });
    let words: Vec<&str> = (line.variables.iter().map(|(_, v)| v.as_str()))
        .chain(given)
        .chain(line.listed.iter().map(|w| w.text.as_str()))
        .flat_map(str::split_whitespace)
        .collect();
    words.iter().enumerate().any(|(i, w)| {
        let Some(m) = inputs.models.get(basename(w)) else {
            return false;
        };
        if m.does.is_some_and(Does::launches) {
            return true;
        }
        let subs: Vec<&str> = m.launching_words().collect();
        words[i + 1..].iter().any(|x| subs.contains(x))
    })
}

fn dynamic_name(cmd: &SimpleCommand, e: usize, inputs: &Inputs<'_>) -> Option<String> {
    let t = cmd.words[e].text.as_str();
    let var = t
        .strip_prefix("${")
        .and_then(|r| r.strip_suffix('}'))
        .or_else(|| t.strip_prefix('$'))
        .filter(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let value = var.and_then(|v| {
        cmd.assigns.iter().rev().find(|(n, _)| n == v).map(|(_, x)| x.as_str()).or_else(|| inputs.line.variable(v))
    });
    let found = match value {
        Some(v) => {
            let first = v.split_whitespace().next().unwrap_or("");
            inputs.models.get(basename(first)).is_some_and(|m| m.launches())
        }
        None => names_launcher(inputs),
    };
    found.then(|| format!("the command name {t} is expanded when the command runs, so what it runs cannot be checked"))
}

/// Where `i` installs the binary `name`.
fn place(i: &Installed, name: &str) -> String {
    i.path.fill(|InstalledHole::Name| name.into())
}

fn installed(places: &[Installed], start: &Path, name: &str, inputs: &Inputs<'_>) -> bool {
    let ctx = inputs.ctx;
    let mut d = start.to_path_buf();
    loop {
        let hit = places.iter().any(|i| {
            let p = d.join(place(i, name));
            if i.executable { ctx.world.is_executable(&p) } else { ctx.world.exists(&p) }
        });
        if hit {
            return true;
        }
        if d == ctx.root || ctx.world.exists(&d.join(".git")) || !d.pop() {
            return false;
        }
    }
}

fn at(inputs: &Inputs<'_>, cmd: &SimpleCommand, k: usize, out: &mut Vec<Seen>) {
    let Some(call) = Call::at(inputs.models, &cmd.words, k) else {
        return;
    };
    let Some(exec) = call.exec() else { return };
    let mut l = Launch { w: &cmd.words, dir: call.runs_in(cmd.dirs.likely(), inputs.ctx.home), out };
    match call.does() {
        Some(Does::Exec) if !exec.fetches.is_empty() => l.module(call.rest, &call.name, exec, call.options()),
        Some(Does::Exec) => l.launcher(call.rest, &call.launcher(), exec, call.options()),
        Some(Does::Create) => l.initializer(call.rest, &call.typed, exec, call.options()),
        None
        | Some(
            Does::Install
            | Does::Add
            | Does::Sync
            | Does::Change
            | Does::ToolInstall
            | Does::Venv
            | Does::Run
            | Does::Read,
        ) => {}
    }
}

struct Launch<'a, 'o> {
    w: &'a [Word],
    dir: Dir,
    out: &'o mut Vec<Seen>,
}

fn bare_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl<'a> Launch<'a, '_> {
    /// The word its options lead to from `from` (the one after a `--` too), and the last `package` option before
    /// it, or after it up to a `--` with `late_options`.
    fn operand(&self, from: usize, exec: &Exec, opts: &'a Options) -> (&'a str, Option<&'a str>) {
        let mut package = None;
        let mut operand = None;
        for arg in args::tokens(self.w, from, opts) {
            match arg {
                Arg::Opt(o) if o.is(opts, OptionClass::Package) => package = Some(o.name),
                Arg::End(i) => {
                    operand = operand.or(Some(i + 1));
                    break;
                }
                Arg::Positional(i) if operand.is_none() => {
                    operand = Some(i);
                    if !exec.late_options {
                        break;
                    }
                }
                Arg::Opt(_) | Arg::Positional(_) => {}
            }
        }
        (operand.and_then(|i| self.w.get(i)).map_or("", |w| w.text.as_str()), package)
    }

    fn launcher(&mut self, from: usize, name: &str, exec: &Exec, opts: &'a Options) {
        let (cmd, pkg) = self.operand(from, exec, opts);
        if exec.always || (exec.installed.is_empty() && !cmd.is_empty() && pkg.is_none()) {
            let what = if cmd.is_empty() { "a package" } else { cmd };
            self.out.push(Seen::Remote(format!("{name} fetches {what} from a registry and runs it")));
            return;
        }
        if let Some(p) = pkg {
            self.out.push(Seen::Remote(format!("{name} {p} fetches a package from a registry and runs it")));
            return;
        }
        if !cmd.is_empty() {
            self.classify(cmd, name, exec);
        }
    }

    fn classify(&mut self, cmd: &str, name: &str, exec: &Exec) {
        if exec.paths && names_path(cmd) {
            return;
        }
        let scoped = exec.scoped
            && cmd.strip_prefix('@').and_then(|r| r.split_once('/')).is_some_and(|(a, b)| bare_name(a) && bare_name(b));
        if scoped || bare_name(cmd) {
            self.out.push(Seen::Lookup {
                places: exec.installed.clone(),
                dir: self.dir.clone(),
                name: cmd.to_owned(),
                launcher: name.to_owned(),
            });
        } else {
            let what = exec.remote.as_deref().unwrap_or("a version or source");
            self.out.push(Seen::Remote(format!("{name} {cmd} names {what} that is fetched from a registry")));
        }
    }

    fn initializer(&mut self, from: usize, name: &str, exec: &Exec, opts: &'a Options) {
        let (x, _) = self.operand(from, exec, opts);
        if x.is_empty() || (exec.templates.is_some() && names_path(x)) {
            return;
        }
        if let Some(host) = &exec.templates
            && x.split_once('/').is_some_and(|(a, b)| bare_name(a) && bare_name(b))
        {
            self.out.push(Seen::Remote(format!("{name} {x} fetches the template from {host} and runs it")));
            return;
        }
        let Some(init) = &exec.initializer else {
            return;
        };
        let (x, version) = match x.get(1..).and_then(|r| r.find('@')) {
            Some(i) => x.split_at(i + 1),
            None => (x, ""),
        };
        let pkg = init.package(x);
        if exec.always {
            self.out.push(Seen::Remote(format!("{name} fetches {pkg} from a registry and runs it")));
            return;
        }
        self.classify(&format!("{pkg}{version}"), name, exec);
    }

    /// A module launcher: a module named with one of its prefixes is fetched.
    fn module(&mut self, from: usize, name: &str, exec: &Exec, opts: &'a Options) {
        let (m, _) = self.operand(from, exec, opts);
        if !m.is_empty() && exec.fetches.iter().any(|p| m.starts_with(p.as_str())) {
            self.out.push(Seen::Remote(format!("{name} {m} fetches the module from a registry and runs it")));
        }
    }
}
