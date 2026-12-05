//! Runners: commands that run another command named in their arguments (`npx prisma …`,
//! `uv run alembic …`, `python manage.py …`). The word where that command starts is a command
//! position too, so `bunx prisma migrate reset` is matched as `prisma migrate reset`. And
//! interpreters: whether a command runs its program from stdin, as its grammar's `stdin` says.

use forge_packs::cli::{Commands, Does};

use crate::grammar::{Call, command_after};
use crate::parse::{Dir, Word, basename};

/// The index of the command a runner at `e` runs, if `words[e]` is one: a command or subcommand
/// that runs (`does: run`) or launches (`does: exec`, not a module launcher) the command after its
/// options, or a project binary in a subcommand's place (`bins`), as its grammar says (§9.7).
pub fn inner(grammar: &Commands, words: &[Word], e: usize) -> Option<usize> {
    let call = Call::at(grammar, words, e, &Dir::Unknown, None)?;
    match call.does() {
        Some(Does::Run) => command_after(words, call.at, call.options()),
        Some(Does::Exec) if call.exec().is_none_or(|x| x.fetches.is_empty()) => {
            command_after(words, call.at, call.options())
        }
        None if call.runs_binary(words) => Some(call.at),
        _ => None,
    }
}

/// Whether the command at `words[p]` runs what it reads on stdin as its program, as its grammar's
/// `stdin` says (§9.7): an interpreter given no script (a positional word) and no inline program,
/// or told to read it (`-`, an option of `reads`). A command whose grammar has no `stdin` (or
/// with no grammar) is taken to run it.
pub fn runs_stdin(grammar: &Commands, words: &[Word], p: usize) -> bool {
    let Some(cli) = grammar.get(basename(&words[p].text)) else {
        return true;
    };
    let Some(s) = &cli.stdin else {
        return true;
    };
    let has = |list: &[String], o: &str| list.iter().any(|x| x == o);
    let plus = s.plus_options();
    let mut rest = words[p + 1..].iter().map(|w| w.text.as_str()).peekable();
    let mut before = false;
    while let Some(w) = rest.next() {
        if w == "-" {
            return true;
        }
        // after `--`, the first word is the script
        if w == "--" {
            return rest.peek().is_none();
        }
        if w.starts_with("--") {
            let o = w.split_once('=').map_or(w, |(o, _)| o);
            if has(&s.program, o) {
                return false;
            }
            if has(&s.reads, o) {
                return true;
            }
            if has(&s.value, w) {
                rest.next();
            }
            continue;
        }
        let short = w
            .strip_prefix('-')
            .or_else(|| w.strip_prefix('+').filter(|_| plus))
            .filter(|l| !l.is_empty());
        if let Some(letters) = short {
            if has(&s.value, w) {
                rest.next();
                continue;
            }
            let sign = &w[..1];
            let opts: Vec<String> = if s.clusters {
                letters.chars().map(|c| format!("{sign}{c}")).collect()
            } else {
                letters
                    .chars()
                    .next()
                    .map(|c| format!("{sign}{c}"))
                    .into_iter()
                    .collect()
            };
            if opts.iter().any(|o| has(&s.program, o)) {
                return false;
            }
            if opts.iter().any(|o| has(&s.reads, o)) {
                return true;
            }
            continue;
        }
        if plus && w.starts_with('+') {
            continue;
        }
        // a word that may come before the script, once (`bun run -`)
        if !before && has(&s.before, w) {
            before = true;
            continue;
        }
        // a script file (or a subcommand)
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs_with(grammar: &Commands, line: &str) -> bool {
        let words: Vec<Word> = line.split(' ').map(Word::plain).collect();
        runs_stdin(grammar, &words, 0)
    }

    fn runs(line: &str) -> bool {
        runs_with(&Commands::builtin(), line)
    }

    #[test]
    fn what_reads_its_program_from_stdin() {
        for yes in [
            "bash",
            "sh -s -- --yes",
            "bash -x",
            "bash -",
            "python3",
            "python3 -",
            "python3 -u",
            "node",
            "node -",
            "bun run -",
            "zsh -o pipefail",
            "jq",
        ] {
            assert!(runs(yes), "{yes}");
        }
        for no in [
            "python3 -m json.tool",
            "python3 -c print(1)",
            "python -W ignore script.py",
            "node -e console.log(1)",
            "node --eval x",
            "node -p 1",
            "bash -c cat",
            "bash -ec cat",
            "bash install.sh",
            "node script.js",
            "bun x",
        ] {
            assert!(!runs(no), "{no}");
        }
    }

    /// The grammar additions (§9.7 `stdin`), on the built-in grammars: `+o` takes a value like
    /// `-o`, `--x=v` is `--x`, versioned names, `nodejs`, the other shells.
    #[test]
    fn the_built_in_interpreters_stdin_grammars() {
        for yes in [
            "bash +o pipefail",
            "bash -O extglob",
            "zsh +O x",
            "fish",
            "mksh -x",
            "python3.12",
            "pypy3 -u",
            "nodejs",
            "deno run -",
            "bash --rcfile x",
            "sudo",
        ] {
            assert!(runs(yes), "{yes}");
        }
        for no in [
            "bash +o pipefail script.sh",
            "node --print=1",
            "node --eval=x",
            "fish --command=ls",
            "ash -c ls",
            "deno run x.ts",
            "bun run x.ts",
            "bun run run",
            "python3.12 -mjson.tool",
            "node -pe 1",
        ] {
            assert!(!runs(no), "{no}");
        }
    }

    /// A project adapter's `stdin`: short options clustered or not, `+` options, `reads`,
    /// `before`; a grammar without `stdin` runs what it reads.
    #[test]
    fn a_grammars_stdin_section() {
        use forge_packs::cli::{Cli, Stdin};
        let stdin = |clusters: bool| Stdin {
            value: vec!["-o".into(), "+o".into(), "--file".into()],
            program: vec!["-c".into(), "--exec".into()],
            reads: vec!["-s".into(), "+s".into()],
            clusters,
            before: vec!["go".into()],
        };
        let g = Commands::with_local(
            [
                (
                    "acme".to_string(),
                    Some(Cli {
                        stdin: Some(stdin(true)),
                        ..Cli::default()
                    }),
                ),
                (
                    "beta".to_string(),
                    Some(Cli {
                        stdin: Some(stdin(false)),
                        ..Cli::default()
                    }),
                ),
                ("gamma".to_string(), Some(Cli::default())),
                // a project adapter taking bash's grammar away: bash is then any command
                ("bash".to_string(), None),
            ]
            .into_iter()
            .collect(),
        );
        let r = |line: &str| runs_with(&g, line);
        // clusters: each letter is an option
        assert!(!r("acme -xc"));
        assert!(r("acme -xs script"));
        assert!(!r("acme -sc"));
        assert!(r("acme +s x"));
        assert!(r("acme -o -c"));
        assert!(r("acme +o x"));
        assert!(r("acme +x"));
        assert!(!r("acme --exec=x"));
        assert!(r("acme --file x"));
        assert!(r("acme go"));
        assert!(!r("acme go go"));
        assert!(!r("acme go x"));
        assert!(r("acme go -"));
        assert!(!r("acme -- x"));
        assert!(r("acme --"));
        // no clusters: the first letter is the option, the rest its value
        assert!(r("beta -xc"));
        assert!(!r("beta -cx"));
        assert!(r("beta -sx -c"));
        // a grammar without stdin, and no grammar at all
        assert!(r("gamma script"));
        assert!(r("bash script.sh"));
        assert!(r("zeta -c x"));
    }
}
