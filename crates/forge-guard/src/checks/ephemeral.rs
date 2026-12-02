//! `ephemeral-exec`: a package launcher that would fetch what it runs from a registry, as the
//! commands' grammars say (§9.7: `does: exec` and `create`, and their `exec`).
//!
//! Flagged: a launcher that always fetches (`pnpm dlx`, `pnpx`, `yarn dlx`, `pipx run`); one
//! given a `package` option before the command name (`npx -p`, `uvx --from`), a spec that is not
//! a bare name (`name@version`, a URL, `user/repo`; a scoped `@scope/name` is a name where the
//! launcher's `scoped` says so, a path runs a local file where its `paths` says so), or a command
//! installed in none of its `installed` places (`node_modules/.bin/<name>`, `.venv/bin/<name>`),
//! from the directory it runs in up to the repository root. Only options before the command name
//! belong to the launcher (`npx tsc --noEmit -p tsconfig.json` runs tsc's `-p`), unless it reads
//! `late_options` up to `--` (`npm exec`). The command's options before its subcommand are
//! skipped, its `dir` options move the directory (`npm --prefix`, `pnpm -C`). A `create` runs an
//! `initializer` package (`create-<name>`, `@scope/create`, `@scope/create-x`), judged as the
//! launcher would, or always fetched; with `templates`, a `user/repo` is a template of that host (GitHub). A
//! module launcher (`fetches`: `deno run`) is flagged on a module named with one of its prefixes
//! (`npm:`, `jsr:`, a URL). A command name expanded at run time is flagged when the variable
//! holds a launcher (`N=npx; $N cowsay`), or when its value is unknown and the command line names
//! one.
//!
//! Every command position is checked: `uv run npx cowsay` is `npx cowsay`.

use std::path::Path;

use forge_packs::cli::{Cli, Does, Exec, Installed, Options};

use crate::ctx::GuardCtx;
use crate::grammar::{Call, is_option};
use crate::parse::{Dir, Parsed, SimpleCommand, Word, basename};

enum Found {
    Remote(String),
    /// Fetched unless installed: (where, where it runs, the name, the launcher).
    Lookup(Vec<Installed>, Dir, String, String),
}

/// Whether a command launches packages: itself, or one of its subcommands.
fn launches(cli: &Cli) -> bool {
    let l = |d: Option<Does>| matches!(d, Some(Does::Exec | Does::Create));
    l(cli.does) || cli.subcommands.iter().any(|s| l(s.does))
}

/// Whether the command line names a launcher somewhere: a launching command, followed (for one
/// whose subcommands launch) by one of those subcommands' first words.
fn names_launcher(parsed: &Parsed, raw: &str) -> bool {
    let words: Vec<&str> = raw
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/')))
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().enumerate().any(|(i, w)| {
        let Some(cli) = parsed.grammar.get(basename(w)) else {
            return false;
        };
        if matches!(cli.does, Some(Does::Exec | Does::Create)) {
            return true;
        }
        let subs: Vec<&str> = cli
            .subcommands
            .iter()
            .filter(|s| matches!(s.does, Some(Does::Exec | Does::Create)))
            .flat_map(|s| s.sub.iter().filter_map(|n| n.split(' ').next()))
            .collect();
        words[i + 1..].iter().any(|x| subs.contains(x))
    })
}

/// The finding for the first launcher of `parsed` that would fetch what it runs.
pub fn check(parsed: &Parsed, raw: &str, ctx: &GuardCtx) -> Option<String> {
    for cmd in &parsed.commands {
        if let Some(e) = cmd.effective()
            && cmd.words[e].dynamic
            && let Some(f) = dynamic_name(cmd, e, parsed, raw)
        {
            return Some(f);
        }
        let mut found = Vec::new();
        for &s in &cmd.starts {
            if cmd.words[s].dynamic {
                continue;
            }
            at(parsed, cmd, s, ctx, &mut found);
        }
        for f in found {
            match f {
                Found::Remote(m) => return Some(m),
                Found::Lookup(places, dir, name, launcher) => {
                    let Dir::Known(d) = dir else {
                        return Some(format!(
                            "{launcher} {name} runs in a directory that is not known in advance, so whether {name} is installed there is unknown: give `cd` a literal path"
                        ));
                    };
                    if installed(&places, &d, &name, ctx) {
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

fn dynamic_name(cmd: &SimpleCommand, e: usize, parsed: &Parsed, raw: &str) -> Option<String> {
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
            .or_else(|| parsed.variable(v))
    });
    let flagged = match value {
        Some(v) => {
            let first = v.split_whitespace().next().unwrap_or("");
            parsed
                .grammar
                .get(basename(first))
                .is_some_and(|c| launches(&c))
        }
        None => names_launcher(parsed, raw),
    };
    flagged.then(|| {
        format!("the command name {t} is expanded when the command runs, so what it runs cannot be checked")
    })
}

fn installed(places: &[Installed], start: &Path, name: &str, ctx: &GuardCtx) -> bool {
    let mut d = start.to_path_buf();
    loop {
        let hit = places.iter().any(|i| {
            let p = d.join(i.path.replace("{name}", name));
            if i.executable {
                ctx.lookup.is_executable(&p)
            } else {
                ctx.lookup.exists(&p)
            }
        });
        if hit {
            return true;
        }
        if d == ctx.root || ctx.lookup.exists(&d.join(".git")) || !d.pop() {
            return false;
        }
    }
}

fn at(parsed: &Parsed, cmd: &SimpleCommand, k: usize, ctx: &GuardCtx, out: &mut Vec<Found>) {
    let Some(call) = Call::at(
        &parsed.grammar,
        &cmd.words,
        k,
        &cmd.dir,
        ctx.home.as_deref(),
    ) else {
        return;
    };
    let Some(exec) = call.exec() else { return };
    let mut l = Launch {
        w: &cmd.words,
        ld: call.dir.clone(),
        out,
    };
    match call.does() {
        Some(Does::Exec) if !exec.fetches.is_empty() => {
            l.module(call.at, &call.name, exec, call.options())
        }
        Some(Does::Exec) => l.launcher(call.at, &call.launcher(), exec, call.options()),
        Some(Does::Create) => l.initializer(call.at, &call.typed, exec, call.options()),
        _ => {}
    }
}

struct Launch<'a, 'o> {
    w: &'a [Word],
    ld: Dir,
    out: &'o mut Vec<Found>,
}

fn bare_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Whether `o` is one of `list`, or `--x=…` for a long one.
fn one_of(list: &[String], o: &str) -> bool {
    list.iter().any(|p| {
        p == o
            || (p.starts_with("--")
                && o.strip_prefix(p.as_str())
                    .is_some_and(|r| r.starts_with('=')))
    })
}

impl Launch<'_, '_> {
    fn t(&self, i: usize) -> &str {
        self.w.get(i).map(|x| x.text.as_str()).unwrap_or("")
    }

    fn launcher(&mut self, mut j: usize, name: &str, exec: &Exec, opts: &Options) {
        let n = self.w.len();
        let mut pkg: Option<String> = None;
        let mut dd = false;
        while j < n {
            let o = self.t(j).to_owned();
            if o == "--" {
                dd = true;
                j += 1;
                break;
            }
            if !o.starts_with('-') || o == "-" {
                break;
            }
            if opts.package.contains(&o) {
                pkg = Some(o);
                j += 1;
            } else if one_of(&opts.package, &o) {
                pkg = Some(o);
            } else if opts.takes_value(&o) {
                j += 1;
            }
            j += 1;
        }
        let cmd = self.t(j).to_owned();
        if exec.late_options && !dd {
            for o in self.w.iter().skip(j + 1).map(|x| x.text.as_str()) {
                if o == "--" {
                    break;
                }
                let head = o.split('=').next().unwrap_or(o);
                if opts.package.iter().any(|p| p == head) {
                    pkg = Some(o.to_owned());
                }
            }
        }
        if exec.always || (exec.installed.is_empty() && !cmd.is_empty() && pkg.is_none()) {
            let what = if cmd.is_empty() { "a package" } else { &cmd };
            self.out.push(Found::Remote(format!(
                "{name} fetches {what} from a registry and runs it"
            )));
            return;
        }
        if let Some(p) = pkg {
            let p = p.split('=').next().unwrap_or(&p).to_owned();
            self.out.push(Found::Remote(format!(
                "{name} {p} fetches a package from a registry and runs it"
            )));
            return;
        }
        if cmd.is_empty() {
            return;
        }
        self.classify(&cmd, name, exec);
    }

    fn classify(&mut self, cmd: &str, name: &str, exec: &Exec) {
        if exec.paths && cmd.starts_with(['.', '/', '~']) {
            return;
        }
        let scoped = exec.scoped
            && cmd
                .strip_prefix('@')
                .and_then(|r| r.split_once('/'))
                .is_some_and(|(a, b)| bare_name(a) && bare_name(b));
        if scoped || bare_name(cmd) {
            self.out.push(Found::Lookup(
                exec.installed.clone(),
                self.ld.clone(),
                cmd.to_owned(),
                name.to_owned(),
            ));
        } else {
            let what = exec.remote.as_deref().unwrap_or("a version or source");
            self.out.push(Found::Remote(format!(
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
            self.out.push(Found::Remote(format!(
                "{name} {x} fetches the template from {host} and runs it"
            )));
            return;
        }
        let Some(init) = &exec.initializer else {
            return;
        };
        let mut v = String::new();
        if let Some(i) = x[1.min(x.len())..].find('@').map(|i| i + 1) {
            v = x[i..].to_owned();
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
        if exec.always {
            self.out.push(Found::Remote(format!(
                "{name} fetches {pkg} from a registry and runs it"
            )));
            return;
        }
        self.classify(&format!("{pkg}{v}"), name, exec);
    }

    /// A module launcher (`deno run`): a module named with one of its prefixes is fetched.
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
            self.out.push(Found::Remote(format!(
                "{name} {m} fetches the module from a registry and runs it"
            )));
        }
    }
}
