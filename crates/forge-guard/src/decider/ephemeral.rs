//! `ephemeral-exec` (spec 04.112): a package launcher that would download what it runs, as the command models'
//! `does: exec | create` and `downloads`, and their ecosystem, say.
//!
//! Found: a launcher that always downloads; one given a `<package>` option before the command name (after it too with
//! `options_anywhere`, up to `--`); a spec that is not a name (`name@version`, a URL; `name` and `@scope/name` are, and
//! a path runs a local file where the operand is a `<program>`); a command installed nowhere from the directory it
//! runs in up to the repository root. A `create` runs the package its ecosystem says, judged the same way. A launcher
//! of modules is found on a module its `downloads` match. A command name expanded at run time is found when its
//! variable holds a launcher, or when its value is unknown and the line names one. Every command position is judged.

use forge_core::relpath::name_of;
use std::path::Path;

use forge_packs::ProgramPlace;

use super::Inputs;
use crate::line::args::{self, Arg};
use crate::line::{Call, Dir, SimpleCommand, Word, names_path};
use crate::model::{Command, Does, Downloads, OptionKind};

enum Seen<'a> {
    /// Fetched: the detail.
    Remote(String),
    /// Fetched unless the program `name` of `model`'s ecosystem is installed.
    Lookup { model: &'a Command, dir: Dir, name: String, launcher: String },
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
fn finding(seen: Seen<'_>, inputs: &Inputs<'_>) -> Option<String> {
    let ctx = inputs.ctx;
    let (model, dir, name, launcher) = match seen {
        Seen::Remote(m) => return Some(m),
        Seen::Lookup { model, dir, name, launcher } => (model, dir, name, launcher),
    };
    let Dir::Known(d) = dir else {
        return Some(format!(
            "{launcher} {name} runs in a directory that is not known in advance, so whether {name} is installed there is unknown: give `cd` a literal path"
        ));
    };
    let places = inputs.models.program_places(model, &name);
    if installed(&places, &d, inputs) {
        return None;
    }
    let first = places.first().map(|p| p.path.as_str()).unwrap_or_default();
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
        let Some(m) = inputs.models.get(name_of(w)) else {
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
            inputs.models.get(name_of(first)).is_some_and(|m| m.launches())
        }
        None => names_launcher(inputs),
    };
    found.then(|| format!("the command name {t} is expanded when the command runs, so what it runs cannot be checked"))
}

/// Whether a program is at one of its `places`, from `start` up to the repository root.
fn installed(places: &[ProgramPlace], start: &Path, inputs: &Inputs<'_>) -> bool {
    let ctx = inputs.ctx;
    let mut d = start.to_path_buf();
    loop {
        let hit = places.iter().any(|i| {
            let p = d.join(&i.path);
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

fn at<'a>(inputs: &Inputs<'a>, cmd: &'a SimpleCommand, k: usize, out: &mut Vec<Seen<'a>>) {
    let Some(call) = Call::at(inputs.models, &cmd.words, k) else {
        return;
    };
    let dir = call.runs_in(&cmd.words, cmd.dirs.likely(), inputs.ctx.home);
    let mut l = Launch { w: &cmd.words, dir, call: &call, inputs, out };
    match call.does() {
        Some(Does::Exec) if call.runs_modules() => l.module(),
        Some(Does::Exec) => l.launcher(),
        Some(Does::Create) => l.initializer(),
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
    call: &'o Call<'a>,
    inputs: &'o Inputs<'a>,
    out: &'o mut Vec<Seen<'a>>,
}

fn bare_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Whether `s` is a package's name: `name` or `@scope/name`.
fn package_name(s: &str) -> bool {
    bare_name(s)
        || s.strip_prefix('@').and_then(|r| r.split_once('/')).is_some_and(|(a, b)| bare_name(a) && bare_name(b))
}

impl<'a> Launch<'a, '_> {
    /// The word its options lead to (the one after a `--` too), and the last `<package>` option before it, or after it
    /// up to a `--` with `options_anywhere`.
    fn operand(&self) -> (&'a str, Option<&'a str>) {
        let anywhere = self.call.subcommand().is_some_and(|s| s.options_anywhere);
        let mut package = None;
        let mut operand = None;
        for arg in args::tokens(self.w, self.call.rest, self.call.vocabulary()) {
            match arg {
                Arg::Opt(o) if o.is(self.call.options(), OptionKind::Package) => package = Some(o.name),
                Arg::End(i) => {
                    operand = operand.or(Some(i + 1));
                    break;
                }
                Arg::Positional(i) if operand.is_none() => {
                    operand = Some(i);
                    if !anywhere {
                        break;
                    }
                }
                Arg::Opt(_) | Arg::Positional(_) => {}
            }
        }
        (operand.and_then(|i| self.w.get(i)).map_or("", |w| w.text.as_str()), package)
    }

    /// Whether it downloads whatever it is given: it says so, or nothing says where a program is installed.
    fn always(&self, name: &str) -> bool {
        matches!(self.call.downloads(), Some(Downloads::Always(_)))
            || !name.is_empty() && self.inputs.models.program_places(self.call.model, name).is_empty()
    }

    fn launcher(&mut self) {
        let name = self.call.launcher();
        let (cmd, pkg) = self.operand();
        if self.always(cmd) {
            let what = if cmd.is_empty() { "a package" } else { cmd };
            self.out.push(Seen::Remote(format!("{name} fetches {what} from a registry and runs it")));
        } else if let Some(p) = pkg {
            self.out.push(Seen::Remote(format!("{name} {p} fetches a package from a registry and runs it")));
        } else if !cmd.is_empty() && !self.local(cmd) {
            self.lookup(cmd, cmd, name);
        }
    }

    /// Whether `word` runs a local file.
    fn local(&self, word: &str) -> bool {
        self.call.operands().program() && names_path(word)
    }

    /// The package `spec`, given as `written`, fetched by `launcher` unless it is a name and installed.
    fn lookup(&mut self, spec: &str, written: &str, launcher: String) {
        self.out.push(if package_name(spec) {
            Seen::Lookup { model: self.call.model, dir: self.dir.clone(), name: spec.to_owned(), launcher }
        } else {
            Seen::Remote(format!("{launcher} {written} names a version or a source that is fetched and run"))
        });
    }

    fn initializer(&mut self) {
        let name = self.call.typed.clone();
        let (x, _) = self.operand();
        if x.is_empty() || self.local(x) {
            return;
        }
        let (bare, version) = match x.get(1..).and_then(|r| r.find('@')) {
            Some(i) => x.split_at(i + 1),
            None => (x, ""),
        };
        let Some(package) = self.inputs.models.initializer(self.call.model, bare) else {
            return;
        };
        if self.always(&package) {
            self.out.push(Seen::Remote(format!("{name} fetches {package} from a registry and runs it")));
        } else {
            self.lookup(&format!("{package}{version}"), x, name);
        }
    }

    /// A launcher of modules: a module its `downloads` match is fetched.
    fn module(&mut self) {
        let (m, _) = self.operand();
        if self.call.downloads().is_some_and(|d| d.module(m)) {
            let name = &self.call.name;
            self.out.push(Seen::Remote(format!("{name} {m} fetches the module from a registry and runs it")));
        }
    }
}
