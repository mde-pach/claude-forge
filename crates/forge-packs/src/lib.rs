//! Claude Forge's pack loader.
//!
//! Packs stay YAML, the format of record. Three inputs, one loader:
//!
//! - the built-in packs: the repository's `packs/`, embedded in the binary at compile time
//!   and parsed at run time;
//! - local packs: `<repo>/.forge/packs/<id>/`, laid out as built-in packs are;
//! - local rules: `<repo>/.forge/rules/*.yaml`, standalone rules.
//!
//! A pack's id is its directory path; its directory holds `pack.yaml`, `rules/<name>.yaml`
//! (the rule id is `<pack id>/<name>`), `capabilities/<name>.yaml`, `roles/<name>.yaml` (file
//! roles, §15.4: names are global), `adapters/<tool>.yaml` (tool adapters, §16: [`adapter`]),
//! `builtins/<name>.yaml` (builtin data, §6.4: [`builtin_data`]) and an optional `init/`.
//! `rules`, `init`, `capabilities`, `roles`, `adapters`, `offers` and `builtins` are reserved;
//! any other sub-directory is a child pack (with a pack.yaml, at its parent's level) or empty.
//! A user-level pack has no `detect`.
//!
//! Local packs add to the built-in ones: a local pack id may not be a built-in pack's id
//! (an error), and a local pack may require built-in packs. Local rules keep their
//! semantics: one with the id of an active pack's rule replaces it
//! ([`PackSet::select_rules`]). Local roles (`.forge/roles/<name>.yaml`) add a role or replace
//! a pack's; local adapters (`.forge/adapters/<tool>.yaml`) add a tool or replace a pack's
//! adapter of it.
//!
//! Loading parses, validates (`schemas/*.schema.json`, then each target kind's checks) and
//! lints ([`lint`]); a cache directory, when given, keeps the parsed trees ([`cache`]).

pub mod adapter;
pub mod builtin_data;
pub mod cache;
pub mod cli;
pub mod diagnostics;
pub mod ecosystem;
mod error;
pub mod extension;
pub mod files;
pub mod formats;
pub mod glob;
pub mod jsonc;
pub mod keys;
pub mod language;
pub mod lint;
pub mod loader;
mod machinery;
pub mod mcp;
pub mod model;
pub mod moments;
pub mod offer;
pub mod permission;
pub mod provision;
pub mod reader;
pub mod roles;
pub mod schema;
pub mod settings;
pub mod table;
pub mod tree;
pub mod types_engine;
mod validate;
pub mod version;
pub mod yaml;

use std::path::Path;

use include_dir::{Dir, include_dir};
use indexmap::IndexMap;
use serde_json::Value;

pub use crate::cache::CacheOutcome;
pub use crate::error::{ErrorKind, LoadError};
pub use crate::lint::{Finding, LintKind};
pub use crate::loader::Loaded;
pub use crate::model::{Capability, Level, Origin, Pack, PackSource, ProjectConfig, Role, Rule};
pub use crate::roles::RoleDefs;

use crate::loader::Place;
use crate::tree::{Disk, Embedded, Tree};

/// The built-in packs, as the repository's `packs/` directory was at build time.
pub static BUILTIN_PACKS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../packs");

/// A hash of this crate's sources, the shipped schemas and the built-in packs.
pub const BUILD_ID: &str = env!("FORGE_PACKS_BUILD_ID");

/// Local packs and rules, relative to the repository.
pub const LOCAL_PACKS_DIR: &str = ".forge/packs";
pub const LOCAL_RULES_DIR: &str = ".forge/rules";
pub const LOCAL_CAPABILITIES_DIR: &str = ".forge/capabilities";
pub const LOCAL_ROLES_DIR: &str = ".forge/roles";
pub const LOCAL_OFFERS_DIR: &str = ".forge/offers";

#[derive(Debug, Clone, Copy, Default)]
pub struct Options<'a> {
    /// Where parsed trees are cached; None: no cache.
    pub cache_dir: Option<&'a Path>,
}

/// How each tree was loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheReport {
    pub builtin: CacheOutcome,
    /// None when no repository was given.
    pub local: Option<CacheOutcome>,
}

/// The loaded packs: built-in ones first, then local ones, each parent before its children.
#[derive(Debug, Clone, PartialEq)]
pub struct PackSet {
    pub packs: IndexMap<String, Pack>,
    /// `.forge/rules/*.yaml`, by file name.
    pub local_rules: Vec<Rule>,
    /// `.forge/capabilities/*.yaml`, by file name.
    pub local_capabilities: Vec<Capability>,
    /// `.forge/offers/*.yaml`, by file name.
    pub local_offers: Vec<offer::Offer>,
    /// Every file role, by name: every pack's (active or not), local ones replacing them.
    pub roles: RoleDefs,
    pub findings: Vec<Finding>,
    pub cache: CacheReport,
}

/// A file beside an offer's file (its template `name`): built in, or below `repo`.
pub fn offer_file(o: &offer::Offer, repo: &Path, name: &str) -> Option<Vec<u8>> {
    let dir = o.file.rsplit_once('/').map_or("", |(d, _)| d);
    let path = if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    };
    match o.origin {
        model::Origin::Local => std::fs::read(repo.join(path)).ok(),
        model::Origin::Pack if o.file.starts_with(LOCAL_PACKS_DIR) => {
            std::fs::read(repo.join(path)).ok()
        }
        model::Origin::Pack => builtin_file(&path).map(<[u8]>::to_vec),
    }
}

/// A built-in file (an `init/` file, a pack's data), by its path below `packs/`.
pub fn builtin_file(path: &str) -> Option<&'static [u8]> {
    BUILTIN_PACKS.get_file(path).map(|f| f.contents())
}

include!(concat!(env!("OUT_DIR"), "/data_files.rs"));

/// Every built-in pack's data file named `name` (`test-blocks.yaml`), by its path below
/// `packs/`, in path order.
pub fn builtin_data_files(name: &str) -> Vec<(String, &'static [u8])> {
    DATA_FILES
        .iter()
        .filter(|p| p.rsplit('/').next() == Some(name))
        .filter_map(|p| builtin_file(p).map(|b| (p.to_string(), b)))
        .collect()
}

const BUILTIN_PLACE_SHOWN: &str = "packs/";

fn load_builtin_tree(opts: Options) -> Result<(Loaded, CacheOutcome), LoadError> {
    // the build id covers the embedded packs: no need to hash them at run time
    let key = cache::key([("builtin".to_string(), std::borrow::Cow::Borrowed(&b""[..]))]);
    cache::cached(opts.cache_dir, "builtin-packs", &key, || {
        let tree = Embedded::new(&BUILTIN_PACKS);
        let place = builtin_place(&tree);
        let roles = loader::pack_roles(&place)?;
        let defs = loader::merge_roles(&RoleDefs::new(), &roles)?;
        let mut loaded = loader::load_packs_with(&place, &defs)?;
        loaded.roles = roles;
        Ok(loaded)
    })
}

fn builtin_place(tree: &Embedded) -> Place<'_> {
    Place {
        tree,
        prefix: "",
        shown: BUILTIN_PLACE_SHOWN,
        source: PackSource::Builtin,
    }
}

/// The built-in packs' roles alone (no rule is loaded).
pub(crate) fn builtin_roles() -> Result<RoleDefs, LoadError> {
    let tree = Embedded::new(&BUILTIN_PACKS);
    let roles = loader::pack_roles(&builtin_place(&tree))?;
    loader::merge_roles(&RoleDefs::new(), &roles)
}

fn load_local_tree(
    repo: &Path,
    opts: Options,
    builtin_roles: &RoleDefs,
) -> Result<(Loaded, CacheOutcome), LoadError> {
    let packs = Disk(repo.join(LOCAL_PACKS_DIR));
    let rules = Disk(repo.join(LOCAL_RULES_DIR));
    let caps = Disk(repo.join(LOCAL_CAPABILITIES_DIR));
    let roles = Disk(repo.join(LOCAL_ROLES_DIR));
    let offers = Disk(repo.join(LOCAL_OFFERS_DIR));
    let offers_prefix = format!("{LOCAL_OFFERS_DIR}/");
    let packs_prefix = format!("{LOCAL_PACKS_DIR}/");
    let rules_prefix = format!("{LOCAL_RULES_DIR}/");
    let caps_prefix = format!("{LOCAL_CAPABILITIES_DIR}/");
    let roles_prefix = format!("{LOCAL_ROLES_DIR}/");
    let packs_place = Place {
        tree: &packs,
        prefix: &packs_prefix,
        shown: &packs_prefix,
        source: PackSource::Local,
    };
    let rules_place = Place {
        tree: &rules,
        prefix: &rules_prefix,
        shown: &rules_prefix,
        source: PackSource::Local,
    };
    let caps_place = Place {
        tree: &caps,
        prefix: &caps_prefix,
        shown: &caps_prefix,
        source: PackSource::Local,
    };
    let roles_place = Place {
        tree: &roles,
        prefix: &roles_prefix,
        shown: &roles_prefix,
        source: PackSource::Local,
    };
    let offers_place = Place {
        tree: &offers,
        prefix: &offers_prefix,
        shown: &offers_prefix,
        source: PackSource::Local,
    };
    let mut inputs = Vec::new();
    for (place, tree) in [
        (&packs_place, &packs as &dyn Tree),
        (&rules_place, &rules as &dyn Tree),
        (&caps_place, &caps as &dyn Tree),
        (&roles_place, &roles as &dyn Tree),
        (&offers_place, &offers as &dyn Tree),
    ] {
        for f in tree.all_files() {
            let bytes = tree.read(&f).map_err(|e| LoadError {
                file: format!("{}{f}", place.shown),
                kind: ErrorKind::Io,
                message: e,
            })?;
            inputs.push((
                format!("{}{f}", place.prefix),
                bytes.unwrap_or_default().into_owned().into(),
            ));
        }
    }
    let key = cache::key(inputs);
    cache::cached(opts.cache_dir, "local-packs", &key, || {
        let mut local_roles = loader::pack_roles(&packs_place)?;
        local_roles.extend(loader::load_roles_dir(&roles_place)?);
        let defs = loader::merge_roles(builtin_roles, &local_roles)?;
        let mut loaded = loader::load_packs_with(&packs_place, &defs)?;
        loaded.roles = local_roles;
        let rules = loader::load_rules_dir(&rules_place, &defs)?;
        loaded.rules = rules.rules;
        loaded.findings.extend(rules.findings);
        let caps = loader::load_capabilities_dir(&caps_place)?;
        loaded.capabilities = caps.capabilities;
        loaded.findings.extend(caps.findings);
        loaded.offers = loader::load_offers_dir(&offers_place)?.offers;
        Ok(loaded)
    })
}

/// Every pack's `requires`, and its context items' `when.packs`, name loaded packs.
fn check_requires(
    packs: &IndexMap<String, Pack>,
    shown: impl Fn(&Pack) -> String,
) -> Result<(), LoadError> {
    for p in packs.values() {
        if let Some(req) = p.requires.iter().find(|r| !packs.contains_key(*r)) {
            return Err(LoadError {
                file: shown(p),
                kind: ErrorKind::Layout,
                message: format!("pack {}: requires unknown pack {req}", p.id),
            });
        }
        let named = p
            .context
            .iter()
            .filter_map(|c| c.when.as_ref())
            .chain(p.capabilities.iter().filter_map(|c| c.when.as_ref()))
            .flat_map(|w| &w.packs);
        if let Some(unknown) = named.into_iter().find(|n| !packs.contains_key(*n)) {
            return Err(LoadError {
                file: shown(p),
                kind: ErrorKind::Layout,
                message: format!(
                    "pack {}: a context item's or capability's when names unknown pack {unknown}",
                    p.id
                ),
            });
        }
    }
    Ok(())
}

fn pack_file_shown(p: &Pack) -> String {
    match p.source {
        PackSource::Builtin => format!("{BUILTIN_PLACE_SHOWN}{}/pack.yaml", p.dir),
        PackSource::Local => format!("{}/pack.yaml", p.dir),
    }
}

/// The built-in packs.
pub fn load_builtin(opts: Options) -> Result<PackSet, LoadError> {
    load(None, opts)
}

/// The built-in packs, then the repository's local packs and rules (when `repo` is given).
pub fn load(repo: Option<&Path>, opts: Options) -> Result<PackSet, LoadError> {
    let (builtin, builtin_outcome) = load_builtin_tree(opts)?;
    check_requires(&builtin.packs, pack_file_shown)?;
    let roles = loader::merge_roles(&RoleDefs::new(), &builtin.roles)?;
    let mut set = PackSet {
        packs: builtin.packs,
        local_rules: Vec::new(),
        local_capabilities: Vec::new(),
        local_offers: Vec::new(),
        roles,
        findings: builtin.findings,
        cache: CacheReport {
            builtin: builtin_outcome,
            local: None,
        },
    };
    let Some(repo) = repo else {
        check_audited(&set, &adapter::Adapters::builtin())?;
        check_switch_offs(&set, &adapter::Adapters::builtin())?;
        check_extensions(&set)?;
        set.findings.extend(set_lints(&set));
        return Ok(set);
    };
    // the local adapters load (and may fail) with the packs; the checker reads them itself
    let adapters = adapter::Adapters::load(repo)?;
    let (local, local_outcome) = load_local_tree(repo, opts, &set.roles)?;
    set.roles = loader::merge_roles(&set.roles, &local.roles)?;
    for (id, pack) in local.packs {
        if set.packs.contains_key(&id) {
            return Err(LoadError {
                file: pack_file_shown(&pack),
                kind: ErrorKind::Layout,
                message: format!(
                    "pack id \"{id}\" is a built-in pack's; a local pack needs an id of its own"
                ),
            });
        }
        set.packs.insert(id, pack);
    }
    check_requires(&set.packs, pack_file_shown)?;
    check_local_facts(&set.packs, &local.capabilities, &local.rules, repo)?;
    if let Some((c, unknown)) = local.capabilities.iter().find_map(|c| {
        c.when
            .iter()
            .flat_map(|w| &w.packs)
            .find(|n| !set.packs.contains_key(*n))
            .map(|n| (c, n))
    }) {
        return Err(LoadError {
            file: c.file.clone(),
            kind: ErrorKind::Layout,
            message: format!("capability {}: its when names unknown pack {unknown}", c.id),
        });
    }
    set.local_rules = local.rules;
    set.local_capabilities = local.capabilities;
    set.local_offers = local.offers;
    set.findings.extend(local.findings);
    set.cache.local = Some(local_outcome);
    check_audited(&set, &adapters)?;
    check_switch_offs(&set, &adapters)?;
    check_extensions(&set)?;
    set.findings.extend(set_lints(&set));
    Ok(set)
}

/// Extensions (§6.4): only a built-in pack declares them (their code ships with Forge), and a
/// rule calls only the builtins the engine has and the extensions of the packs active wherever
/// its own is.
fn check_extensions(set: &PackSet) -> Result<(), LoadError> {
    for p in set.packs.values() {
        if p.source == PackSource::Local && !p.extensions.is_empty() {
            return Err(LoadError {
                file: pack_file_shown(p),
                kind: ErrorKind::Schema,
                message: "invalid pack: extensions are declared by built-in packs only (their code ships with Forge, §6.4)".into(),
            });
        }
        if p.source == PackSource::Local && !p.offer_code.is_empty() {
            return Err(LoadError {
                file: pack_file_shown(p),
                kind: ErrorKind::Schema,
                message: "invalid pack: offer_code is declared by built-in packs only (its code ships with Forge, §3.5)".into(),
            });
        }
    }
    let rules = set
        .packs
        .values()
        .flat_map(|p| p.rules.iter().map(move |r| (r, p.source)))
        .chain(set.local_rules.iter().map(|r| (r, PackSource::Local)));
    for (rule, source) in rules {
        extension::check_rule(rule, &set.packs, source).map_err(|message| LoadError {
            file: match source {
                PackSource::Builtin => format!("{BUILTIN_PLACE_SHOWN}{}", rule.file),
                PackSource::Local => rule.file.clone(),
            },
            kind: ErrorKind::Rule,
            message,
        })?;
    }
    Ok(())
}

/// The local packs', rules' and capabilities' facts name facts the repository's ecosystem data
/// declares (its local packs' `ecosystem.yaml` included), and their values.
fn check_local_facts(
    packs: &IndexMap<String, Pack>,
    caps: &[Capability],
    rules: &[Rule],
    repo: &Path,
) -> Result<(), LoadError> {
    let local = packs.values().filter(|p| p.source == PackSource::Local);
    if local.clone().next().is_none() && caps.is_empty() && rules.is_empty() {
        return Ok(());
    }
    let data = ecosystem::of(repo)?;
    let vocab = data.fact_values();
    let ids = data.ecosystem_ids();
    for p in local.clone() {
        validate::ecosystems_declared(&(&p.detect, &p.context), &ids).map_err(|e| LoadError {
            file: pack_file_shown(p),
            kind: ErrorKind::Schema,
            message: format!("invalid pack: {e}"),
        })?;
        for r in &p.rules {
            validate::ecosystems_declared(r, &ids).map_err(|e| LoadError {
                file: r.file.clone(),
                kind: ErrorKind::Rule,
                message: format!("invalid rule: {e}"),
            })?;
        }
    }
    for r in rules {
        validate::ecosystems_declared(r, &ids).map_err(|e| LoadError {
            file: r.file.clone(),
            kind: ErrorKind::Rule,
            message: format!("invalid rule: {e}"),
        })?;
    }
    for p in local {
        validate::pack_facts(p, &vocab).map_err(|message| LoadError {
            file: pack_file_shown(p),
            kind: ErrorKind::Schema,
            message,
        })?;
        for c in &p.capabilities {
            validate::validate_capability(c, Some(&vocab)).map_err(|message| LoadError {
                file: c.file.clone(),
                kind: ErrorKind::Schema,
                message,
            })?;
        }
    }
    for c in caps {
        validate::validate_capability(c, Some(&vocab)).map_err(|message| LoadError {
            file: c.file.clone(),
            kind: ErrorKind::Schema,
            message,
        })?;
    }
    for r in rules {
        validate::rule_facts(r, &vocab).map_err(|message| LoadError {
            file: r.file.clone(),
            kind: ErrorKind::Rule,
            message,
        })?;
    }
    Ok(())
}

/// Every `tool` target names an adapter that audits (§11, §16): a pack's, or the project's.
fn check_audited(set: &PackSet, adapters: &adapter::Adapters) -> Result<(), LoadError> {
    let audited: Vec<String> = adapters
        .entries()
        .into_iter()
        .filter(|e| e.audit)
        .map(|e| e.tool)
        .collect();
    let rules = set
        .packs
        .values()
        .flat_map(|p| p.rules.iter().map(move |r| (r, p.source)))
        .chain(set.local_rules.iter().map(|r| (r, PackSource::Local)));
    for (rule, source) in rules {
        for t in &rule.enforce {
            if let model::Target::Tool(t) = t
                && !audited.contains(&t.tool)
            {
                return Err(LoadError {
                    file: match source {
                        PackSource::Builtin => format!("{BUILTIN_PLACE_SHOWN}{}", rule.file),
                        PackSource::Local => rule.file.clone(),
                    },
                    kind: ErrorKind::Rule,
                    message: format!(
                        "invalid rule: no adapter audits {} (the tools a tool target audits: {})",
                        t.tool,
                        audited.join(", ")
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Every pack's `tool_off` names a tool whose adapter switches diagnostics off (`switch_off`),
/// and a diagnostic named as it expects.
fn check_switch_offs(set: &PackSet, adapters: &adapter::Adapters) -> Result<(), LoadError> {
    for p in set.packs.values() {
        for o in p.tool_off.iter().flatten() {
            let off = adapters.get(&o.tool).and_then(|a| a.switch_off.clone());
            let why = match &off {
                None => Some(format!(
                    "tool_off: {}'s adapter says no switch_off, so its diagnostics cannot be switched off",
                    o.tool
                )),
                Some(off) => (!regex::Regex::new(&off.expects)
                    .is_ok_and(|r| r.is_match(&o.expects)))
                .then(|| {
                    format!(
                        "tool_off: {} names {}'s diagnostics as {}",
                        o.expects, o.tool, off.expects
                    )
                }),
            };
            if let Some(message) = why {
                return Err(LoadError {
                    file: match p.source {
                        PackSource::Builtin => format!("{BUILTIN_PLACE_SHOWN}{}/pack.yaml", p.id),
                        PackSource::Local => format!("{LOCAL_PACKS_DIR}/{}/pack.yaml", p.id),
                    },
                    kind: ErrorKind::Schema,
                    message: format!("invalid pack: {message}"),
                });
            }
        }
    }
    Ok(())
}

/// The lints across files: capabilities sharing a `relevant` statement, a `yields_to` naming no
/// capability.
fn set_lints(set: &PackSet) -> Vec<Finding> {
    let caps: Vec<(&Capability, String)> = set
        .packs
        .values()
        .flat_map(|p| {
            p.capabilities.iter().map(move |c| {
                let shown = match p.source {
                    PackSource::Builtin => format!("{BUILTIN_PLACE_SHOWN}{}", c.file),
                    PackSource::Local => c.file.clone(),
                };
                (c, shown)
            })
        })
        .chain(set.local_capabilities.iter().map(|c| (c, c.file.clone())))
        .collect();
    let mut out = lint::duplicate_relevant(&caps);
    out.extend(lint::yields_to(&caps));
    out
}

/// `loadProjectConfig`: the repository's forge.yaml, if it has one.
pub fn load_project_config(repo: &Path) -> Result<Option<ProjectConfig>, LoadError> {
    let file = repo.join("forge.yaml");
    let err = |kind, message: String| LoadError {
        file: "forge.yaml".into(),
        kind,
        message,
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(ErrorKind::Io, e.to_string())),
    };
    let mut parsed = yaml::parse_strict(&text).map_err(|e| err(ErrorKind::Yaml, e.to_string()))?;
    // an empty file, and a key left empty (`accept:` with its entries removed), say nothing
    if parsed.value.is_null() {
        return Ok(None);
    }
    if let Some(obj) = parsed.value.as_object_mut() {
        obj.retain(|_, v| !v.is_null());
    }
    // the sections local packs declare, checked against their shapes
    let local =
        settings::take_local(repo, &mut parsed.value).map_err(|e| err(ErrorKind::Schema, e))?;
    schema::validate(schema::Kind::Project, &parsed.value)
        .map_err(|e| err(ErrorKind::Schema, e))?;
    if let Some(obj) = parsed.value.as_object_mut() {
        obj.extend(local);
    }
    let mut config: ProjectConfig = serde_json::from_value(parsed.value)
        .map_err(|e| err(ErrorKind::Schema, format!("invalid project: {e}")))?;
    config.local = load_local_config(repo)?;
    for (i, a) in config.accept.iter().flatten().enumerate() {
        if a.file.is_none() && a.change.is_none() {
            return Err(err(
                ErrorKind::Schema,
                format!(
                    "invalid project: /accept/{i} ({}): give file, change or both (a rule accepted everywhere is turned off instead: enforce: {{<rule>: {{off: <reason>}}}})",
                    a.rule
                ),
            ));
        }
    }
    Ok(Some(config))
}

/// Where this person's decisions on a repository are: never committed (§5.1).
pub const LOCAL_CONFIG: &str = ".forge/local/forge.yaml";

/// This person's `.forge/local/forge.yaml`, if they have one: read with the project's forge.yaml
/// only, since it enforces what the project leaves to each person or turns off.
pub fn load_local_config(repo: &Path) -> Result<Option<model::LocalConfig>, LoadError> {
    let err = |kind, message: String| LoadError {
        file: LOCAL_CONFIG.into(),
        kind,
        message,
    };
    let text = match std::fs::read_to_string(repo.join(LOCAL_CONFIG)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(ErrorKind::Io, e.to_string())),
    };
    let parsed = yaml::parse_strict(&text).map_err(|e| err(ErrorKind::Yaml, e.to_string()))?;
    if parsed.value.is_null() {
        return Ok(None);
    }
    let local: model::LocalConfig = serde_json::from_value(parsed.value)
        .map_err(|e| err(ErrorKind::Schema, format!("invalid local config: {e}")))?;
    for (id, w) in &local.enforce {
        if *w != model::DecisionWord::Local {
            return Err(err(
                ErrorKind::Schema,
                format!(
                    "invalid local config: /enforce/{id}: only `local` is decided here; the project decides the rest in forge.yaml"
                ),
            ));
        }
    }
    Ok(Some(local))
}

impl PackSet {
    /// The packs from `source`, as JSON (an array, in load order): `forge packs dump`.
    pub fn bundle(&self, source: Option<PackSource>) -> Value {
        Value::Array(
            self.packs
                .values()
                .filter(|p| source.is_none_or(|s| p.source == s))
                .map(|p| serde_json::to_value(p).expect("packs serialize"))
                .collect(),
        )
    }

    /// The pack and its ancestors, root first.
    pub fn lineage(&self, id: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut at = self.packs.get(id);
        while let Some(p) = at {
            out.insert(0, p.id.as_str());
            at = p
                .parent
                .as_deref()
                .and_then(|parent| self.packs.get(parent));
        }
        out
    }

    /// The rules of the active packs (in their order), with local rules applied at project
    /// level: a local rule replaces the pack rule with its id, and is kept when its pack is
    /// active or is no pack at all; one for a known pack that is not active is ignored, with
    /// a warning. Sorted by id (before disables).
    pub fn select_rules<'a>(
        &'a self,
        active: &[&str],
        level: Level,
    ) -> (Vec<&'a Rule>, Vec<String>) {
        let mut by_id: IndexMap<&str, &Rule> = IndexMap::new();
        for id in active {
            for r in self.packs.get(*id).into_iter().flat_map(|p| &p.rules) {
                by_id.insert(&r.id, r);
            }
        }
        let mut warnings = Vec::new();
        if level == Level::Project {
            for r in &self.local_rules {
                if by_id.contains_key(r.id.as_str())
                    || !self.packs.contains_key(&r.pack)
                    || active.contains(&r.pack.as_str())
                {
                    by_id.insert(&r.id, r);
                } else {
                    warnings.push(format!(
                        "{}: pack \"{}\" is not active here; rule {} is ignored",
                        r.file, r.pack, r.id
                    ));
                }
            }
        }
        let mut rules: Vec<&Rule> = by_id.into_values().collect();
        rules.sort_by(|a, b| a.id.cmp(&b.id));
        (rules, warnings)
    }

    /// The capabilities of the active packs (§20.2, gate 1 before `when`), with the local ones
    /// applied as local rules are: one replaces the pack capability with its id, and is kept
    /// when its pack is active or is no pack at all; one for a known pack that is not active is
    /// ignored, with a warning. Project level only. Sorted by id.
    pub fn select_capabilities<'a>(
        &'a self,
        active: &[&str],
        level: Level,
    ) -> (Vec<&'a Capability>, Vec<String>) {
        let mut warnings = Vec::new();
        if level != Level::Project {
            return (Vec::new(), warnings);
        }
        let mut by_id: IndexMap<&str, &Capability> = IndexMap::new();
        for id in active {
            for c in self
                .packs
                .get(*id)
                .into_iter()
                .flat_map(|p| &p.capabilities)
            {
                by_id.insert(&c.id, c);
            }
        }
        for c in &self.local_capabilities {
            if by_id.contains_key(c.id.as_str())
                || !self.packs.contains_key(&c.pack)
                || active.contains(&c.pack.as_str())
            {
                by_id.insert(&c.id, c);
            } else {
                warnings.push(format!(
                    "{}: pack \"{}\" is not active here; capability {} is ignored",
                    c.file, c.pack, c.id
                ));
            }
        }
        let mut caps: Vec<&Capability> = by_id.into_values().collect();
        caps.sort_by(|a, b| a.id.cmp(&b.id));
        (caps, warnings)
    }

    /// The offers of the active packs (§3.5), with the local ones applied as local rules are:
    /// one replaces the pack offer with its id, and is kept when its pack is active or is no
    /// pack at all; one for a known pack that is not active is left out. Project level only.
    /// In asking order (`order`, then id).
    pub fn select_offers<'a>(&'a self, active: &[&str], level: Level) -> Vec<&'a offer::Offer> {
        if level != Level::Project {
            return Vec::new();
        }
        let mut by_id: IndexMap<&str, &offer::Offer> = IndexMap::new();
        for id in active {
            for o in self.packs.get(*id).into_iter().flat_map(|p| &p.offers) {
                by_id.insert(&o.id, o);
            }
        }
        for o in &self.local_offers {
            if by_id.contains_key(o.id.as_str())
                || !self.packs.contains_key(&o.pack)
                || active.contains(&o.pack.as_str())
            {
                by_id.insert(&o.id, o);
            }
        }
        let mut offers: Vec<&offer::Offer> = by_id.into_values().collect();
        offers.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        offers
    }

    /// Whether `id` names an offer of `set` (a pack's, active or not, or a local one).
    pub fn is_offer(&self, id: &str) -> bool {
        self.local_offers.iter().any(|o| o.id == id)
            || self
                .packs
                .values()
                .flat_map(|p| &p.offers)
                .any(|o| o.id == id)
    }

    /// Every capability by id, the local ones replacing pack ones (whatever is active).
    pub fn capability(&self, id: &str) -> Option<&Capability> {
        self.local_capabilities
            .iter()
            .find(|c| c.id == id)
            .or_else(|| {
                self.packs
                    .values()
                    .flat_map(|p| &p.capabilities)
                    .find(|c| c.id == id)
            })
    }
}
