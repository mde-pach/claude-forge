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
use crate::line::{Call, Dir, SimpleCommand, Word, basename, is_option};
use crate::model::{Does, Exec, ExecTrait, Installed, OptionClass, Options, Presence, named};

enum Seen {
    /// Fetched: the detail.
    Remote(String),
    /// Fetched unless installed.
    Lookup {
        places: Vec<Installed>,
        dir: Dir,
        name: String,
        launcher: String,
    },
}

pub(super) fn decide(inputs: &Inputs<'_>) -> Option<String> {
    let ctx = inputs.ctx;
    for cmd in inputs.commands {
        if let Some(e) = cmd.effective()
            && cmd.words[e].dynamic
            && let Some(f) = dynamic_name(cmd, e, inputs)
        {
            return Some(f);
        }
        let mut seen = Vec::new();
        for &s in &cmd.positions {
            if !cmd.words[s].dynamic {
                at(inputs, cmd, s, &mut seen);
            }
        }
        for f in seen {
            match f {
                Seen::Remote(m) => return Some(m),
                Seen::Lookup {
                    places,
                    dir,
                    name,
                    launcher,
                } => {
                    let Dir::Known(d) = dir else {
                        return Some(format!(
                            "{launcher} {name} runs in a directory that is not known in advance, so whether {name} is installed there is unknown: give `cd` a literal path"
                        ));
                    };
                    if installed(&places, &d, &name, inputs) {
                        continue;
                    }
                    let first = places
                        .first()
                        .map(|i| i.path.replace("{name}", &name))
                        .unwrap_or_default();
                    let place = if d == ctx.root {
                        "in the repository root".to_owned()
                    } else {
                        format!("from {} up to the repository root", ctx.shown(&d))
                    };
                    return Some(format!(
                        "{name} is not installed where the command runs (no {first} {place}), so {launcher} would fetch it from a registry and run it"
                    ));
                }
            }
        }
    }
    None
}

/// Whether the line names a launcher somewhere: a launching command, followed (for one whose subcommands launch)
/// by one of those subcommands' first words.
fn names_launcher(inputs: &Inputs<'_>) -> bool {
    let words: Vec<&str> = inputs
        .line
        .text
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/')))
        .filter(|w| !w.is_empty())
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
        cmd.assigns
            .iter()
            .rev()
            .find(|(n, _)| n == v)
            .map(|(_, x)| x.as_str())
            .or_else(|| inputs.line.variable(v))
    });
    let found = match value {
        Some(v) => {
            let first = v.split_whitespace().next().unwrap_or("");
            inputs
                .models
                .get(basename(first))
                .is_some_and(|m| m.launches())
        }
        None => names_launcher(inputs),
    };
    found.then(|| format!("the command name {t} is expanded when the command runs, so what it runs cannot be checked"))
}

fn installed(places: &[Installed], start: &Path, name: &str, inputs: &Inputs<'_>) -> bool {
    let ctx = inputs.ctx;
    let mut d = start.to_path_buf();
    loop {
        let hit = places.iter().any(|i| {
            let p = d.join(i.path.replace("{name}", name));
            match i.presence {
                Presence::Executable => ctx.world.is_executable(&p),
                Presence::Exists => ctx.world.exists(&p),
            }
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
    let Some(call) = Call::at(inputs.models, &cmd.words, k, &cmd.dir, inputs.ctx.home) else {
        return;
    };
    let Some(exec) = call.exec() else { return };
    let mut l = Launch {
        w: &cmd.words,
        dir: call.dir.clone(),
        out,
    };
    match call.does() {
        Some(Does::Exec) if !exec.fetches.is_empty() => {
            l.module(call.rest, &call.name, exec, call.options())
        }
        Some(Does::Exec) => l.launcher(call.rest, &call.launcher(), exec, call.options()),
        Some(Does::Create) => l.initializer(call.rest, &call.typed, exec, call.options()),
        _ => {}
    }
}

struct Launch<'a, 'o> {
    w: &'a [Word],
    dir: Dir,
    out: &'o mut Vec<Seen>,
}

fn bare_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Launch<'_, '_> {
    fn t(&self, i: usize) -> &str {
        self.w.get(i).map_or("", |x| x.text.as_str())
    }

    fn launcher(&mut self, mut j: usize, name: &str, exec: &Exec, opts: &Options) {
        let n = self.w.len();
        let package = opts.of(OptionClass::Package);
        let mut pkg: Option<String> = None;
        let mut after_dashes = false;
        while j < n {
            let o = self.t(j).to_owned();
            if o == "--" {
                after_dashes = true;
                j += 1;
                break;
            }
            if !is_option(&o) {
                break;
            }
            if package.contains(&o) {
                pkg = Some(o);
                j += 1;
            } else if named(package, &o) {
                pkg = Some(o);
            } else if opts.takes_value(&o) {
                j += 1;
            }
            j += 1;
        }
        let cmd = self.t(j).to_owned();
        if exec.has(ExecTrait::LateOptions) && !after_dashes {
            for o in self.w.iter().skip(j + 1).map(|x| x.text.as_str()) {
                if o == "--" {
                    break;
                }
                let head = o.split('=').next().unwrap_or(o);
                if package.iter().any(|p| p == head) {
                    pkg = Some(o.to_owned());
                }
            }
        }
        if exec.has(ExecTrait::Always)
            || (exec.installed.is_empty() && !cmd.is_empty() && pkg.is_none())
        {
            let what = if cmd.is_empty() { "a package" } else { &cmd };
            self.out.push(Seen::Remote(format!(
                "{name} fetches {what} from a registry and runs it"
            )));
            return;
        }
        if let Some(p) = pkg {
            let p = p.split('=').next().unwrap_or(&p).to_owned();
            self.out.push(Seen::Remote(format!(
                "{name} {p} fetches a package from a registry and runs it"
            )));
            return;
        }
        if !cmd.is_empty() {
            self.classify(&cmd, name, exec);
        }
    }

    fn classify(&mut self, cmd: &str, name: &str, exec: &Exec) {
        if exec.has(ExecTrait::Paths) && cmd.starts_with(['.', '/', '~']) {
            return;
        }
        let scoped = exec.has(ExecTrait::Scoped)
            && cmd
                .strip_prefix('@')
                .and_then(|r| r.split_once('/'))
                .is_some_and(|(a, b)| bare_name(a) && bare_name(b));
        if scoped || bare_name(cmd) {
            self.out.push(Seen::Lookup {
                places: exec.installed.clone(),
                dir: self.dir.clone(),
                name: cmd.to_owned(),
                launcher: name.to_owned(),
            });
        } else {
            let what = exec.remote.as_deref().unwrap_or("a version or source");
            self.out.push(Seen::Remote(format!(
                "{name} {cmd} names {what} that is fetched from a registry"
            )));
        }
    }

    fn initializer(&mut self, mut j: usize, name: &str, exec: &Exec, opts: &Options) {
        let n = self.w.len();
        while j < n {
            let o = self.t(j);
            if o == "--" {
                j += 1;
                break;
            }
            if !is_option(o) {
                break;
            }
            if opts.takes_value(o) {
                j += 1;
            }
            j += 1;
        }
        if j >= n {
            return;
        }
        let mut x = self.t(j).to_owned();
        if exec.templates.is_some() && x.starts_with(['.', '/', '~']) {
            return;
        }
        if let Some(host) = &exec.templates
            && x.split_once('/')
                .is_some_and(|(a, b)| bare_name(a) && bare_name(b))
        {
            self.out.push(Seen::Remote(format!(
                "{name} {x} fetches the template from {host} and runs it"
            )));
            return;
        }
        let Some(init) = &exec.initializer else {
            return;
        };
        let mut version = String::new();
        if let Some(i) = x.get(1..).and_then(|r| r.find('@')).map(|i| i + 1) {
            version = x[i..].to_owned();
            x.truncate(i);
        }
        let pkg = if let Some(scope) = x.strip_prefix('@') {
            match scope.split_once('/') {
                None => init.scope.replace("{scope}", scope),
                Some((s, rest)) => init.scoped.replace("{scope}", s).replace("{name}", rest),
            }
        } else {
            init.name.replace("{name}", &x)
        };
        if exec.has(ExecTrait::Always) {
            self.out.push(Seen::Remote(format!(
                "{name} fetches {pkg} from a registry and runs it"
            )));
            return;
        }
        self.classify(&format!("{pkg}{version}"), name, exec);
    }

    /// A module launcher: a module named with one of its prefixes is fetched.
    fn module(&mut self, mut j: usize, name: &str, exec: &Exec, opts: &Options) {
        let n = self.w.len();
        while j < n {
            let o = self.t(j);
            if o == "--" {
                j += 1;
                break;
            }
            if !is_option(o) {
                break;
            }
            if opts.takes_value(o) && !self.t(j + 1).starts_with('-') {
                j += 1;
            }
            j += 1;
        }
        let m = self.t(j);
        if j < n && exec.fetches.iter().any(|p| m.starts_with(p.as_str())) {
            self.out.push(Seen::Remote(format!(
                "{name} {m} fetches the module from a registry and runs it"
            )));
        }
    }
}
