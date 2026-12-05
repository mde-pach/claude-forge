//! File roles (§15.4) as the loader needs them: which roles exist, their default patterns,
//! and the roles a rule names. Roles are pack data (`packs/<pack>/roles/<name>.yaml`,
//! `.forge/roles/<name>.yaml`); reading the tools' configs is `forge_detect::roles`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::model::{Role, Rule, Target, WhereCondition};

/// Every known role, by name.
pub type RoleDefs = BTreeMap<String, Role>;

/// The built-in packs' roles (for callers without a loaded pack set: defaults only).
pub fn builtin() -> &'static RoleDefs {
    static BUILTIN: LazyLock<RoleDefs> =
        LazyLock::new(|| crate::builtin_roles().expect("the built-in roles load"));
    &BUILTIN
}

pub fn is_role(defs: &RoleDefs, name: &str) -> bool {
    defs.contains_key(name)
}

/// A role's default patterns, other roles expanded ("!" before an exclusion).
pub fn default_patterns(defs: &RoleDefs, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    expand(defs, name, false, &mut out, 0);
    out
}

fn expand(defs: &RoleDefs, name: &str, negate: bool, out: &mut Vec<String>, depth: usize) {
    let Some(role) = defs.get(name) else {
        return;
    };
    if depth > defs.len() {
        return;
    }
    for g in &role.default {
        let (neg, glob) = match g.strip_prefix('!') {
            Some(rest) => (!negate, rest),
            None => (negate, g.as_str()),
        };
        if let Some(role) = glob.strip_prefix('@') {
            expand(defs, role, neg, out, depth + 1);
        } else {
            out.push(if neg {
                format!("!{glob}")
            } else {
                glob.to_string()
            });
        }
    }
    for part in parts(defs, name) {
        expand(defs, part, negate, out, depth + 1);
    }
}

/// The roles whose `part_of` names `name`: their files are also its files (in name order).
pub fn parts<'a>(defs: &'a RoleDefs, name: &str) -> Vec<&'a str> {
    defs.values()
        .filter(|r| r.part_of.iter().any(|p| p == name))
        .map(|r| r.name.as_str())
        .collect()
}

/// `@role` or `!@role` as an entry of a glob list.
static REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^(!?)@([a-z][a-z0-9-]*)$").expect("regex"));
/// `@role` as an unquoted word of a check command.
static COMMAND_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)@([a-z][a-z0-9-]*)(?=$|[\s;|&)])").expect("regex"));
static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"'[^']*'|"(?:\\.|[^"\\])*""#).expect("regex"));

/// The role a glob-list entry names, if it is a role reference.
pub fn role_ref(glob: &str) -> Option<(bool, String)> {
    let c = REF.captures(glob).ok().flatten()?;
    Some((&c[1] == "!", c[2].to_string()))
}

/// The roles a rule names: in scope.files, when_changed, config_files, check commands and
/// where modules (`rolesOfRule`), sorted.
pub fn roles_of_rule(rule: &Rule) -> Vec<String> {
    let mut out = BTreeSet::new();
    let from_list = |l: Option<&Vec<String>>, out: &mut BTreeSet<String>| {
        for g in l.into_iter().flatten() {
            if let Some((_, name)) = role_ref(g) {
                out.insert(name);
            }
        }
    };
    from_list(rule.scope.files.as_ref(), &mut out);
    for t in &rule.enforce {
        match t {
            Target::Check(c) => {
                from_list(c.when_changed.as_ref(), &mut out);
                from_list(c.config_files.as_ref(), &mut out);
                for cmd in c.commands() {
                    let blank = QUOTED.replace_all(cmd, |caps: &fancy_regex::Captures<str>| {
                        " ".repeat(caps[0].chars().count())
                    });
                    for m in COMMAND_REF.captures_iter(blank.as_ref()).flatten() {
                        out.insert(m[1].to_string());
                    }
                }
            }
            Target::AstGrep(a) => {
                for c in a.where_.iter().flat_map(|w| w.values()) {
                    for m in where_modules(c) {
                        if let Some(name) = m.strip_prefix('@')
                            && REF.is_match(&m).unwrap_or(false)
                        {
                            out.insert(name.to_string());
                        }
                    }
                }
            }
            t if crate::files::is_file_target(t) => {
                for g in crate::files::globs_of(t) {
                    if let Some((_, name)) = role_ref(g) {
                        out.insert(name);
                    }
                }
            }
            _ => {}
        }
    }
    out.into_iter().collect()
}

/// The roles a rule names that are not in `defs`.
pub fn unknown_roles(rule: &Rule, defs: &RoleDefs) -> Vec<String> {
    let mut names = roles_of_rule(rule);
    for r in history_roles(rule) {
        if !names.contains(&r) {
            names.push(r);
        }
    }
    names.into_iter().filter(|r| !is_role(defs, r)).collect()
}

/// The file roles a rule's `history` names (its calls' `files`). They are resolved by the hooks
/// when they select the rules, not recorded with the roles the rule's files name.
pub fn history_roles(rule: &Rule) -> Vec<String> {
    let mut out = BTreeSet::new();
    for c in rule
        .history
        .iter()
        .flat_map(|h| h.count.iter().flat_map(|k| &k.calls).chain(&h.reset))
    {
        for g in c.files.iter().flatten() {
            if let Some((_, name)) = role_ref(g) {
                out.insert(name);
            }
        }
    }
    out.into_iter().collect()
}

/// The roles a role's defaults and `part_of` name that are not in `defs`.
pub fn unknown_default_refs(role: &Role, defs: &RoleDefs) -> Vec<String> {
    role.default
        .iter()
        .filter_map(|g| role_ref(g))
        .map(|(_, name)| name)
        .chain(role.part_of.iter().cloned())
        .filter(|n| !is_role(defs, n))
        .collect()
}

fn where_modules(c: &WhereCondition) -> Vec<String> {
    match c {
        WhereCondition::Not(inner) => where_modules(inner),
        WhereCondition::Deprecated(_) => Vec::new(),
        WhereCondition::Type(specs) | WhereCondition::Declared(specs) => specs
            .as_slice()
            .iter()
            .flat_map(|s| {
                s.module
                    .as_ref()
                    .map(|m| m.as_slice().to_vec())
                    .unwrap_or_default()
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_defaults_expand_references() {
        assert_eq!(
            default_patterns(builtin(), "env-files"),
            [
                "**/.env",
                "**/.env.*",
                "!**/.env.example",
                "!**/.env.sample",
                "!**/.env.template",
                "!**/.env.dist",
                "!**/.env.*.example",
                "!**/.env.*.sample",
                "!**/.env.*.template",
                "!**/.env.*.dist"
            ]
        );
    }
}
