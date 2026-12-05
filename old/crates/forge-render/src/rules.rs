//! Which rules apply here and what enforces each (§5.3, §6.1, and each
//! target kind's `plan`): the active packs' rules, local rules, forge.yaml's disables,
//! deprecations, version gates and file roles; then, per target, what it adds (settings
//! entries, the checker's work) and what `forge status` says about it.

use std::collections::BTreeMap;

use forge_detect::Site;
use forge_detect::roles::{Roles, apply_roles};
use forge_packs::PackSet;
use forge_packs::model::{
    AstGrepTarget, CheckTarget, Decided, Disable, GrepTarget, GuardTarget, Level, ProjectConfig,
    Rule, SandboxOs, Target, ToolTarget,
};
use forge_packs::roles::roles_of_rule;
use serde::Serialize;

use crate::plan::LOCAL_SETTINGS_FILE;
use crate::settings::{DesiredEntry, SettingsEntry};

/// What a rule's targets do here.
#[derive(Debug, Clone, Serialize)]
pub struct RuleStatus {
    /// The rule as the checker runs it: its file roles replaced by their effective patterns.
    pub rule: Rule,
    /// Where it applies: workspace package directories, or `None` for the whole repository.
    pub dirs: Option<Vec<String>>,
    /// What enforces it here, for the person.
    pub enforced: Vec<String>,
    /// Why a target does not enforce it here.
    pub not_enforced: Vec<String>,
    /// Tool targets whose tool is configured: audited (the project's own config enforces them).
    pub audits: Vec<ToolTarget>,
    /// The ast-grep target the checker runs (standing in for an absent tool).
    pub astgrep: Option<Placed<AstGrepTarget>>,
    pub checks: Vec<Placed<CheckTarget>>,
    pub greps: Vec<Placed<GrepTarget>>,
    pub guards: Vec<GuardTarget>,
    /// Enforced for this person only (§5.1): out of the lock and the shared settings.
    pub just_me: bool,
}

/// A target and the workspace packages it runs in (`None`: where the rule applies).
#[derive(Debug, Clone, Serialize)]
pub struct Placed<T> {
    pub target: T,
    pub dirs: Option<Vec<String>>,
}

/// A tool diagnostic an active pack switches off, and the rules that asked for it.
#[derive(Debug, Clone, Serialize)]
pub struct SwitchedOff {
    pub pack: String,
    pub tool: String,
    pub expects: String,
    pub reason: String,
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gated {
    pub id: String,
    pub needs: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Deprecation {
    pub id: String,
    pub replaced_by: String,
}

/// The rules of a plan.
#[derive(Debug, Clone, Default)]
pub struct Selected {
    pub active: Vec<RuleStatus>,
    pub disabled: Vec<Disable>,
    pub deprecated: Vec<Deprecation>,
    pub gated: Vec<Gated>,
    pub switched_off: Vec<SwitchedOff>,
    /// Each file role the active rules name, with the rules naming it.
    pub role_use: BTreeMap<String, Vec<String>>,
    /// Settings entries the targets want (permissions, sandbox).
    pub settings: Vec<DesiredEntry>,
    /// The active rules nobody decided (§5.1): enforced for the project until someone does.
    pub undecided: Vec<String>,
}

fn phase(t: &Target) -> u8 {
    match t {
        Target::Tool(_) => 0,
        Target::AstGrep(_) => 1,
        _ => 2,
    }
}

fn in_dirs(dirs: &Option<Vec<String>>) -> String {
    match dirs {
        Some(d) => format!(" (in {})", d.join(", ")),
        None => String::new(),
    }
}

/// The settings file permission and sandbox entries go to, and how the person reads its name.
#[derive(Clone, Copy)]
pub struct SettingsTarget<'a> {
    pub file: &'a str,
    pub label: &'a str,
    /// The system Claude Code's sandbox runs on here: a `sandbox` target for another one adds
    /// nothing.
    pub os: Option<SandboxOs>,
}

/// Selects and plans the rules. `site` knows the repository; `level`, the settings file and
/// forge.yaml decide the rest.
pub fn select(
    set: &PackSet,
    site: &Site,
    level: Level,
    config: Option<&ProjectConfig>,
    roles: &Roles,
    settings: SettingsTarget,
    warnings: &mut Vec<String>,
) -> Result<Selected, String> {
    let project = level == Level::Project;
    let active_ids: Vec<&str> = site.active.packs.iter().map(|p| p.id.as_str()).collect();
    let (rules, w) = set.select_rules(&active_ids, level);
    warnings.extend(w);
    let mut by_id: indexmap::IndexMap<String, &Rule> =
        rules.into_iter().map(|r| (r.id.clone(), r)).collect();

    let mut out = Selected::default();
    let mut just_me = std::collections::BTreeSet::new();
    if project && let Some(c) = config {
        decisions_name_something(set, c, warnings);
        by_id.retain(|id, _| match c.decided(id) {
            Decided::Off(reason) => {
                out.disabled.push(Disable {
                    id: id.clone(),
                    reason,
                });
                false
            }
            Decided::JustMe => {
                just_me.insert(id.clone());
                true
            }
            Decided::Project | Decided::Undecided => true,
        });
    }
    by_id.retain(|id, r| match &r.deprecated {
        Some(d) => {
            out.deprecated.push(Deprecation {
                id: id.clone(),
                replaced_by: d.replaced_by.clone(),
            });
            false
        }
        None => true,
    });
    if project {
        by_id.retain(|id, r| {
            if site.gated_out(r) {
                let needs = r
                    .when
                    .as_ref()
                    .map(|w| {
                        w.deps
                            .iter()
                            .map(|d| format!("{} {}", d.name, d.version.as_deref().unwrap_or("")))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                out.gated.push(Gated {
                    id: id.clone(),
                    needs,
                });
                false
            } else {
                true
            }
        });
    }

    for p in &site.active.packs {
        for o in set.packs[&p.id].tool_off.iter().flatten() {
            out.switched_off.push(SwitchedOff {
                pack: p.id.clone(),
                tool: o.tool.clone(),
                expects: o.expects.clone(),
                reason: o.reason.clone(),
                rules: Vec::new(),
            });
        }
    }

    let mut sorted: Vec<&Rule> = by_id.into_values().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    for r in sorted {
        for name in roles_of_rule(r) {
            out.role_use.entry(name).or_default().push(r.id.clone());
        }
        let (rule, empty) = apply_roles(r, roles).map_err(|e| format!("{}: {e}", r.file))?;
        let before = out.settings.len();
        let mut st = plan_rule(rule, &empty, site, level, settings, &mut out, warnings)?;
        if just_me.contains(&st.rule.id) {
            // this person's: nothing of it goes in a file the project shares
            st.just_me = true;
            out.settings.truncate(before);
        } else if project && config.is_none_or(|c| c.decided(&st.rule.id) == Decided::Undecided) {
            out.undecided.push(st.rule.id.clone());
        }
        out.active.push(st);
    }
    Ok(out)
}

/// Warns of a decision that names nothing Forge knows: no pack, rule, capability or offer.
fn decisions_name_something(set: &PackSet, c: &ProjectConfig, warnings: &mut Vec<String>) {
    let known = |id: &str| {
        set.packs.contains_key(id)
            || set
                .packs
                .values()
                .any(|p| p.rules.iter().any(|r| r.id == id))
            || crate::capabilities::is_capability(set, id)
            || set.is_offer(id)
    };
    let project = c
        .enforce
        .iter()
        .flat_map(|e| e.keys())
        .map(|k| ("forge.yaml", k));
    let local = c
        .local
        .iter()
        .flat_map(|l| l.enforce.keys())
        .map(|k| (forge_packs::LOCAL_CONFIG, k));
    for (file, id) in project.chain(local) {
        if !known(id) {
            warnings.push(format!(
                "{file}: enforce: \"{id}\" names no pack, rule, capability or offer"
            ));
        }
    }
}

fn plan_rule(
    rule: Rule,
    empty_roles: &[String],
    site: &Site,
    level: Level,
    settings: SettingsTarget,
    out: &mut Selected,
    warnings: &mut Vec<String>,
) -> Result<RuleStatus, String> {
    let settings_file = settings.file;
    let settings_label = settings.label;
    let dirs = site.rule_dirs(&rule);
    let mut st = RuleStatus {
        rule: rule.clone(),
        dirs: dirs.clone(),
        enforced: Vec::new(),
        not_enforced: Vec::new(),
        audits: Vec::new(),
        astgrep: None,
        checks: Vec::new(),
        greps: Vec::new(),
        guards: Vec::new(),
        just_me: false,
    };
    if !empty_roles.is_empty() {
        let names: Vec<String> = empty_roles.iter().map(|e| format!("@{e}")).collect();
        st.not_enforced.push(format!(
            "not enforced here: file role {} has no files (set them in forge.yaml: files: {{{}: {{set: [...]}}}})",
            names.join(", "),
            empty_roles[0]
        ));
        return Ok(st);
    }
    if rule.is_behaviour() && level == Level::User {
        // decided from a project's session (§8.6): the user-level hook has none
        warnings.push(format!(
            "{}: history and once targets are project-level only",
            rule.id
        ));
        return Ok(st);
    }
    if rule
        .enforce
        .iter()
        .filter(|t| matches!(t, Target::AstGrep(_)))
        .count()
        > 1
    {
        return Err(format!(
            "{}: at most one ast-grep target per rule",
            rule.file
        ));
    }
    let mut targets: Vec<&Target> = rule.enforce.iter().collect();
    targets.sort_by_key(|t| phase(t));
    let tools: Vec<&ToolTarget> = rule
        .enforce
        .iter()
        .filter_map(|t| match t {
            Target::Tool(x) => Some(x),
            _ => None,
        })
        .collect();
    let switched = |out: &Selected, t: &ToolTarget| {
        out.switched_off
            .iter()
            .position(|o| o.tool == t.tool.as_str() && o.expects == t.expects)
    };
    // a rule's keys targets run as one check, and its file targets as another, each at the
    // first one's place (§10.5)
    let checks = forge_packs::model::synthesized_checks(&rule);
    for t in targets {
        let synth;
        let t = match t {
            t if t.synthesized() => {
                let at = rule.enforce.iter().position(|x| std::ptr::eq(x, t));
                match at.and_then(|i| forge_packs::model::synthesized_at(&checks, i)) {
                    Some(c) => {
                        synth = Target::Check(c.clone());
                        &synth
                    }
                    None => continue,
                }
            }
            t => t,
        };
        match t {
            Target::Tool(t) => {
                if let Some(i) = switched(out, t) {
                    out.switched_off[i].rules.push(rule.id.clone());
                    let o = &out.switched_off[i];
                    st.not_enforced.push(format!(
                        "not enforced here: {} {} switched off by {} ({})",
                        t.tool, t.expects, o.pack, o.reason
                    ));
                } else if site.tool_present(&t.tool) {
                    st.audits.push(t.clone());
                    st.enforced
                        .push(format!("{} ({}), audited", t.tool, t.expects));
                } else {
                    // one line per tool, however many of its diagnostics the rule expects
                    let why = format!("not enforced here: {} not configured", t.tool);
                    if !st.not_enforced.contains(&why) {
                        st.not_enforced.push(why);
                    }
                }
            }
            Target::AstGrep(a) => {
                let tool_covers = tools.iter().any(|t| switched(out, t).is_some())
                    || (!tools.is_empty() && tools.iter().any(|t| site.tool_present(&t.tool)));
                if tool_covers {
                    continue;
                }
                if level == Level::User {
                    warnings.push(format!(
                        "{}: ast-grep targets are project-level only",
                        rule.id
                    ));
                    continue;
                }
                let missing = site.missing_needs(&rule, a);
                if !missing.is_empty() {
                    st.not_enforced.push(format!(
                        "not enforced here: the types engine needs {} installed to see the types this rule checks (add it as a development dependency)",
                        missing.join(", ")
                    ));
                    continue;
                }
                let types = a.where_.as_ref().map(|_| {
                    forge_packs::language::get(rule.scope.language.as_str())
                        .and_then(|l| l.types)
                        .map_or_else(String::new, |t| format!(" with types ({})", t.says))
                });
                st.enforced.push(format!(
                    "ast-grep {}{}{}",
                    a.mode,
                    types.unwrap_or_default(),
                    in_dirs(&dirs)
                ));
                st.astgrep = Some(Placed {
                    target: a.clone(),
                    dirs: dirs.clone(),
                });
                st.not_enforced.clear();
            }
            Target::Permission(p) if p.via == forge_packs::model::PermissionVia::Hook => {
                // decided by Forge's PreToolUse hook, which gives the agent the reason: a
                // settings entry would refuse the call first, without it
                st.enforced.push(format!(
                    "permission {} {} (PreToolUse hook)",
                    p.decision, p.rule
                ));
            }
            Target::Permission(p) => {
                out.settings.push(DesiredEntry {
                    entry: SettingsEntry {
                        file: settings_file.to_string(),
                        path: format!("permissions.{}", p.decision),
                        value: serde_json::Value::String(p.rule.clone()),
                    },
                    append: true,
                });
                st.enforced.push(format!(
                    "permission {} {} ({settings_label})",
                    p.decision, p.rule
                ));
            }
            Target::Guard(g) => {
                st.guards.push(g.clone());
                if !st.enforced.iter().any(|e| e.starts_with("guard")) {
                    st.enforced
                        .push(format!("guard {} (PreToolUse Bash)", g.decision));
                }
            }
            Target::Sandbox(s) if s.os.is_some_and(|o| Some(o) != settings.os) => {}
            Target::Sandbox(s) => {
                // the user level turns the sandbox on for every project; a project's rule adds
                // what its own commands need, in this machine's settings file: its values can
                // name this machine's paths ({docker-socket})
                let (file, label) = match level {
                    Level::User => (settings_file, settings_label),
                    Level::Project => (LOCAL_SETTINGS_FILE, LOCAL_SETTINGS_FILE),
                };
                let path = format!("sandbox.{}", s.path);
                let mut push = |value: serde_json::Value, append: bool| {
                    out.settings.push(DesiredEntry {
                        entry: SettingsEntry {
                            file: file.to_string(),
                            path: path.clone(),
                            value,
                        },
                        append,
                    })
                };
                match &s.value {
                    serde_json::Value::Array(items) => {
                        for v in items {
                            match sandbox_value(v) {
                                Ok(vs) => vs.into_iter().for_each(|v| push(v, true)),
                                Err(why) => warnings.push(format!("{}: {why}", rule.id)),
                            }
                        }
                    }
                    v => match sandbox_value(v) {
                        Ok(vs) => vs.into_iter().for_each(|v| push(v, false)),
                        Err(why) => warnings.push(format!("{}: {why}", rule.id)),
                    },
                }
                st.enforced.push(format!("sandbox {} ({label})", s.path));
            }
            Target::Check(c) => {
                if level == Level::User {
                    warnings.push(format!("{}: check targets are project-level only", rule.id));
                    continue;
                }
                // a local rule outside a pack calls the extensions of the active packs (§6.4)
                let outside = !site.set.packs.contains_key(&rule.pack);
                let inactive = outside
                    .then(|| {
                        forge_packs::extension::outside_inactive(c.commands(), &|p| {
                            site.active.packs.iter().any(|a| a.id == p)
                        })
                    })
                    .flatten();
                if let Some(ext) = inactive {
                    st.not_enforced.push(format!(
                        "not enforced here: forge_{} is an extension of pack {}, which is not active here",
                        ext.name, ext.pack
                    ));
                    continue;
                }
                let place = site.check_place(&rule, c);
                if !place.absent.is_empty() {
                    let names: Vec<&str> = place.absent.iter().map(String::as_str).collect();
                    st.not_enforced.push(format!(
                        "not enforced here: {} not configured",
                        names.join(", ")
                    ));
                } else {
                    st.enforced.push(format!(
                        "check {}: {}{}",
                        c.stage,
                        c.run,
                        in_dirs(&place.dirs)
                    ));
                    st.checks.push(Placed {
                        target: c.clone(),
                        dirs: place.dirs,
                    });
                }
            }
            Target::Grep(g) => {
                if level == Level::User {
                    warnings.push(format!("{}: grep targets are project-level only", rule.id));
                    continue;
                }
                st.enforced
                    .push(format!("grep {}{}", g.mode, in_dirs(&dirs)));
                st.greps.push(Placed {
                    target: g.clone(),
                    dirs: dirs.clone(),
                });
            }
            Target::Keys(_)
            | Target::Pair(_)
            | Target::Immutable(_)
            | Target::Forbidden(_)
            | Target::Related(_) => {}
        }
    }
    Ok(st)
}

/// A sandbox target's value with this machine's values in place of its placeholders: a value
/// `{<name>}` naming one of the packs' sandbox values (the builtin data `sandbox_values`,
/// §7.2: `{docker-socket}`) is each path its code finds here, a path under the home directory
/// written `~/…`; an error, the data's `missing`, says why there is none.
fn sandbox_value(v: &serde_json::Value) -> Result<Vec<serde_json::Value>, String> {
    let Some(name) = v
        .as_str()
        .and_then(|s| s.strip_prefix('{'))
        .and_then(|s| s.strip_suffix('}'))
    else {
        return Ok(vec![v.clone()]);
    };
    let values =
        forge_packs::builtin_data::builtin(forge_ecosystems::values::DATA).unwrap_or_default();
    let Some(data) = values.get(name) else {
        return Ok(vec![v.clone()]);
    };
    let code = data["code"].as_str().unwrap_or_default();
    let Some(find) = forge_ecosystems::value(code) else {
        return Err(format!("sandbox value {name}: no code {code}"));
    };
    let missing = || {
        data["missing"]
            .as_str()
            .unwrap_or("this machine has no such value")
            .to_string()
    };
    let home = forge_ecosystems::env_var("HOME").map(std::path::PathBuf::from);
    let paths = find(data, &forge_ecosystems::env_var).ok_or_else(missing)?;
    // `~/…` under the home directory (Claude Code expands it): the same entry, and the same
    // lock, for each teammate with the same layout
    Ok(paths
        .into_iter()
        .map(|p| {
            let rest = home.as_deref().and_then(|h| p.strip_prefix(h).ok());
            serde_json::Value::String(match rest {
                Some(rest) => format!("~/{}", rest.display()),
                None => p.display().to_string(),
            })
        })
        .collect())
}
