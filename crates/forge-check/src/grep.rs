//! grep targets: a POSIX extended regular expression matched line by line (`grep -E`, `-iE`
//! with `ignore_case`), for text ast-grep does not parse (config files, comments); or the
//! patterns its table renders (§6.2), each with its own finding.
//!
//! Patterns are POSIX EREs; they are translated to the `regex` crate's syntax, which differs
//! inside bracket expressions (`[`, `\`, `&&`, `--`, `~~` are literal in POSIX).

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

/// One compiled pattern of a grep target: its finding (none: the rule's description), and an
/// allowlist (`unless`: a match whose group is one of these is not a finding).
pub struct GrepPattern {
    pub regex: Regex,
    pub says: Option<String>,
    pub unless: Option<(usize, std::collections::HashSet<String>)>,
}

/// A compiled grep target.
pub struct GrepRule {
    pub rule: Rule,
    pub target: GrepTarget,
    /// Its pattern, or the patterns rendered from its table (§6.2): those with the rule's own
    /// finding and no allowlist are one alternation.
    pub patterns: Vec<GrepPattern>,
    pub scope: RuleScope,
}

pub fn compile(
    rule: &Rule,
    target: &GrepTarget,
    roles: &Roles,
    dirs: Option<&[String]>,
) -> Result<GrepRule, String> {
    let build = |ere: &str| {
        RegexBuilder::new(ere)
            .case_insensitive(target.ignore_case == Some(true))
            .build()
            .map_err(|e| format!("{}: grep pattern: {e}", rule.id))
    };
    let mut patterns = Vec::new();
    if target.patterns.is_none() {
        patterns.push(GrepPattern {
            regex: build(&ere_to_regex(&target.pattern))?,
            says: None,
            unless: None,
        });
    } else {
        // the rendered patterns of one finding with no allowlist and no group in it: one regex
        let mut plain: Vec<(Option<&str>, Vec<String>)> = Vec::new();
        for p in &target.rendered {
            let grouped =
                p.unless.is_some() || p.says.as_deref().is_some_and(|s| GROUP_REF.is_match(s));
            if grouped {
                patterns.push(GrepPattern {
                    regex: build(&ere_to_regex(&p.pattern))?,
                    says: p.says.clone(),
                    unless: p
                        .unless
                        .as_ref()
                        .map(|(g, cells)| (*g, cells.iter().cloned().collect())),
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
            });
        }
    }
    Ok(GrepRule {
        rule: rule.clone(),
        target: target.clone(),
        patterns,
        scope: RuleScope::new(rule, roles, dirs, None),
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
    /// The findings of a line: none, the pattern's finding, or (with groups in it or an
    /// allowlist) one per distinct finding of its matches.
    fn on_line(&self, line: &str, out: &mut Vec<Option<String>>) {
        let grouped =
            self.unless.is_some() || self.says.as_deref().is_some_and(|s| GROUP_REF.is_match(s));
        if !grouped {
            if self.regex.is_match(line) && !out.contains(&self.says) {
                out.push(self.says.clone());
            }
            return;
        }
        for c in self.regex.captures_iter(line) {
            if let Some((g, cells)) = &self.unless
                && c.get(*g).is_some_and(|m| cells.contains(m.as_str()))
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
            if !out.contains(&says) {
                out.push(says);
            }
        }
    }
}

impl GrepRule {
    /// The findings, by 1-based line: the pattern's own (`None`: the rule's description).
    pub fn findings(&self, text: &str) -> Vec<(u32, Option<String>)> {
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

    /// The 1-based numbers of the lines that match.
    pub fn matching_lines(&self, text: &str) -> Vec<u32> {
        let mut lines: Vec<u32> = self.findings(text).into_iter().map(|(n, _)| n).collect();
        lines.dedup();
        lines
    }

    /// `grep -c`: how many lines match.
    pub fn count(&self, text: &str) -> usize {
        self.matching_lines(text).len()
    }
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
