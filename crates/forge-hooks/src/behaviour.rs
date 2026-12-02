//! Behaviour rules (§6.2, §8.6): rules whose guard and `via: hook` permission targets the
//! PreToolUse hook decides from the session's recent tool calls: a `history` condition (counts of
//! the calls of each kind, started again by a reset call, a gap or a change of the working tree)
//! and targets refused `once`.
//!
//! The history store is one file per agent (`<session>/history/<agent>.json`: the main agent and
//! each subagent apart): per active behaviour rule, its counts, the time of its last counted call,
//! the working tree it saw (`unchanged`) and until when it is quiet (`once`). Its size is bounded
//! by the rules: a few numbers per rule and kind, the entries of rules no longer active dropped
//! when it is written. A call no rule counts, resets or decides reads and writes nothing; one
//! that does reads the file and writes it back when something changed.

use std::collections::BTreeMap;
use std::path::Path;

use forge_guard::parse::Parsed;
use forge_packs::model::{CallMatch, Decision, History, Target};
use serde::{Deserialize, Serialize};

use crate::input::HookInput;
use crate::review::{self, Ask};
use crate::rules::{HookCache, StoredBehaviourRule};
use crate::{Output, Project, Runtime, pre_decision, state};

/// What the store keeps for one rule.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// The calls of each kind counted since the counts last started again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counts: BTreeMap<String, u32>,
    /// When the last counted call was made (seconds since the epoch).
    #[serde(default)]
    pub last: f64,
    /// The working tree the last counted call saw (`unchanged`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// Until when the rule is quiet after a `once` refusal (`f64::MAX`: the rest of the session).
    #[serde(default)]
    pub quiet_until: f64,
}

impl State {
    fn clear(&mut self) {
        self.counts.clear();
    }

    fn quiet(&self, now: f64) -> bool {
        now < self.quiet_until
    }
}

/// What a call is to a rule's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// Not counted.
    None,
    /// Starts the counts again.
    Reset,
    /// Counted, as the kind at this index.
    Kind(usize),
}

/// A counted call in a rule's history: `true` when it makes the condition hold (the counts
/// then start again). `tree` is the working tree's hash, for `unchanged`.
pub fn count(h: &History, st: &mut State, kind: usize, now: f64, tree: Option<String>) -> bool {
    if h.gap.is_some_and(|g| now - st.last > g as f64) {
        st.clear();
    }
    if h.unchanged {
        if tree.is_some() && st.tree.is_some() && st.tree != tree {
            st.clear();
        }
        st.tree = tree;
    }
    st.last = now;
    let k = &h.count[kind];
    let n = st.counts.entry(k.kind.clone()).or_default();
    *n += 1;
    let n = *n;
    let total: u32 = st.counts.values().sum();
    let holds = k.limit.is_some_and(|l| n >= l) || h.total.is_some_and(|t| total >= t);
    if holds {
        st.clear();
    }
    holds
}

/// `name` matched by `pattern`, where `*` matches any run of characters.
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for m in middle {
        match rest.find(m) {
            Some(i) => rest = &rest[i + m.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// The file a tool call names (an MCP server's tool: by its `paths` arguments).
fn named_file(input: &HookInput) -> Option<&str> {
    if let Some((server, _)) = forge_packs::mcp::tool_of(input.tool())
        && let Some(p) = server.mcp.paths.iter().find_map(|k| input.input_str(k))
    {
        return Some(p);
    }
    ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|k| input.input_str(k))
}

/// Whether the call is `m`. `files` were expanded when the rules were selected; an empty list
/// (only roles without a pattern) matches nothing.
fn is_call(m: &CallMatch, input: &HookInput, parsed: Option<&Parsed>) -> bool {
    let files = m
        .files
        .as_ref()
        .map(|f| forge_check::scope::GlobList::new(f));
    if files.as_ref().is_some_and(|f| f.is_empty()) {
        return false;
    }
    if let Some(tool) = &m.tool {
        return wildcard(tool, input.tool())
            && files
                .as_ref()
                .is_none_or(|f| named_file(input).is_some_and(|p| f.matches(p)));
    }
    let (Some(cmd), Some(parsed)) = (&m.command, parsed) else {
        return false;
    };
    let matched = forge_guard::set::matching(cmd, parsed);
    match &files {
        None => !matched.is_empty(),
        Some(f) => matched.iter().any(|c| {
            c.words
                .iter()
                .enumerate()
                .any(|(i, w)| !c.starts.contains(&i) && f.matches(&w.text))
        }),
    }
}

/// What the call is to `h`.
pub fn classify(h: &History, input: &HookInput, parsed: Option<&Parsed>) -> Class {
    if h.reset.iter().any(|m| is_call(m, input, parsed)) {
        return Class::Reset;
    }
    h.count
        .iter()
        .position(|k| k.calls.iter().any(|m| is_call(m, input, parsed)))
        .map_or(Class::None, Class::Kind)
}

/// A history whose `files` are only roles without a pattern here counts nothing.
fn inert(h: &History) -> bool {
    h.count
        .iter()
        .flat_map(|k| &k.calls)
        .chain(&h.reset)
        .any(|m| m.files.as_ref().is_some_and(Vec::is_empty))
}

/// The rule's first target that decides this call: its deny targets, then its ask targets.
fn target<'a>(
    r: &'a StoredBehaviourRule,
    input: &HookInput,
    parsed: Option<&Parsed>,
    cwd: &Path,
) -> Option<&'a Target> {
    let matches = |t: &Target| match t {
        Target::Guard(g) => {
            input.tool() == "Bash"
                && parsed.is_some_and(|p| match &g.command {
                    None => true,
                    Some(c) => c
                        .as_slice()
                        .iter()
                        .any(|m| !forge_guard::set::matching(m, p).is_empty()),
                })
        }
        Target::Permission(p) => match forge_packs::permission::tool_only(&p.rule) {
            Some(tool) => forge_packs::permission::covers(tool, input.tool()),
            None => crate::guard::file_call(input, cwd).is_some_and(|(tool, path)| {
                let root = crate::guard::git_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
                forge_packs::permission::FileRule::parse(&p.rule).is_some_and(|r| {
                    r.matches(
                        forge_packs::permission::Call {
                            tool,
                            path: &path.to_string_lossy(),
                        },
                        &root,
                        None,
                    )
                })
            }),
        },
        _ => false,
    };
    let decision = |t: &Target| match t {
        Target::Guard(g) => g.decision,
        Target::Permission(p) => p.decision,
        _ => Decision::Ask,
    };
    [Decision::Deny, Decision::Ask]
        .into_iter()
        .find_map(|d| r.targets.iter().find(|t| decision(t) == d && matches(t)))
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The store's file for the call's agent.
pub fn store_file(p: &Project, input: &HookInput) -> std::path::PathBuf {
    p.session_dir.join("history").join(format!(
        "{}.json",
        input.agent_key().unwrap_or_else(|| "main".into())
    ))
}

/// The decision of the project's behaviour rules on this call, if one decides it.
pub fn check(
    rt: &Runtime,
    p: &Project,
    cache: &HookCache,
    input: &HookInput,
    parsed: Option<&Parsed>,
    cwd: &Path,
) -> Option<Output> {
    if cache.behaviour.is_empty() {
        return None;
    }
    // what each rule makes of the call, before any file is read
    let classes: Vec<Class> = cache
        .behaviour
        .iter()
        .map(|r| match &r.history {
            Some(h) if inert(h) => Class::None,
            Some(h) => classify(h, input, parsed),
            None => Class::Kind(0),
        })
        .collect();
    let decides: Vec<Option<&Target>> = cache
        .behaviour
        .iter()
        .zip(&classes)
        .map(|(r, c)| match c {
            Class::Kind(_) => target(r, input, parsed, cwd),
            _ => None,
        })
        .collect();
    let touched = cache
        .behaviour
        .iter()
        .zip(classes.iter().zip(&decides))
        .any(|(r, (c, d))| match c {
            Class::Reset => true,
            Class::Kind(_) => r.history.is_some() || d.is_some(),
            Class::None => false,
        });
    if !touched {
        return None;
    }
    let file = store_file(p, input);
    let before: BTreeMap<String, State> = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut store = before.clone();
    store.retain(|id, _| cache.behaviour.iter().any(|r| &r.id == id));
    let t = now();
    let mut answer: Option<(&StoredBehaviourRule, &Target)> = None;
    for ((r, class), decide) in cache.behaviour.iter().zip(&classes).zip(&decides) {
        let st = store.entry(r.id.clone()).or_default();
        let holds = match (class, &r.history) {
            (Class::Reset, _) => {
                st.clear();
                false
            }
            (Class::Kind(_), _) if st.quiet(t) => false,
            (Class::Kind(k), Some(h)) => {
                let tree = h
                    .unchanged
                    .then(|| crate::snapshot::status(&p.root).map(|s| s.tree_hash()))
                    .flatten();
                count(h, st, *k, t, tree)
            }
            (Class::Kind(_), None) => true,
            (Class::None, _) => false,
        };
        if holds
            && answer.is_none()
            && let Some(target) = decide
        {
            let once = match target {
                Target::Guard(g) => g.once,
                Target::Permission(p) => p.once,
                _ => None,
            };
            if let Some(o) = once {
                st.quiet_until = o.quiet().map_or(f64::MAX, |q| t + q as f64);
            }
            answer = Some((r, target));
        }
        if st == &State::default() {
            store.remove(&r.id);
        }
    }
    if store != before && state::ensure_dir(file.parent()?) {
        if let Ok(b) = serde_json::to_vec(&store) {
            state::write_atomic(&file, &b);
        }
    }
    let (r, target) = answer?;
    let (decision, reason) = match target {
        Target::Guard(g) => (g.decision, g.reason.as_deref()),
        Target::Permission(p) => (p.decision, p.reason.as_deref()),
        _ => return None,
    };
    let reason = reason.unwrap_or(&r.description);
    if decision == Decision::Deny {
        return Some(pre_decision("deny", reason));
    }
    let ask = Ask {
        rule: &r.id,
        concern: reason,
        question: r.review.as_deref(),
        request: None,
    };
    Some(
        review::review_ask(rt, input, &ask, &p.state, Some(&p.session_dir), cwd)
            .unwrap_or_else(|| pre_decision("ask", reason)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(yaml: &str) -> History {
        let v = forge_packs::yaml::parse_strict(yaml).unwrap().value;
        serde_json::from_value(v).unwrap()
    }

    fn serena() -> History {
        history(
            "count:\n  - {kind: search, limit: 3, calls: [{tool: Grep}]}\n  - {kind: read, limit: 3, calls: [{tool: Read}]}\ntotal: 4\nreset: [{tool: \"mcp__serena__*\"}]\ngap: 1000\n",
        )
    }

    #[test]
    fn limits_and_total() {
        let h = serena();
        let mut st = State::default();
        // three of a kind
        assert!(!count(&h, &mut st, 0, 10.0, None));
        assert!(!count(&h, &mut st, 0, 11.0, None));
        assert!(count(&h, &mut st, 0, 12.0, None));
        assert!(st.counts.is_empty(), "the counts start again");
        // four of both
        for (i, k) in [0, 1, 0].into_iter().enumerate() {
            assert!(!count(&h, &mut st, k, 20.0 + i as f64, None));
        }
        assert!(count(&h, &mut st, 1, 30.0, None));
    }

    #[test]
    fn a_gap_starts_the_counts_again() {
        let h = serena();
        let mut st = State::default();
        assert!(!count(&h, &mut st, 0, 10.0, None));
        assert!(!count(&h, &mut st, 0, 1000.0, None));
        // 1001 s after the last one: the third is the first of a new run
        assert!(!count(&h, &mut st, 0, 2001.0, None));
        assert_eq!(st.counts["search"], 1);
        assert!(!count(&h, &mut st, 0, 2002.0, None));
        assert!(count(&h, &mut st, 0, 2003.0, None));
    }

    #[test]
    fn a_changed_tree_starts_the_counts_again_with_unchanged() {
        let mut h = serena();
        h.unchanged = true;
        let mut st = State::default();
        let tree = |s: &str| Some(s.to_string());
        assert!(!count(&h, &mut st, 0, 1.0, tree("a")));
        assert!(!count(&h, &mut st, 0, 2.0, tree("a")));
        // the working tree changed in between: a new run
        assert!(!count(&h, &mut st, 0, 3.0, tree("b")));
        assert!(!count(&h, &mut st, 0, 4.0, tree("b")));
        assert!(count(&h, &mut st, 0, 5.0, tree("b")));
        // without unchanged, the tree is not looked at
        let h = serena();
        let mut st = State::default();
        assert!(!count(&h, &mut st, 0, 1.0, tree("a")));
        assert!(!count(&h, &mut st, 0, 2.0, tree("b")));
        assert!(count(&h, &mut st, 0, 3.0, tree("c")));
    }

    #[test]
    fn tool_names_with_wildcards() {
        assert!(wildcard("mcp__serena__*", "mcp__serena__find_symbol"));
        assert!(!wildcard("mcp__serena__*", "mcp__other__find_symbol"));
        assert!(wildcard("Grep", "Grep"));
        assert!(!wildcard("Grep", "Grepx"));
        assert!(wildcard("*_symbol", "find_symbol"));
        assert!(wildcard("a*b*c", "aXbYc"));
        assert!(!wildcard("a*b*c", "aXcYb"));
    }

    #[test]
    fn calls_by_tool_command_and_file() {
        let h = history(
            "count:\n  - {kind: search, limit: 3, calls: [{tool: Grep}, {command: {name: [grep, rg]}}, {command: {name: git, sub: [grep]}}]}\n  - {kind: read, limit: 3, calls: [{tool: Read, files: [\"*[!/].py\"]}, {command: {name: [cat, head, sed]}, files: [\"*[!/].py\"]}]}\nreset: [{tool: \"mcp__serena__*\"}]\n",
        );
        let call = |tool: &str, input: serde_json::Value| {
            HookInput::parse(
                serde_json::json!({"tool_name": tool, "tool_input": input})
                    .to_string()
                    .as_bytes(),
            )
        };
        let bash = |cmd: &str| {
            let input = call("Bash", serde_json::json!({"command": cmd}));
            let parsed = forge_guard::parse::parse(
                cmd,
                &forge_guard::parse::Start::new(forge_guard::parse::Dir::Known("/r".into()), None),
            );
            classify(&h, &input, Some(&parsed))
        };
        let read = |p: &str| classify(&h, &call("Read", serde_json::json!({"file_path": p})), None);
        assert_eq!(bash("grep -rn total app"), Class::Kind(0));
        assert_eq!(bash("git grep total"), Class::Kind(0));
        assert_eq!(bash("git status"), Class::None);
        // a search before a read on one line: a search
        assert_eq!(bash("cat app/main.py | rg x"), Class::Kind(0));
        assert_eq!(bash("cat app/main.py"), Class::Kind(1));
        assert_eq!(bash("sed -n 1,20p main.py"), Class::Kind(1));
        assert_eq!(bash("cat README.md"), Class::None);
        assert_eq!(read("/r/app/main.py"), Class::Kind(1));
        assert_eq!(read("main.py"), Class::Kind(1));
        assert_eq!(read("pyproject.toml"), Class::None);
        assert_eq!(read(".py"), Class::None);
        assert_eq!(read("app/.py"), Class::None);
        assert_eq!(
            classify(
                &h,
                &call("mcp__serena__find_symbol", serde_json::json!({})),
                None
            ),
            Class::Reset
        );
        // only roles without a pattern: nothing is counted
        let mut empty = h.clone();
        empty.count[1].calls[0].files = Some(vec![]);
        assert!(inert(&empty));
        assert!(!inert(&h));
    }
}
