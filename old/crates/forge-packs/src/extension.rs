//! Extensions (§6.4): builtins whose code belongs to a built-in pack. Each is declared in its
//! pack's `pack.yaml` (`extensions:`, [`crate::model::Extension`]); the build script indexes the
//! declarations ([`builtin`]) and generates [`crate::for_each_extension`], from which the
//! extensions' crate builds its registry. The engine's own builtins are [`MACHINERY`].
//!
//! The loader refuses a rule whose check command calls a `forge_<name>` that is neither machinery
//! nor a declared extension, or an extension of a pack that is not active wherever the rule's
//! pack is (the rule's own pack, an ancestor, a pack one of them requires, transitively). A local
//! rule outside a pack calls the extensions of the active packs, which planning decides.

use std::collections::BTreeSet;

use indexmap::IndexMap;

pub use crate::machinery::MACHINERY;
use crate::model::{Pack, PackSource, Rule, Target};

/// A declared extension, as the build script indexed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinExtension {
    pub name: &'static str,
    /// The pack that declares it.
    pub pack: &'static str,
    pub description: &'static str,
    pub data: &'static [&'static str],
    pub roles: &'static [&'static str],
    pub tools: &'static [&'static str],
    pub rules: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/extensions.rs"));

/// Every built-in pack's extension, by name.
pub fn builtin() -> &'static [BuiltinExtension] {
    BUILTIN_EXTENSIONS
}

/// The extension called `name` (without `forge_`).
pub fn find(name: &str) -> Option<&'static BuiltinExtension> {
    BUILTIN_EXTENSIONS.iter().find(|e| e.name == name)
}

/// Whether `name` (without `forge_`) is one of the engine's own builtins.
pub fn is_machinery(name: &str) -> bool {
    MACHINERY.contains(&name)
}

/// Every name a check command can call: the machinery's, then the extensions'.
pub fn all_names() -> impl Iterator<Item = &'static str> {
    MACHINERY
        .iter()
        .copied()
        .chain(BUILTIN_EXTENSIONS.iter().map(|e| e.name))
}

/// The builtins a command calls: each `forge_<name>` word, without `forge_`, in order.
pub fn called(command: &str) -> Vec<&str> {
    let b = command.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = command[i..].find("forge_") {
        let start = i + at;
        let mut end = start + "forge_".len();
        while end < b.len()
            && (b[end].is_ascii_lowercase() || b[end].is_ascii_digit() || b[end] == b'_')
        {
            end += 1;
        }
        let bounded = start == 0 || !word(b[start - 1]);
        if bounded && end > start + "forge_".len() && (end == b.len() || !word(b[end])) {
            let name = &command[start + "forge_".len()..end];
            if !out.contains(&name) {
                out.push(name);
            }
        }
        i = end.max(start + 1);
    }
    out
}

/// The packs active wherever `pack` is: itself, its ancestors, and what any of them requires,
/// transitively (a required pack's ancestors included).
pub fn active_with(pack: &str, packs: &IndexMap<String, Pack>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut todo = vec![pack.to_string()];
    while let Some(p) = todo.pop() {
        let Some(found) = packs.get(&p) else {
            continue;
        };
        if !out.insert(p.clone()) {
            continue;
        }
        if let Some(parent) = &found.parent {
            todo.push(parent.clone());
        }
        todo.extend(found.requires.iter().cloned());
    }
    out
}

/// Why `rule` (of a pack with `source`) may not call what its check commands call, if it may not.
pub fn check_rule(
    rule: &Rule,
    packs: &IndexMap<String, Pack>,
    source: PackSource,
) -> Result<(), String> {
    let mut active: Option<BTreeSet<String>> = None;
    for t in &rule.enforce {
        let Target::Check(c) = t else { continue };
        for cmd in c.commands() {
            for name in called(cmd) {
                if is_machinery(name) {
                    continue;
                }
                let Some(ext) = find(name) else {
                    return Err(format!(
                        "invalid rule: forge_{name} is neither one of the engine's builtins nor an extension a built-in pack declares (§6.4)"
                    ));
                };
                // a local rule outside a pack calls the extensions of any pack: which are
                // active is known when the repository is planned ([`outside_inactive`])
                if source == PackSource::Local && !packs.contains_key(&rule.pack) {
                    continue;
                }
                let active = active.get_or_insert_with(|| active_with(&rule.pack, packs));
                if !active.contains(ext.pack) {
                    let what = match source {
                        PackSource::Builtin => format!("pack {}", rule.pack),
                        PackSource::Local => format!("local pack {}", rule.pack),
                    };
                    return Err(format!(
                        "invalid rule: forge_{name} is an extension of pack {}, which {what} does not require (§6.4: a rule calls the extensions of its own pack, its ancestors and the packs they require)",
                        ext.pack
                    ));
                }
            }
        }
    }
    Ok(())
}

/// For a rule outside any pack (a local rule whose id's pack is none), the first extension a
/// command calls whose pack is not among `active`: such a rule calls the extensions of the active
/// packs, and is not enforced where one it calls is not active.
pub fn outside_inactive<'c>(
    commands: impl IntoIterator<Item = &'c str>,
    active: &dyn Fn(&str) -> bool,
) -> Option<&'static BuiltinExtension> {
    commands
        .into_iter()
        .flat_map(called)
        .filter_map(find)
        .find(|e| !active(e.pack))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_are_whole_words() {
        assert_eq!(
            called("forge_advise forge_env_example_py {files} || forge_accept_hint"),
            vec!["advise", "env_example_py", "accept_hint"]
        );
        assert_eq!(
            called("x=$FORGE_COOLDOWN_SECONDS my_forge_x forge_"),
            Vec::<&str>::new()
        );
        assert_eq!(called("forge_do ruff lint; forge_do ruff fix"), vec!["do"]);
    }

    #[test]
    fn names_are_unique_and_not_machinery() {
        let mut seen = BTreeSet::new();
        for e in builtin() {
            assert!(!is_machinery(e.name), "{}", e.name);
            assert!(seen.insert(e.name), "{} twice", e.name);
        }
        let mut sorted = MACHINERY.to_vec();
        sorted.sort();
        assert_eq!(sorted, MACHINERY);
    }
}
