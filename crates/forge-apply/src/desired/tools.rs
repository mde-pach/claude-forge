//! Tool configs (spec 06.59–06.68, 10.30, 10.31): Forge's layer `.forge/tools/<file>`, each location's include line
//! or owned keys (proposed as the tool's include setup), and the personal layers of rules this person takes. The
//! texts are forge-tools' renderers'; this module decides which, where, and with what ownership.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::ids::{RuleId, ToolId};
use forge_model::{Audience as Binds, Effect, EnforcementHere, NotInEffect, Plan, UnitId};
use forge_packs::model::support::Tool;
use forge_tools::config::{self, ConfigWrite, IncludeEdit, LayerEntry, Layering, RenderError, Within};
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Include, OwnedFile};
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

/// The layer entry of an enforcement of `tool` in effect, each code under the name `rename` gives it. `counts`: one
/// not in effect only because the tool is configured nowhere there counts.
fn layer_entry(
    e: &EnforcementHere<'_>,
    tool: &ToolId,
    rename: &dyn Fn(&str) -> Option<String>,
    counts: &dyn Fn() -> bool,
) -> Option<LayerEntry> {
    let t = e.enforcement.tool_check().filter(|t| t.tool == *tool)?;
    let codes: Vec<&str> = match &e.effect {
        Effect::InEffect => t.codes.iter().map(String::as_str).collect(),
        Effect::SomeCodes { on, .. } => on.clone(),
        Effect::NotInEffect(NotInEffect::NotConfigured(_)) if counts() => t.codes.iter().map(String::as_str).collect(),
        Effect::NotInEffect(_) => return None,
    };
    // 06.52: a code the installed release does not have is left out, its options with it; an entry whose codes
    // were all left out is gone (one with settings only stays)
    let asked = !codes.is_empty();
    let codes: Vec<String> = codes.into_iter().filter_map(rename).collect();
    if asked && codes.is_empty() {
        return None;
    }
    let kept = |k: &String| !t.codes.contains(k) || rename(k).is_some();
    Some(LayerEntry {
        codes,
        options: t.options.iter().filter(|(k, _)| kept(k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
        settings: Value::Object(t.settings.clone()),
    })
}

/// `creates(unit)`: apply makes the tool configured in that unit (06.61: the include creates its config, or Forge's
/// layer is the tool's there), so an enforcement not in effect only because the tool is configured nowhere there
/// counts: once apply has written, it is.
fn uses(
    plan: &Plan<'_, '_>,
    rules: &dyn Fn(&RuleId) -> bool,
    tool: &ToolId,
    rename: &dyn Fn(&str) -> Option<String>,
    creates: &dyn Fn(UnitId) -> bool,
) -> Uses {
    let units = plan.facts().units();
    let mut u = Uses::default();
    for r in plan.rules().filter(|r| rules(&r.rule.id)) {
        let binds = r.binding.audience();
        let (entries, dirs) = match binds {
            Binds::Nobody => continue,
            Binds::Everyone => (&mut u.project, &mut u.project_dirs),
            Binds::ThisPerson => (&mut u.personal, &mut u.personal_dirs),
        };
        for here in &r.units {
            let counts = || binds == Binds::Everyone && creates(here.unit);
            for entry in here.enforcements.iter().filter_map(|e| layer_entry(e, tool, rename, &counts)) {
                push_new(entries, entry);
                dirs.insert(units.get(here.unit).dir().to_owned());
            }
        }
    }
    u
}

fn push_new<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// The key path of `rest` under the table the tool's config `file` is found in (a shared file's table).
fn under(spec: &Tool, root: &Path, file: &str, rest: impl IntoIterator<Item = String>) -> KeyPath {
    let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
    let table = match config::location(spec, root, dir) {
        Some(found) if found.file == file => match found.within {
            Within::Table(t) => t,
            Within::File | Within::Section(_) => Vec::new(),
        },
        _ => Vec::new(),
    };
    KeyPath::new(table.into_iter().chain(rest))
}

/// What one tool's config facet makes apply write.
#[derive(Default)]
pub(crate) struct ToolArtifacts {
    pub(crate) files: Vec<OwnedFile>,
    pub(crate) includes: Vec<Include>,
    /// 06.65: the project keys that replace what Forge's layer sets, one line each.
    pub(crate) warnings: Vec<String>,
}

/// A whole file of Forge's, written as it is.
fn plain(path: &str, content: String, audience: Audience) -> Result<OwnedFile, PathError> {
    Ok(OwnedFile { path: ArtifactPath::base(path)?, content, mode: FileMode::Plain, audience, consent: Consent::None })
}

/// One tool, the repository, and how files of it are read.
struct ToolAt<'a> {
    spec: &'a Tool,
    root: &'a Path,
    read: &'a dyn Fn(&str) -> Option<String>,
}

impl ToolAt<'_> {
    /// The include of `keys` in the project's config `file`, proposed by the tool's include setup.
    fn include(&self, file: &str, keys: Vec<(KeyPath, Value)>, edit: IncludeEdit) -> Result<Include, ToolConfigError> {
        let setup = self.spec.include_setup().ok_or_else(|| ToolConfigError::NoPack(self.spec.id.clone()))?;
        Ok(Include { file: ArtifactPath::base(file)?, tool: self.spec.id.clone(), setup, keys, edit })
    }

    /// Forge's layer of the project's rules, and the include line in the config of each of `dirs`.
    fn include_layer(
        &self,
        inc: &config::Include,
        entries: &[LayerEntry],
        dirs: &[String],
        out: &mut ToolArtifacts,
    ) -> Result<(), ToolConfigError> {
        let (spec, root) = (self.spec, self.root);
        let layer = format!("{}/{}", config::FORGE_LAYERS, inc.file);
        for found in dirs.iter().filter_map(|dir| config::location(spec, root, dir)) {
            let text = (self.read)(&found.file);
            for line in text.iter().flat_map(|text| config::replaced_keys(spec, &found, text)) {
                push_new(&mut out.warnings, line);
            }
        }
        out.files.push(plain(&layer, config::render_forge_layer(spec, entries)?, Audience::Shared)?);
        for ConfigWrite { file, edit } in config::include_edits(spec, root, dirs, self.read)? {
            let key = under(spec, root, &file, inc.key.clone());
            let value = Value::String(config::relative(&file, &layer, inc.dot));
            out.includes.push(self.include(&file, vec![(key, value)], edit)?);
        }
        Ok(())
    }

    /// The project's rules' codes as keys at their level in the config of each of `dirs`.
    fn owned_keys(
        &self,
        owned: &config::OwnedKeys,
        entries: &[LayerEntry],
        dirs: &[String],
        out: &mut ToolArtifacts,
    ) -> Result<(), ToolConfigError> {
        let codes: BTreeSet<&String> = entries.iter().flat_map(|e| &e.codes).collect();
        let codes: Vec<String> = codes.into_iter().cloned().collect();
        let level = owned_level(&owned.level);
        for ConfigWrite { file, edit } in config::owned_key_edits(self.spec, self.root, dirs, &codes, self.read)? {
            let table = under(self.spec, self.root, &file, owned.table.iter().cloned());
            let keys = codes.iter().map(|c| (table.child(c), level.clone())).collect();
            out.includes.push(self.include(&file, keys, edit)?);
        }
        Ok(())
    }

    /// Forge's own layer of an owned-keys tool (06.61): the project's rules' codes at their level, for its runs where
    /// the project has no config for the tool.
    fn owned_layer(
        &self,
        owned: &config::OwnedKeys,
        entries: &[LayerEntry],
        out: &mut ToolArtifacts,
    ) -> Result<(), ToolConfigError> {
        let Some(layer) = config::own_layer(self.spec) else { return Ok(()) };
        let codes: BTreeSet<&String> = entries.iter().flat_map(|e| &e.codes).collect();
        let level = owned_level(&owned.level);
        let keys: Vec<(String, Value)> = codes.into_iter().map(|c| (c.clone(), level.clone())).collect();
        let text = config::render_owned(self.spec, &owned.table, &keys)?;
        out.files.push(plain(&layer, text, Audience::Shared)?);
        Ok(())
    }

    /// The personal layer of each of `dirs` (06.66–06.68), the first one rendered for each path.
    fn personal_layers(
        &self,
        entries: &[LayerEntry],
        dirs: &BTreeSet<String>,
        out: &mut ToolArtifacts,
    ) -> Result<(), ToolConfigError> {
        let mut written: BTreeMap<String, String> = BTreeMap::new();
        for dir in dirs {
            let (path, text) = config::render_personal_layer(self.spec, self.root, dir, entries, self.read)?;
            written.entry(path).or_insert(text);
        }
        for (path, text) in written {
            out.files.push(plain(&path, text, Audience::Machine)?);
        }
        Ok(())
    }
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
    let facts = plan.facts();
    let mut out = ToolArtifacts::default();
    for spec in specs {
        // 06.159: the config the release here takes
        let at_release = spec.at_release(versions.get(&spec.id));
        let spec: &Tool = &at_release;
        let Some(cfg) = &spec.config else { continue };
        let Some(layering) = &cfg.layering else { continue };
        // 06.61: a tool whose runs Forge can give its layer is created only in a unit that uses it itself (it
        // depends on the tool's package); elsewhere it is Forge's, its runs given its layer. Any other tool is
        // created where it applies (06.105).
        let forges = config::forge_runs_layer(spec);
        let creates = |unit: UnitId| {
            let u = facts.units().get(unit);
            let depends = |eco: &str, pkg: &str| facts.depends_on(unit, eco, pkg);
            cfg.create.is_some()
                && config::location(spec, &root, u.dir()).is_none()
                && spec.audit.as_ref().is_some_and(|a| {
                    if forges {
                        a.applies.deps.iter().any(|(eco, pkg)| depends(eco, pkg))
                    } else {
                        a.applies.applies(u.files(), depends)
                    }
                })
        };
        // What Forge's layer carries: the units that get the project's config, and those where the tool is Forge's.
        let counts = |unit: UnitId| {
            creates(unit) || (forges && config::location(spec, &root, facts.units().get(unit).dir()).is_none())
        };
        let project_config = |dir: &String| {
            config::location(spec, &root, dir).is_some() || facts.units().of_dir(dir).is_some_and(&creates)
        };
        // 06.54: each code under the name the installed release uses; 06.52: a code it does not have yet is left
        // out (the release refuses a config naming it), and said once per tool.
        let too_new = std::cell::RefCell::new(std::collections::BTreeMap::<String, String>::new());
        let rename = |code: &str| match versions.get(&spec.id) {
            None => Some(code.to_owned()),
            Some(v) => match forge_tools::ops::code_on_release(spec, code, v) {
                Ok(name) => Some(name),
                Err(_) => {
                    let since = spec.codes.since.get(code).map(ToString::to_string).unwrap_or_default();
                    too_new.borrow_mut().insert(code.to_owned(), since);
                    None
                }
            },
        };
        let mut u = uses(plan, rules, &spec.id, &rename, &counts);
        if let (Some(version), false) = (versions.get(&spec.id), too_new.borrow().is_empty()) {
            let left: Vec<String> = too_new.borrow().iter().map(|(c, s)| format!("{c} ≥ {s}")).collect();
            push_new(
                &mut out.warnings,
                format!(
                    "{tool} {version}: {n} of Forge's codes need a newer {tool}, left out of its config: {list}",
                    tool = spec.id,
                    n = left.len(),
                    list = left.join(", ")
                ),
            );
        }
        // 06.159: the config of releases before the tool's first range is the project's; Forge writes nothing to it
        let mut before = |dirs: &mut BTreeSet<String>| {
            dirs.retain(|dir| match config::location(spec, &root, dir) {
                Some(found) if found.before => {
                    let from = spec.oldest().map_or_else(String::new, ToString::to_string);
                    push_new(
                        &mut out.warnings,
                        format!(
                            "{}: {} is the config of {} before {from}, which Forge does not attach its settings to; nothing is written to it",
                            spec.id, found.file, spec.id
                        ),
                    );
                    false
                }
                _ => true,
            });
        };
        before(&mut u.project_dirs);
        before(&mut u.personal_dirs);
        if u.project_dirs.is_empty() {
            u.project.clear();
        }
        if u.personal_dirs.is_empty() {
            u.personal.clear();
        }
        let tool = ToolAt { spec, root: &root, read: &read };
        // The include or owned keys go only where the project has (or gets) its own config (06.61); Forge's layer
        // carries the codes everywhere else.
        let (dirs, forge_only): (Vec<String>, Vec<String>) = u.project_dirs.iter().cloned().partition(project_config);
        match layering {
            _ if u.project.is_empty() => {}
            Layering::Include(inc) => tool.include_layer(inc, &u.project, &dirs, &mut out)?,
            Layering::OwnedKeys(owned) => {
                tool.owned_keys(owned, &u.project, &dirs, &mut out)?;
                if !forge_only.is_empty() {
                    tool.owned_layer(owned, &u.project, &mut out)?;
                }
            }
        }
        // Personal layers (06.66–06.68): written while a rule this person takes needs one.
        if !u.personal.is_empty() && (cfg.personal.arg.is_some() || cfg.personal.env.is_some()) {
            tool.personal_layers(&u.personal, &u.personal_dirs, &mut out)?;
        }
    }
    // 07.23: the personal directory is kept out of git on every project-level apply.
    out.files.push(plain(PERSONAL_IGNORE, "*\n".to_owned(), Audience::Machine)?);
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
