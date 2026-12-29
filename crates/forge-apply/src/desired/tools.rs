//! Tool configs (spec 06.59–06.68, 10.30, 10.31): Forge's layer `.forge/tools/<file>`, each location's include line
//! or owned keys (proposed as the tool's include setup), and the personal layers of rules this person takes. The
//! texts are forge-tools' renderers'; this module decides which, where, and with what ownership.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::ids::{RuleId, ToolId};
use forge_core::version::Version;
use forge_model::{Audience as Binds, Effect, EnforcementHere, NotInEffect, Plan, UnitId};
use forge_packs::model::support::Tool;
use forge_packs::model::tool_config::Config;
use forge_tools::config::{self, ConfigWrite, Extends, FoundConfig, LayerEntry, LayerFiles};
use forge_tools::ops::code_on_release;

use super::{Built, DesiredError};
use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Include, OwnedFile};
use crate::place::{ArtifactPath, PathError};

/// The enforcements of a tool in effect that bind the same people: their layer entries, and the units they are in.
#[derive(Default)]
struct Uses {
    entries: Vec<LayerEntry>,
    dirs: BTreeSet<String>,
}

fn push_new<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// A whole file of Forge's, written as it is.
fn plain(path: &str, content: String, audience: Audience) -> Result<OwnedFile, PathError> {
    Ok(OwnedFile { path: ArtifactPath::base(path)?, content, mode: FileMode::Plain, audience, consent: Consent::None })
}

/// One tool with a `config` section at the release here, the plan, and how the repository's files are read.
struct ToolAt<'a, 'p, 'c> {
    spec: &'a Tool,
    cfg: &'a Config,
    version: Option<&'a Version>,
    plan: &'a Plan<'p, 'c>,
    root: &'a Path,
    read: &'a dyn Fn(&str) -> Option<String>,
}

impl ToolAt<'_, '_, '_> {
    /// Where the project configures the tool for `dir`.
    fn configured(&self, dir: &str) -> Option<FoundConfig> {
        config::location(self.spec, self.root, dir)
    }

    /// Whether the project does not configure the tool for `unit`.
    fn is_unconfigured(&self, unit: UnitId) -> bool {
        self.configured(self.plan.facts().units().get(unit).dir()).is_none()
    }

    /// Whether apply makes the tool configured in that unit (06.61). A tool whose runs Forge can give its layer is
    /// created only in a unit that uses it itself (it depends on the tool's package); elsewhere it is Forge's, its runs
    /// given its layer. Any other tool is created where it applies (06.105).
    fn creates(&self, unit: UnitId) -> bool {
        let own = || match config::forge_runs_layer(self.spec) {
            true => self.plan.uses(self.spec, unit),
            false => self.plan.applies(self.spec, unit),
        };
        self.cfg.create.is_some() && self.is_unconfigured(unit) && own()
    }

    /// Whether the project has, or gets, its own config of the tool for `dir`.
    fn has_config(&self, dir: &str) -> bool {
        let created = || self.plan.facts().units().of_dir(dir).is_some_and(|unit| self.creates(unit));
        self.configured(dir).is_some() || created()
    }

    /// The layer entry of an enforcement of the tool in effect, each code under the name `rename` gives it. `counts`: one
    /// not in effect only because the tool is configured nowhere there counts.
    fn layer_entry(
        &self,
        e: &EnforcementHere<'_>,
        files: &LayerFiles,
        rename: &dyn Fn(&str) -> Option<String>,
        counts: &dyn Fn() -> bool,
    ) -> Option<LayerEntry> {
        let t = e.enforcement.tool_check().filter(|t| t.tool == self.spec.id)?;
        let codes: Vec<&str> = match &e.effect {
            Effect::InEffect => t.codes.iter().map(String::as_str).collect(),
            Effect::SomeCodes { on, .. } => on.clone(),
            Effect::NotInEffect(NotInEffect::NotConfigured { on, .. }) if counts() => on.clone(),
            Effect::NotInEffect(_) => return None,
        };
        LayerEntry::of(t, files.clone(), codes, rename)
    }

    /// What the rules `rules` keeps use of the tool: those that bind everyone, and those this person takes. Where apply
    /// makes the tool configured, or Forge's layer is the tool's, an enforcement for everyone not in effect only because
    /// the tool is configured nowhere there counts: once apply has written, it is.
    fn uses(&self, rules: &dyn Fn(&RuleId) -> bool, warnings: &mut Vec<String>) -> (Uses, Uses) {
        let units = self.plan.facts().units();
        let forges = config::forge_runs_layer(self.spec);
        let carried = |unit: UnitId| self.creates(unit) || (forges && self.is_unconfigured(unit));
        // 06.54: each code under the name the installed release uses; 06.52: a code it does not have yet is left
        // out (the release refuses a config naming it), and said once per tool.
        let too_new = RefCell::new(BTreeMap::<String, String>::new());
        let rename = |code: &str| {
            let name = code_on_release(self.spec, code, self.version).ok();
            if name.is_none() {
                let since = self.spec.codes.since(code).map(ToString::to_string).unwrap_or_default();
                too_new.borrow_mut().insert(code.to_owned(), since);
            }
            name
        };
        let (mut project, mut personal) = (Uses::default(), Uses::default());
        for r in self.plan.rules().filter(|r| rules(&r.rule.id)) {
            let binds = r.binding.audience();
            let uses = match binds {
                Binds::Nobody => continue,
                Binds::Everyone => &mut project,
                Binds::ThisPerson => &mut personal,
            };
            for here in &r.units {
                let counts = || binds == Binds::Everyone && carried(here.unit);
                let (names, paths) = here.scope.at_any_depth(self.plan.facts());
                let files = LayerFiles { names, paths };
                for entry in here.enforcements.iter().filter_map(|e| self.layer_entry(e, &files, &rename, &counts)) {
                    push_new(&mut uses.entries, entry);
                    uses.dirs.insert(units.get(here.unit).dir().to_owned());
                }
            }
        }
        let left: Vec<String> = too_new.into_inner().iter().map(|(c, s)| format!("{c} ≥ {s}")).collect();
        if let (Some(version), false) = (self.version, left.is_empty()) {
            push_new(
                warnings,
                format!(
                    "{tool} {version}: {n} of Forge's codes need a newer {tool}, left out of its config: {list}",
                    tool = self.spec.id,
                    n = left.len(),
                    list = left.join(", ")
                ),
            );
        }
        (project, personal)
    }

    /// `uses` without the units configured for releases before those the tool's file covers (06.159): that config is
    /// the project's, and Forge writes nothing to it.
    fn attachable(&self, mut uses: Uses, warnings: &mut Vec<String>) -> Uses {
        uses.dirs.retain(|dir| {
            let Some(found) = self.configured(dir).filter(|found| found.before) else { return true };
            let from = self.spec.oldest().map_or_else(String::new, ToString::to_string);
            push_new(
                warnings,
                format!(
                    "{}: {} is the config of {} before {from}, which Forge does not attach its settings to; nothing is written to it",
                    self.spec.id, found.file, self.spec.id
                ),
            );
            false
        });
        if uses.dirs.is_empty() { Uses::default() } else { uses }
    }

    /// Adds to `out` what the rules `rules` keeps have written for the tool.
    fn artifacts(&self, rules: &dyn Fn(&RuleId) -> bool, out: &mut Built) -> Result<(), DesiredError> {
        let (project, personal) = self.uses(rules, &mut out.warnings);
        let project = self.attachable(project, &mut out.warnings);
        let personal = self.attachable(personal, &mut out.warnings);
        // The include or owned keys go only where the project has (or gets) its own config (06.61); Forge's layer
        // carries the codes everywhere else.
        let (dirs, forge_only): (Vec<String>, Vec<String>) =
            project.dirs.into_iter().partition(|dir| self.has_config(dir));
        match &self.cfg.extends {
            _ if project.entries.is_empty() => {}
            Some(extends) => self.include_layer(extends, &project.entries, &dirs, out)?,
            None => {
                self.owned_keys(&project.entries, &dirs, out)?;
                if !forge_only.is_empty() {
                    self.owned_layer(&project.entries, out)?;
                }
            }
        }
        // Personal layers (06.66–06.68): written while a rule this person takes needs one.
        if !personal.entries.is_empty() && (self.cfg.flag.is_some() || self.cfg.variable.is_some()) {
            self.personal_layers(&personal.entries, &personal.dirs, out)?;
        }
        Ok(())
    }

    /// The include (or owned keys) `write` puts in the project's config, proposed by the tool's include setup.
    fn include(&self, write: ConfigWrite) -> Result<Include, DesiredError> {
        let ConfigWrite { file, keys, edit } = write;
        let setup = self.spec.include_setup().ok_or_else(|| DesiredError::NoPack(self.spec.id.clone()))?;
        Ok(Include { file: ArtifactPath::base(&file)?, tool: self.spec.id.clone(), setup, keys, declined: false, edit })
    }

    /// Forge's layer of the project's rules, and the include line in the config of each of `dirs`.
    fn include_layer(
        &self,
        extends: &Extends,
        entries: &[LayerEntry],
        dirs: &[String],
        out: &mut Built,
    ) -> Result<(), DesiredError> {
        let (spec, root) = (self.spec, self.root);
        let Some(layer) = config::own_layer(spec) else { return Ok(()) };
        for found in dirs.iter().filter_map(|dir| config::location(spec, root, dir)) {
            let text = (self.read)(&found.file);
            for line in text.iter().flat_map(|text| config::replaced_keys(spec, &found, text)) {
                push_new(&mut out.warnings, line);
            }
        }
        out.desired.files.push(plain(&layer, config::render_layer(spec, entries)?, Audience::Shared)?);
        for write in config::include_edits(spec, extends, root, dirs, self.read)? {
            out.desired.includes.push(self.include(write)?);
        }
        Ok(())
    }

    /// The project's rules' codes as keys at their level in the config of each of `dirs`.
    fn owned_keys(&self, entries: &[LayerEntry], dirs: &[String], out: &mut Built) -> Result<(), DesiredError> {
        let codes: BTreeSet<&str> = entries.iter().flat_map(|e| &e.codes).map(String::as_str).collect();
        for write in config::owned_key_edits(self.spec, self.root, dirs, &codes, self.read)? {
            out.desired.includes.push(self.include(write)?);
        }
        Ok(())
    }

    /// Forge's own layer of a tool whose config extends no file (06.61): the settings of the project's rules, for its runs where
    /// the project has no config for the tool.
    fn owned_layer(&self, entries: &[LayerEntry], out: &mut Built) -> Result<(), DesiredError> {
        let Some(layer) = config::own_layer(self.spec) else { return Ok(()) };
        out.desired.files.push(plain(&layer, config::render_layer(self.spec, entries)?, Audience::Shared)?);
        Ok(())
    }

    /// The personal layer of each of `dirs` (06.66–06.68), the first one rendered for each path.
    fn personal_layers(
        &self,
        entries: &[LayerEntry],
        dirs: &BTreeSet<String>,
        out: &mut Built,
    ) -> Result<(), DesiredError> {
        let mut written: BTreeMap<String, String> = BTreeMap::new();
        for dir in dirs {
            let (path, text) = config::render_personal_layer(self.spec, self.root, dir, entries, self.read)?;
            written.entry(path).or_insert(text);
        }
        for (path, text) in written {
            out.desired.files.push(plain(&path, text, Audience::Machine)?);
        }
        Ok(())
    }
}

/// Adds to `out` the artifacts of every tool with a `config` section the plan's rules use (those `rules` keeps), and
/// the project keys that replace what Forge's layer sets, one line each (06.65).
pub(crate) fn artifacts(
    plan: &Plan<'_, '_>,
    rules: &dyn Fn(&RuleId) -> bool,
    versions: &BTreeMap<ToolId, Version>,
    actual: &Actual,
    out: &mut Built,
) -> Result<(), DesiredError> {
    let read = |rel: &str| actual.read_rel(rel);
    for spec in plan.facts().catalog().tools() {
        // 06.159: the config the release here takes
        let version = versions.get(&spec.id);
        let spec: &Tool = &spec.at_release(version);
        let Some(cfg) = spec.config.as_ref().filter(|cfg| cfg.is_written()) else { continue };
        ToolAt { spec, cfg, version, plan, root: actual.bases().base(), read: &read }.artifacts(rules, out)?;
    }
    // 07.23: the personal directory is kept out of git on every project-level apply.
    out.desired.files.push(plain(PERSONAL_IGNORE, "*\n".to_owned(), Audience::Machine)?);
    Ok(())
}

/// The personal directory's ignore file: nothing personal is committed.
const PERSONAL_IGNORE: &str = ".forge/personal/.gitignore";
