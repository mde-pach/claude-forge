//! Tool configs (spec 06.59–06.68, 10.30, 10.31): Forge's layer `.forge/tools/<file>`, each location's include line
//! or owned keys (proposed as the tool's include setup), and the personal layers of rules this person takes. The
//! texts are forge-tools' renderers'; this module decides which, where, and with what ownership.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::{RuleId, SetupId, ToolId};
use forge_model::{Audience as Binds, Effect, NotInEffect, Plan, UnitId};
use forge_packs::model::Owner;
use forge_packs::model::support::Tool;
use forge_tools::config::{self, ConfigWrite, IncludeEdit, LayerEntry, Layering, RenderError, Within};
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Include, IncludeText, OwnedFile};
use crate::place::{ArtifactPath, KeyPath, PathError};

/// A tool config apply cannot plan.
#[derive(Debug, thiserror::Error)]
pub enum ToolConfigError {
    /// forge-tools cannot render it.
    #[error(transparent)]
    Render(#[from] RenderError),
    /// A rendered path is not an artifact path.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The tool's include setup has no id (its tool file is not a pack's).
    #[error("{0} is a project tool; its include setup needs a pack")]
    NoPack(ToolId),
}

/// One tool's enforcements in effect, by whom they bind.
#[derive(Default)]
struct Uses {
    project: Vec<LayerEntry>,
    personal: Vec<LayerEntry>,
    project_dirs: BTreeSet<String>,
    personal_dirs: BTreeSet<String>,
}

/// `creates(unit)`: the include creates the tool's config in that unit (06.61, R0 200), so an enforcement not in effect
/// only because the tool is configured nowhere there counts: once the include is written, it is.
fn uses<'c>(
    plan: &Plan<'_, 'c>,
    rules: &dyn Fn(&RuleId) -> bool,
    tool: &ToolId,
    creates: &dyn Fn(UnitId) -> bool,
) -> Uses {
    let units = plan.facts().units();
    let mut u = Uses::default();
    for r in plan.rules().filter(|r| rules(&r.rule.id)) {
        let binds = r.binding.audience();
        if binds == Binds::Nobody {
            continue;
        }
        for here in &r.units {
            for e in &here.enforcements {
                let Some(t) = e.enforcement.tool_check() else {
                    continue;
                };
                if t.tool != *tool {
                    continue;
                }
                let dir = units.get(here.unit).dir();
                let codes: Vec<String> = match &e.effect {
                    Effect::InEffect => t.codes.clone(),
                    Effect::SomeCodes { on, .. } => on.iter().map(|c| (*c).to_owned()).collect(),
                    Effect::NotInEffect(NotInEffect::NotConfigured(_))
                        if binds == Binds::Everyone && creates(here.unit) =>
                    {
                        t.codes.clone()
                    }
                    Effect::NotInEffect(_) => continue,
                };
                let entry = LayerEntry {
                    codes,
                    options: t.options.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                    settings: Value::Object(t.settings.clone()),
                };
                let dir = dir.to_owned();
                let (entries, dirs) = match binds {
                    Binds::Everyone => (&mut u.project, &mut u.project_dirs),
                    Binds::ThisPerson | Binds::Nobody => (&mut u.personal, &mut u.personal_dirs),
                };
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
                dirs.insert(dir);
            }
        }
    }
    u
}

/// The include setup of a tool: `<pack of the tool>/tools/<tool>` (spec 05 "Include setup").
fn include_setup(spec: &Tool) -> Result<SetupId, ToolConfigError> {
    match &spec.provenance.owner {
        Owner::Pack(p) => {
            SetupId::parse(&format!("{p}/tools/{}", &spec.id)).map_err(|_| ToolConfigError::NoPack(spec.id.clone()))
        }
        Owner::Project => Err(ToolConfigError::NoPack(spec.id.clone())),
    }
}

fn text_of(edit: IncludeEdit) -> IncludeText {
    match edit {
        IncludeEdit::AlreadyIncluded => IncludeText::Already,
        IncludeEdit::Edited(t) => IncludeText::Edited(t),
        IncludeEdit::Created(t) => IncludeText::Created(t),
        IncludeEdit::Manual(why) => IncludeText::Manual(why),
    }
}

/// The key path of `rest` under a shared file's table.
fn under(table: Option<Vec<String>>, rest: impl IntoIterator<Item = String>) -> KeyPath {
    KeyPath::new(table.unwrap_or_default().into_iter().chain(rest))
}

/// What one tool's config facet makes apply write.
#[derive(Default)]
pub(crate) struct ToolArtifacts {
    pub(crate) files: Vec<OwnedFile>,
    pub(crate) includes: Vec<Include>,
    /// 06.65: the project keys that replace what Forge's layer sets, one line each.
    pub(crate) warnings: Vec<String>,
}

/// The artifacts of every tool with a config facet the plan's rules use (those `rules` keeps).
pub(crate) fn artifacts<'s>(
    plan: &Plan<'_, '_>,
    rules: &dyn Fn(&RuleId) -> bool,
    specs: impl Iterator<Item = &'s Tool>,
    versions: &BTreeMap<ToolId, forge_core::version::Version>,
    actual: &Actual,
) -> Result<ToolArtifacts, ToolConfigError> {
    let root = actual.bases().base().to_path_buf();
    let read = |rel: &str| actual.read_rel(rel);
    let mut out = ToolArtifacts::default();
    for spec in specs {
        let Some(cfg) = &spec.config else { continue };
        let Some(layering) = &cfg.layering else {
            continue;
        };
        // R0 200: only in a unit where the tool applies (06.105), not merely where a rule is active.
        let facts = plan.facts();
        let creates = |unit: UnitId| {
            let u = facts.units().get(unit);
            cfg.create.is_some()
                && config::location(spec, &root, u.dir()).is_none()
                && spec
                    .audit
                    .as_ref()
                    .is_some_and(|a| a.applies.applies(u.files(), |eco, pkg| facts.depends_on(unit, eco, pkg)))
        };
        let mut u = uses(plan, rules, &spec.id, &creates);
        // 06.54: each code under the name the installed release uses (a code too new keeps its name; the audit
        // says so, 06.52).
        if let Some(version) = versions.get(&spec.id) {
            for e in u.project.iter_mut().chain(u.personal.iter_mut()) {
                for c in &mut e.codes {
                    if let Ok(name) = forge_tools::ops::code_on_release(spec, c, version) {
                        *c = name;
                    }
                }
            }
        }
        if !u.project.is_empty() {
            let dirs: Vec<String> = u.project_dirs.iter().cloned().collect();
            let setup = include_setup(spec)?;
            match layering {
                Layering::Include(inc) => {
                    let layer = format!("{}/{}", config::FORGE_LAYERS, inc.file);
                    for dir in &dirs {
                        if let Some(found) = config::location(spec, &root, dir)
                            && let Some(text) = read(&found.file)
                        {
                            for line in config::replaced_keys(spec, &found, &text) {
                                if !out.warnings.contains(&line) {
                                    out.warnings.push(line);
                                }
                            }
                        }
                    }
                    out.files.push(OwnedFile {
                        path: ArtifactPath::base(&layer)?,
                        content: config::render_forge_layer(spec, &u.project)?,
                        mode: FileMode::Plain,
                        audience: Audience::Shared,
                        consent: Consent::None,
                    });
                    for ConfigWrite { file, edit } in config::include_edits(spec, &root, &dirs, &read)? {
                        let table = match config::location(spec, &root, file.rsplit_once('/').map_or("", |(d, _)| d)) {
                            Some(found) if found.file == file => match found.within {
                                Within::Table(t) => Some(t),
                                Within::File | Within::Section(_) => None,
                            },
                            _ => None,
                        };
                        let key = under(table, inc.key.clone());
                        let value = Value::String(config::relative(&file, &layer, inc.dot));
                        out.includes.push(Include {
                            file: ArtifactPath::base(&file)?,
                            tool: spec.id.clone(),
                            setup: setup.clone(),
                            keys: vec![(key, value)],
                            edit: text_of(edit),
                        });
                    }
                }
                Layering::OwnedKeys(owned) => {
                    let codes: Vec<String> = {
                        let mut all: Vec<String> = u.project.iter().flat_map(|e| e.codes.iter().cloned()).collect();
                        all.sort();
                        all.dedup();
                        all
                    };
                    let level = owned_level(&owned.level);
                    for ConfigWrite { file, edit } in config::owned_key_edits(spec, &root, &dirs, &codes, &read)? {
                        let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
                        let prefix = match config::location(spec, &root, dir) {
                            Some(found) if found.file == file => match found.within {
                                Within::Table(t) => Some(t),
                                Within::File | Within::Section(_) => None,
                            },
                            _ => None,
                        };
                        let keys = codes
                            .iter()
                            .map(|c| (under(prefix.clone(), owned.table.iter().cloned()).child(c), level.clone()))
                            .collect();
                        out.includes.push(Include {
                            file: ArtifactPath::base(&file)?,
                            tool: spec.id.clone(),
                            setup: setup.clone(),
                            keys,
                            edit: text_of(edit),
                        });
                    }
                }
            }
        }
        // Personal layers (06.66–06.68): written while a rule this person takes needs one.
        if !u.personal.is_empty() && (cfg.personal.arg.is_some() || cfg.personal.env.is_some()) {
            let mut written: BTreeMap<String, String> = BTreeMap::new();
            for dir in &u.personal_dirs {
                let (path, text) = config::render_personal_layer(spec, &root, dir, &u.personal, &read)?;
                written.entry(path).or_insert(text);
            }
            for (path, text) in written {
                out.files.push(OwnedFile {
                    path: ArtifactPath::base(&path)?,
                    content: text,
                    mode: FileMode::Plain,
                    audience: Audience::Machine,
                    consent: Consent::None,
                });
            }
        }
    }
    // 07.23: the personal directory is kept out of git on every project-level apply.
    {
        out.files.push(OwnedFile {
            path: ArtifactPath::base(PERSONAL_IGNORE)?,
            content: "*\n".to_owned(),
            mode: FileMode::Plain,
            audience: Audience::Machine,
            consent: Consent::None,
        });
    }
    Ok(out)
}

/// The personal directory's ignore file: nothing personal is committed.
const PERSONAL_IGNORE: &str = ".forge/personal/.gitignore";

/// An owned-keys level as written: a string holding a TOML value (`"\"error\""`) reads as that value (as forge-tools
/// writes it).
fn owned_level(v: &Value) -> Value {
    match v {
        Value::String(s) => forge_core::toml_doc::parse(&format!("v = {s}"))
            .ok()
            .and_then(|d| d.get("v").cloned())
            .unwrap_or_else(|| v.clone()),
        other => other.clone(),
    }
}
