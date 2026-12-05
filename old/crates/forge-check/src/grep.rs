//! grep targets: a POSIX extended regular expression matched line by line (`grep -E`, `-iE`
//! with `ignore_case`), for text ast-grep does not parse (config files, comments); or the
//! patterns its table renders (§6.2), each with its own finding.
//!
//! Patterns are POSIX EREs; they are translated to the `regex` crate's syntax, which differs
//! inside bracket expressions (`[`, `\`, `&&`, `--`, `~~` are literal in POSIX).

use std::path::Path;

use forge_packs::model::{GrepTarget, Rule, Target};
use regex::{Regex, RegexBuilder};

use crate::scope::{Roles, RuleScope};

/// A POSIX ERE in the `regex` crate's syntax.
pub fn ere_to_regex(ere: &str) -> String {
    let c: Vec<char> = ere.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' if i + 1 < c.len() => {
                out.push('\\');
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            '[' => {
                // a bracket expression: up to the first `]` that is not its first member
                let mut j = i + 1;
                let mut body = String::from("[");
                if j < c.len() && c[j] == '^' {
                    body.push('^');
                    j += 1;
                }
                let mut first = true;
                let mut closed = false;
                while j < c.len() {
                    let ch = c[j];
                    if ch == ']' && !first {
                        closed = true;
                        break;
                    }
                    if ch == '[' && j + 1 < c.len() && c[j + 1] == ':' {
                        // a character class: [:space:]
                        if let Some(end) = (j + 2..c.len().saturating_sub(1))
                            .find(|&k| c[k] == ':' && c[k + 1] == ']')
                        {
                            body.extend(&c[j..end + 2]);
                            j = end + 2;
                            first = false;
                            continue;
                        }
                    }
                    match ch {
                        '[' | ']' | '\\' | '&' | '~' => {
                            body.push('\\');
                            body.push(ch);
                        }
                        '-' => {
                            // a range when between two members, else literal
                            let at_end = j + 1 < c.len() && c[j + 1] == ']';
                            if first || at_end {
                                body.push_str("\\-");
                            } else {
                                body.push('-');
                            }
                        }
                        _ => body.push(ch),
                    }
                    first = false;
                    j += 1;
                }
                if closed {
                    body.push(']');
                    out.push_str(&body);
                    i = j + 1;
                } else {
                    out.push_str("\\[");
                    i += 1;
                }
                continue;
            }
            '{' => {
                // an interval (`{2}`, `{1,3}`) stays; any other brace is literal
                let rest: String = c[i..].iter().collect();
                static INTERVAL: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
                    Regex::new(r"^\{[0-9]+(,[0-9]*)?\}").expect("regex")
                });
                match INTERVAL.find(&rest) {
                    Some(m) if !out.is_empty() => {
                        out.push_str(m.as_str());
                        i += m.as_str().chars().count();
                        continue;
                    }
                    _ => out.push_str("\\{"),
                }
            }
            '}' => out.push_str("\\}"),
            ch => out.push(ch),
        }
        i += 1;
    }
    out
}

/// One compiled pattern of a grep target: its finding (none: the rule's description), an
/// allowlist (`unless`: a match whose group is one of these, or matches this, is not a
/// finding), and with records the group whose line the finding is at.
pub struct GrepPattern {
    pub regex: Regex,
    pub says: Option<String>,
    pub unless: Option<(usize, std::collections::HashSet<String>)>,
    pub unless_matches: Option<(usize, Regex)>,
    pub at: Option<usize>,
}

/// A record syntax (the builtin data `records`, §6.2), compiled.
pub struct RecordSyntax {
    continued: Regex,
    comment: Regex,
    head: Regex,
    stage: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordData {
    continued: String,
    comment: String,
    head: String,
    #[serde(default)]
    stage: Option<String>,
}

/// One record: its text (continuations joined by a space, comment lines left out), and where
/// each of its lines starts in it.
struct Record {
    text: String,
    /// (1-based line, offset in `text`, the line's text as joined)
    parts: Vec<(u32, usize, String)>,
}

impl Record {
    /// The line of the text at `offset`.
    fn line_at(&self, offset: usize) -> u32 {
        self.parts
            .iter()
            .rev()
            .find(|(_, o, _)| *o <= offset)
            .or(self.parts.first())
            .map_or(1, |(n, _, _)| *n)
    }

    /// The first of its lines, from line `from` on, holding `needle` (whitespace-separated words,
    /// in a row); its first line when none does.
    fn line_of(&self, needle: &[&str], from: u32) -> u32 {
        self.parts
            .iter()
            .filter(|(n, _, _)| *n >= from)
            .find(|(_, _, t)| {
                let w: Vec<&str> = t.split_whitespace().collect();
                !needle.is_empty() && w.windows(needle.len()).any(|x| x == needle)
            })
            .or(self.parts.first())
            .map_or(1, |(n, _, _)| *n)
    }
}

impl RecordSyntax {
    fn records(&self, text: &str) -> Vec<Record> {
        let mut out = Vec::new();
        let mut cur: Option<Record> = None;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let n = i as u32 + 1;
            let comment = self.comment.is_match(line);
            match &cur {
                None if comment || line.trim().is_empty() => continue,
                Some(_) if comment => continue,
                _ => {}
            }
            let mut r = cur.take().unwrap_or(Record {
                text: String::new(),
                parts: Vec::new(),
            });
            let at = r.text.len();
            if let Some(m) = self.continued.find(line) {
                r.text.push_str(&line[..m.start()]);
                r.text.push(' ');
                r.parts.push((n, at, line[..m.start()].to_string()));
                cur = Some(r);
                continue;
            }
            r.text.push_str(line);
            r.parts.push((n, at, line.to_string()));
            if !r.text.is_empty() {
                out.push(r);
            }
        }
        out.extend(cur.filter(|r| !r.text.is_empty()));
        out
    }
}

/// What a records target asks besides its patterns: the keys, the record before, the installs.
struct Records {
    syntax: RecordSyntax,
    keys: Vec<String>,
    after: Option<(Vec<String>, Regex)>,
    installs: Option<forge_packs::model::RecordInstalls>,
}

/// A compiled grep target.
pub struct GrepRule {
    pub rule: Rule,
    pub target: GrepTarget,
    /// Its pattern, or the patterns rendered from its table (§6.2): those with the rule's own
    /// finding and no allowlist are one alternation.
    pub patterns: Vec<GrepPattern>,
    pub scope: RuleScope,
    records: Option<Records>,
}

/// Compiles a grep target; `root`: the repository whose builtin data `records` it reads.
pub fn compile(
    rule: &Rule,
    target: &GrepTarget,
    roles: &Roles,
    dirs: Option<&[String]>,
    root: Option<&Path>,
) -> Result<GrepRule, String> {
    let build = |ere: &str| {
        RegexBuilder::new(ere)
            .case_insensitive(target.ignore_case == Some(true))
            .build()
            .map_err(|e| format!("{}: grep pattern: {e}", rule.id))
    };
    let mut patterns = Vec::new();
    if target.patterns.is_none() && target.installs.is_none() {
        patterns.push(GrepPattern {
            regex: build(&ere_to_regex(&target.pattern))?,
            says: None,
            unless: None,
            unless_matches: None,
            at: None,
        });
    } else {
        // the rendered patterns of one finding with no allowlist and no group in it: one regex
        let mut plain: Vec<(Option<&str>, Vec<String>)> = Vec::new();
        for p in &target.rendered {
            let grouped = p.unless.is_some()
                || p.unless_matches.is_some()
                || p.at.is_some()
                || target.records.is_some()
                || p.says.as_deref().is_some_and(|s| GROUP_REF.is_match(s));
            if grouped {
                patterns.push(GrepPattern {
                    regex: build(&ere_to_regex(&p.pattern))?,
                    says: p.says.clone(),
                    unless: p
                        .unless
                        .as_ref()
                        .map(|(g, cells)| (*g, cells.iter().cloned().collect())),
                    unless_matches: match &p.unless_matches {
                        Some((g, m)) => Some((*g, build(&ere_to_regex(m))?)),
                        None => None,
                    },
                    at: p.at,
                });
                continue;
            }
            let re = format!("(?:{})", ere_to_regex(&p.pattern));
            match plain.iter_mut().find(|(s, _)| *s == p.says.as_deref()) {
                Some((_, res)) => res.push(re),
                None => plain.push((p.says.as_deref(), vec![re])),
            }
        }
        for (says, res) in plain {
            patterns.push(GrepPattern {
                regex: build(&res.join("|"))?,
                says: says.map(str::to_string),
                unless: None,
                unless_matches: None,
                at: None,
            });
        }
    }
    let records = match &target.records {
        None => None,
        Some(name) => {
            let d: RecordData = forge_packs::builtin_data::entry("records", name, root)
                .map_err(|e| format!("{}: builtin data records: {e}", rule.id))?
                .ok_or_else(|| {
                    format!(
                        "{}: no record syntax {name:?} in the builtin data (builtins/records.yaml)",
                        rule.id
                    )
                })?;
            let re = |x: &str| {
                Regex::new(x).map_err(|e| format!("{}: builtin data records: {e}", rule.id))
            };
            let up = |v: &[String]| v.iter().map(|k| k.to_uppercase()).collect::<Vec<_>>();
            Some(Records {
                syntax: RecordSyntax {
                    continued: re(&d.continued)?,
                    comment: re(&d.comment)?,
                    head: re(&d.head)?,
                    stage: d.stage.map(|s| s.to_uppercase()),
                },
                keys: up(&target.key),
                after: match &target.after {
                    Some(a) => Some((up(&a.key), build(&ere_to_regex(&a.pattern))?)),
                    None => None,
                },
                installs: target.installs.clone(),
            })
        }
    };
    Ok(GrepRule {
        rule: rule.clone(),
        target: target.clone(),
        patterns,
        scope: RuleScope::new(rule, roles, dirs, None),
        records,
    })
}

static GROUP_REF: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"\{[0-9]+\}").expect("regex"));

pub fn target_of(rule: &Rule) -> Option<&GrepTarget> {
    rule.enforce.iter().find_map(|t| match t {
        Target::Grep(g) => Some(g),
        _ => None,
    })
}

impl GrepPattern {
    fn grouped(&self) -> bool {
        self.unless.is_some()
            || self.unless_matches.is_some()
            || self.says.as_deref().is_some_and(|s| GROUP_REF.is_match(s))
    }

    /// Its matches in `text` that are findings: where each starts (its `at` group's start), and
    /// its finding.
    fn matches(&self, text: &str) -> Vec<(usize, Option<String>)> {
        let mut out = Vec::new();
        for c in self.regex.captures_iter(text) {
            if let Some((g, cells)) = &self.unless
                && c.get(*g).is_some_and(|m| cells.contains(m.as_str()))
            {
                continue;
            }
            if let Some((g, re)) = &self.unless_matches
                && c.get(*g).is_some_and(|m| re.is_match(m.as_str()))
            {
                continue;
            }
            let says = self.says.as_deref().map(|s| {
                GROUP_REF
                    .replace_all(s, |r: &regex::Captures| {
                        let n: usize = r[0][1..r[0].len() - 1].parse().unwrap_or(0);
                        c.get(n).map_or("", |m| m.as_str()).to_string()
                    })
                    .into_owned()
            });
            let at = self
                .at
                .and_then(|g| c.get(g))
                .or_else(|| c.get(0))
                .map_or(0, |m| m.start());
            out.push((at, says));
        }
        out
    }

    /// The findings of a line: none, the pattern's finding, or (with groups in it or an
    /// allowlist) one per distinct finding of its matches.
    fn on_line(&self, line: &str, out: &mut Vec<Option<String>>) {
        if !self.grouped() {
            if self.regex.is_match(line) && !out.contains(&self.says) {
                out.push(self.says.clone());
            }
            return;
        }
        for (_, says) in self.matches(line) {
            if !out.contains(&says) {
                out.push(says);
            }
        }
    }
}

impl GrepRule {
    /// The findings, by 1-based line: the pattern's own (`None`: the rule's description).
    pub fn findings(&self, text: &str) -> Vec<(u32, Option<String>)> {
        if let Some(r) = &self.records {
            return self.record_findings(r, text);
        }
        let mut out = Vec::new();
        for (i, l) in text.lines().enumerate() {
            let mut on = Vec::new();
            for p in &self.patterns {
                p.on_line(l, &mut on);
            }
            out.extend(on.into_iter().map(|s| (i as u32 + 1, s)));
        }
        out
    }

    /// With records: each record of its keys (after the record `after` says, in its stage), its
    /// body read by the patterns, or its commands by the installs.
    fn record_findings(&self, r: &Records, text: &str) -> Vec<(u32, Option<String>)> {
        let mut out: Vec<(u32, Option<String>)> = Vec::new();
        let mut seen = false;
        for rec in r.syntax.records(text) {
            let head = r.syntax.head.captures(&rec.text);
            let key = head
                .as_ref()
                .and_then(|c| c.get(1))
                .map_or(String::new(), |m| m.as_str().to_uppercase());
            let at = head.as_ref().and_then(|c| c.get(0)).map_or(0, |m| m.end());
            let body = &rec.text[at..];
            if r.syntax.stage.as_deref() == Some(key.as_str()) {
                seen = false;
            }
            let wanted =
                (r.keys.is_empty() || r.keys.contains(&key)) && (r.after.is_none() || seen);
            if wanted {
                let mut found: Vec<(u32, Option<String>)> = Vec::new();
                for p in &self.patterns {
                    for (o, says) in p.matches(body) {
                        let says = says.map(|s| s.replace("{key}", &key));
                        found.push((rec.line_at(at + o), says));
                    }
                }
                if let Some(i) = &r.installs {
                    found.extend(installs(&rec, body, i));
                }
                for f in found {
                    if !out.contains(&f) {
                        out.push(f);
                    }
                }
            }
            if let Some((keys, re)) = &r.after
                && keys.contains(&key)
                && re.is_match(body)
            {
                seen = true;
            }
        }
        out
    }

    /// The 1-based numbers of the lines that match.
    pub fn matching_lines(&self, text: &str) -> Vec<u32> {
        let mut lines: Vec<u32> = self.findings(text).into_iter().map(|(n, _)| n).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    /// `grep -c`: how many lines match.
    pub fn count(&self, text: &str) -> usize {
        self.matching_lines(text).len()
    }
}

/// The installs of a record's commands, as the adapters' command grammars (§9.7) read them:
/// those of the project's dependencies (`which: any`: the first of the record), or those that do
/// not take the lock as it is (`which: unlocked`: each).
fn installs(
    rec: &Record,
    body: &str,
    i: &forge_packs::model::RecordInstalls,
) -> Vec<(u32, Option<String>)> {
    use forge_guard::checks::package::install_at;
    use forge_guard::parse::{Dir, Start, parse};
    use forge_packs::cli::Does;
    use forge_packs::model::InstallsWhich;
    let ctx = forge_guard::GuardCtx::new(".", ".");
    let parsed = parse(body, &Start::new(Dir::Unknown, None));
    let says = |kind: &str, command: &str, vars: &[(&str, String)]| {
        i.says.get(kind).map(|t| {
            let mut s = t.replace("{command}", command);
            for (k, v) in vars {
                s = s.replace(&format!("{{{k}}}"), v);
            }
            s
        })
    };
    let mut out = Vec::new();
    let mut from = 0;
    for c in &parsed.commands {
        for &p in &c.starts {
            let Some(inst) = install_at(&parsed, c, p, &ctx) else {
                continue;
            };
            if inst.dry_run || inst.elsewhere {
                continue;
            }
            let words: Vec<&str> = c.texts_from(p).collect();
            let command = words.join(" ");
            let found = match (i.which, inst.does) {
                (InstallsWhich::Any, Does::Sync | Does::Add | Does::Install) => {
                    if !inst.requirements.is_empty() {
                        says("requirements", &command, &[])
                    } else if inst.does == Does::Install {
                        None
                    } else {
                        says("sync", &command, &[])
                    }
                }
                (InstallsWhich::Unlocked, Does::Add) if !inst.packages.is_empty() => {
                    says("packages", &command, &[])
                }
                (InstallsWhich::Unlocked, Does::Sync | Does::Add) => {
                    let locked = &inst.call.options().locked;
                    let has = |o: &str| {
                        words[1..].iter().any(|w| {
                            *w == o || w.strip_prefix(o).is_some_and(|r| r.starts_with('='))
                        })
                    };
                    if locked.is_empty() && inst.does == Does::Sync {
                        None
                    } else if locked.is_empty() {
                        // a subcommand of the command that takes the lock by itself
                        inst.call
                            .cli
                            .subcommands
                            .iter()
                            .find(|s| s.does == Some(Does::Sync) && s.options.locked.is_empty())
                            .and_then(|s| s.sub.first())
                            .and_then(|s| {
                                let instead = format!("{} {s}", inst.call.name);
                                says("instead", &command, &[("instead", instead)])
                            })
                    } else if locked.iter().any(|o| has(o)) {
                        None
                    } else {
                        says("option", &command, &[("options", locked.join(" or "))])
                    }
                }
                _ => None,
            };
            if let Some(f) = found {
                let line = rec.line_of(&words[..words.len().min(2)], from);
                from = line;
                out.push((line, Some(f)));
                if i.which == InstallsWhich::Any {
                    return out;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn re(ere: &str) -> Regex {
        Regex::new(&ere_to_regex(ere)).unwrap_or_else(|e| panic!("{ere}: {e}"))
    }

    fn builtin_rule(id: &str) -> GrepRule {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
        let rule = set
            .packs
            .values()
            .flat_map(|p| p.rules.iter())
            .find(|r| r.id == id)
            .expect("rule");
        compile(
            rule,
            target_of(rule).expect("grep"),
            &Roles::defaults(),
            None,
            None,
        )
        .expect("compiles")
    }

    /// §6.2 table-expanded grep: ai-models' rules rendered from models.tsv, each pattern with its
    /// finding, the allowlist leaving the table's Claude ids out.
    #[test]
    fn a_table_renders_patterns_with_their_findings() {
        let g = builtin_rule("ai-models/deprecated-model-ids");
        let says = |line: &str| -> Vec<String> {
            g.findings(line)
                .into_iter()
                .map(|(_, s)| s.unwrap_or_else(|| "<description>".into()))
                .collect()
        };
        assert_eq!(
            says("m = \"claude-sonnet-4-5-20250929\""),
            ["claude-sonnet-4-5-20250929 retires 2026-11-30; use claude-sonnet-5-5"]
        );
        assert_eq!(
            says("new Agent({ model: 'openai:gpt-5-mini' })"),
            ["gpt-5-mini retires 2026-12-11; use gpt-5.6-terra"]
        );
        assert_eq!(
            says("m = `claude-mythos-preview`"),
            ["claude-mythos-preview is deprecated; use claude-mythos-5-1"]
        );
        assert_eq!(
            says("model: 'gpt-4'"),
            [
                "gpt-4 is a retired model id (calls to it fail); use a current model, unless here it names something else (a deployment, a setting)"
            ]
        );
        assert_eq!(
            says("a = \"anthropic/claude-opus-5-5-20260401\", b = 'claude-opus-5-5-20260401'"),
            [
                "claude-opus-5-5-20260401 is not a published Claude model id; use its alias (e.g. claude-opus-5-5)"
            ]
        );
        // two ids on a line: two findings
        assert_eq!(says("[\"o3\", \"gpt-5\"]").len(), 2);
        for quiet in [
            "m = \"claude-opus-5-5\"",
            "m = \"claude-haiku-4-5-20251001\"",
            "m = \"anthropic.claude-sonnet-4-5-20250929-v1:0\"",
            "m = \"gpt-4o\"",
            "m = \"gpt-5.5\"",
        ] {
            assert!(says(quiet).is_empty(), "{quiet}: {:?}", says(quiet));
        }
        // a suffixed variant, the rule's own finding
        let g = builtin_rule("ai-models/model-ids");
        assert_eq!(
            g.count("m = 'gpt-4-turbo-2024-04-09'\nm = 'gpt-4-turbox'\n"),
            1
        );
        assert_eq!(g.count("m = 'claude-2.1'\nm = 'claude-2x1'\n"), 1);
        assert_eq!(g.findings("m = 'o1-pro'")[0].1, None);
    }

    /// §6.2 records: Dockerfile instructions as records (continuations joined, comments left
    /// out), by key and stage; the installs as the adapters' command grammars read them.
    #[test]
    fn records_by_key_and_stage_and_installs() {
        let g = builtin_rule("docker/no-secret-arg-env");
        assert_eq!(
            g.findings(
                "FROM node:24\nARG NPM_TOKEN\nENV PORT=1 \\\n  # c\n  API_KEY=x DB_PASSWORD_FILE=/s\nRUN echo $NPM_TOKEN\n"
            ),
            [
                (2, Some("ARG NPM_TOKEN puts a secret in the image or its history; use RUN --mount=type=secret,id=...".into())),
                (5, Some("ENV API_KEY puts a secret in the image or its history; use RUN --mount=type=secret,id=...".into())),
            ]
        );
        let g = builtin_rule("docker/locked-install");
        let says: Vec<String> = g
            .findings("FROM x\nRUN npm ci \\\n && npm install left-pad \\\n && npm i\nRUN uv sync --no-dev && uv sync --frozen\nRUN CI=1 sudo pnpm install && yarn --immutable && bun add zod\nRUN npm i -g serve\n")
            .into_iter()
            .map(|(n, s)| format!("{n} {}", s.unwrap_or_default()))
            .collect();
        assert_eq!(
            says,
            [
                "3 npm install left-pad: add dependencies to the project's manifest and lock file, not in the image",
                "4 npm i: use npm ci",
                "5 uv sync --no-dev: add --locked or --frozen",
                "6 pnpm install: add --frozen-lockfile",
                "6 bun add zod: add dependencies to the project's manifest and lock file, not in the image",
            ]
        );
        let g = builtin_rule("docker/deps-before-copy");
        let at: Vec<u32> = g
            .findings("FROM a AS b\nCOPY . .\nRUN npm run build\nRUN npm ci && pip install -r r.txt\nFROM c\nRUN npm ci\nCOPY --chown=x ./ /app/\nRUN pip install -r r.txt\n")
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(at, [4, 8]);
    }

    #[test]
    fn brackets_are_posix() {
        let r = re(r#""(black|isort)([[:space:]]*[]<>=!~;[]|")"#);
        assert!(r.is_match(r#""black>=1""#));
        assert!(r.is_match(r#""black[x]""#));
        assert!(r.is_match(r#""isort""#));
        assert!(!r.is_match(r#""blackx""#));
        let r = re(r"[^$[:space:]]x");
        assert!(r.is_match("ax"));
        assert!(!r.is_match("$x"));
        let r = re(r"a\.b{2}");
        assert!(r.is_match("a.bb"));
        let r = re(r"\{@html[[:space:]]");
        assert!(r.is_match("{@html x}"));
        let r = re(r"[a-z-]+");
        assert!(r.is_match("a-b"));
    }
}
