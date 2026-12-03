//! Loading a pack tree and rule files (`loadPacks`, `loadRuleFile`, `loadLocalRules` in
//! `src/packs.ts`): parse, validate against the schema, check the layout, type.

use indexmap::IndexMap;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::error::{ErrorKind, LoadError};
use crate::lint::{self, Finding};
use crate::model::{Capability, Origin, Pack, PackSource, Role, Rule, Target};
use crate::offer::Offer;
use crate::roles::{RoleDefs, unknown_default_refs};
use crate::schema::{self, Kind};
use crate::tree::{Tree, join};
use crate::validate;
use crate::yaml::{self, Parsed};

/// Directory names inside a pack that are not child packs.
pub const RESERVED: &[&str] = &[
    "rules",
    "init",
    "capabilities",
    "roles",
    "adapters",
    "languages",
    "offers",
    "builtins",
];

/// What loading one tree gives: packs in load order (each parent before its children,
/// siblings by name), standalone rules, and the lints' findings.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Loaded {
    pub packs: IndexMap<String, Pack>,
    pub rules: Vec<Rule>,
    /// Standalone capabilities (`.forge/capabilities/*.yaml`).
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Standalone offers (`.forge/offers/*.yaml`).
    #[serde(default)]
    pub offers: Vec<Offer>,
    /// The packs' roles (`<pack>/roles/*.yaml`), then the standalone ones (`.forge/roles/`).
    #[serde(default)]
    pub roles: Vec<Role>,
    pub findings: Vec<Finding>,
}

/// Where a tree's files are reported: `prefix` + their path in the tree.
pub struct Place<'a> {
    pub tree: &'a dyn Tree,
    /// Prefix of `dir` and `file` in the loaded packs and rules ("" for the built-in packs,
    /// ".forge/packs/" for local packs).
    pub prefix: &'a str,
    /// Prefix of paths in error messages and findings ("packs/" for the built-in packs).
    pub shown: &'a str,
    pub source: PackSource,
}

impl Place<'_> {
    fn path(&self, rel: &str) -> String {
        format!("{}{rel}", self.prefix)
    }
    fn shown(&self, rel: &str) -> String {
        format!("{}{rel}", self.shown)
    }
    fn err(&self, rel: &str, kind: ErrorKind, message: impl Into<String>) -> LoadError {
        LoadError {
            file: self.shown(rel),
            kind,
            message: message.into(),
        }
    }
    fn text(&self, rel: &str) -> Result<Option<String>, LoadError> {
        match self
            .tree
            .read(rel)
            .map_err(|e| self.err(rel, ErrorKind::Io, e))?
        {
            None => Ok(None),
            Some(bytes) => String::from_utf8(bytes.into_owned())
                .map(Some)
                .map_err(|_| self.err(rel, ErrorKind::Io, "not UTF-8")),
        }
    }
}

/// The facts a built-in place's packs may name; local ones are checked once loaded, against
/// the repository's ecosystem data ([`crate::check_local_facts`]).
fn builtin_vocab(place: &Place) -> Option<&'static crate::ecosystem::FactValues> {
    (place.source == PackSource::Builtin).then(validate::builtin_facts)
}

/// Parses and validates a YAML file against a schema, then types it.
fn parse_file<T: DeserializeOwned>(
    place: &Place,
    rel: &str,
    text: &str,
    kind: Kind,
) -> Result<(T, Parsed), LoadError> {
    let parsed =
        yaml::parse_strict(text).map_err(|e| place.err(rel, ErrorKind::Yaml, e.to_string()))?;
    schema::validate(kind, &parsed.value).map_err(|e| place.err(rel, ErrorKind::Schema, e))?;
    let typed = serde_json::from_value(parsed.value.clone()).map_err(|e| {
        place.err(
            rel,
            ErrorKind::Schema,
            format!(
                "invalid {}: {e} (the schema allows what the loader does not know)",
                kind.as_str()
            ),
        )
    })?;
    Ok((typed, parsed))
}

/// `loadRuleFile`: a rule file, validated, with its target-kind checks.
pub fn load_rule_file(
    place: &Place,
    rel: &str,
    origin: Origin,
    roles: &RoleDefs,
    findings: &mut Vec<Finding>,
) -> Result<Rule, LoadError> {
    let text = place
        .text(rel)?
        .ok_or_else(|| place.err(rel, ErrorKind::Io, "no such file"))?;
    let (mut rule, parsed): (Rule, Parsed) = parse_file(place, rel, &text, Kind::Rule)?;
    validate::validate_rule(&rule, roles).map_err(|e| place.err(rel, ErrorKind::Rule, e))?;
    // a local rule's facts are the repository's, checked once its packs load
    if let Some(vocab) = builtin_vocab(place) {
        validate::rule_facts(&rule, vocab).map_err(|e| place.err(rel, ErrorKind::Rule, e))?;
        validate::ecosystems_declared(&rule, &crate::ecosystem::builtin().ecosystem_ids())
            .map_err(|e| place.err(rel, ErrorKind::Rule, format!("invalid rule: {e}")))?;
    }
    let table = render_tables(place, rel, origin, &mut rule)?;
    rule.file = place.path(rel);
    // a table a rule renders is part of what it says
    rule.hash = hex(&Sha256::digest([text.as_bytes(), &table].concat()));
    rule.origin = origin;
    rule.pack = rule
        .id
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default();
    // findings name the file as errors do
    findings.extend(lint::lint_rule(
        &rule,
        &place.shown(rel),
        &text,
        &parsed.scalars,
        roles,
    ));
    Ok(rule)
}

/// A grep target's `patterns` rendered from its `table` (§6.2): the table is beside the pack's
/// `pack.yaml` (beside the rule for one outside a pack). Returns the table's bytes.
fn render_tables(
    place: &Place,
    rel: &str,
    origin: Origin,
    rule: &mut Rule,
) -> Result<Vec<u8>, LoadError> {
    let mut bytes = Vec::new();
    for t in &mut rule.enforce {
        let Target::Grep(g) = t else { continue };
        let table = match &g.table {
            None => None,
            Some(name) => {
                let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
                let dir = match origin {
                    Origin::Pack => dir
                        .strip_suffix("rules")
                        .map(|d| d.trim_end_matches('/'))
                        .unwrap_or(dir),
                    _ => dir,
                };
                let path = join(dir, name);
                let text = place.text(&path)?.ok_or_else(|| {
                    place.err(
                        rel,
                        ErrorKind::Rule,
                        format!("invalid rule: no table {name} beside the pack (§6.2)"),
                    )
                })?;
                bytes.extend_from_slice(text.as_bytes());
                Some(crate::table::Table::parse(&text).map_err(|e| {
                    place.err(&path, ErrorKind::Rule, format!("invalid table: {e}"))
                })?)
            }
        };
        g.rendered = crate::table::render(g, table.as_ref()).map_err(|e| {
            place.err(
                rel,
                ErrorKind::Rule,
                format!("invalid rule: grep patterns: {e}"),
            )
        })?;
    }
    Ok(bytes)
}

/// A capability file, validated (§20.1).
pub fn load_capability_file(
    place: &Place,
    rel: &str,
    origin: Origin,
    findings: &mut Vec<Finding>,
) -> Result<Capability, LoadError> {
    let text = place
        .text(rel)?
        .ok_or_else(|| place.err(rel, ErrorKind::Io, "no such file"))?;
    let (mut cap, parsed): (Capability, Parsed) = parse_file(place, rel, &text, Kind::Capability)?;
    validate::validate_capability(&cap, builtin_vocab(place))
        .map_err(|e| place.err(rel, ErrorKind::Schema, e))?;
    cap.file = place.path(rel);
    cap.hash = hex(&Sha256::digest(text.as_bytes()));
    cap.origin = origin;
    cap.pack = cap
        .id
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default();
    findings.extend(lint::lint_capability(
        &cap,
        &place.shown(rel),
        &text,
        &parsed.scalars,
    ));
    Ok(cap)
}

/// An offer file, validated (§3.5).
pub fn load_offer_file(place: &Place, rel: &str, origin: Origin) -> Result<Offer, LoadError> {
    let text = place
        .text(rel)?
        .ok_or_else(|| place.err(rel, ErrorKind::Io, "no such file"))?;
    let (mut offer, _): (Offer, Parsed) = parse_file(place, rel, &text, Kind::Offer)?;
    crate::offer::validate(&offer).map_err(|e| place.err(rel, ErrorKind::Schema, e))?;
    offer.file = place.path(rel);
    offer.hash = hex(&Sha256::digest(text.as_bytes()));
    offer.origin = origin;
    offer.pack = offer
        .id
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default();
    Ok(offer)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `loadPacks`: every pack below the tree's root. A directory with a pack.yaml is a pack
/// whose id is its path; its sub-directories with a pack.yaml are its children.
/// `requires` is checked by the caller, once every tree is loaded. The tree's roles add to
/// the built-in ones.
pub fn load_packs(place: &Place) -> Result<Loaded, LoadError> {
    let roles = pack_roles(place)?;
    let defs = merge_roles(crate::roles::builtin(), &roles)?;
    let mut out = load_packs_with(place, &defs)?;
    out.roles = roles;
    Ok(out)
}

/// The packs of a tree, their rules checked against `roles` (every role known); the tree's
/// own roles are read by [`pack_roles`].
pub fn load_packs_with(place: &Place, roles: &RoleDefs) -> Result<Loaded, LoadError> {
    let mut out = Loaded::default();
    for (name, is_dir) in place.tree.list("").unwrap_or_default() {
        if is_dir {
            walk(place, &name, &name, None, roles, &mut out)?;
        }
    }
    Ok(out)
}

/// A role file, validated (§15.4); its name must be its file name.
fn load_role_file(place: &Place, rel: &str, origin: Origin, pack: &str) -> Result<Role, LoadError> {
    let text = place
        .text(rel)?
        .ok_or_else(|| place.err(rel, ErrorKind::Io, "no such file"))?;
    let (mut role, _): (Role, Parsed) = parse_file(place, rel, &text, Kind::Role)?;
    let stem = rel
        .rsplit_once('/')
        .map_or(rel, |(_, f)| f)
        .trim_end_matches(".yaml");
    if role.name != stem {
        return Err(place.err(rel, ErrorKind::Layout, format!("name must be \"{stem}\"")));
    }
    validate::validate_role(&role).map_err(|e| place.err(rel, ErrorKind::Schema, e))?;
    role.file = place.path(rel);
    role.origin = origin;
    role.pack = pack.to_string();
    role.source = place.source;
    Ok(role)
}

/// Every pack's `roles/*.yaml` in a tree, in the order packs load.
pub fn pack_roles(place: &Place) -> Result<Vec<Role>, LoadError> {
    fn visit(place: &Place, dir: &str, out: &mut Vec<Role>) -> Result<(), LoadError> {
        let roles_dir = join(dir, "roles");
        for (f, is_dir) in place.tree.list(&roles_dir).unwrap_or_default() {
            if !is_dir && f.ends_with(".yaml") {
                out.push(load_role_file(
                    place,
                    &join(&roles_dir, &f),
                    Origin::Pack,
                    dir,
                )?);
            }
        }
        for (name, is_dir) in place.tree.list(dir).unwrap_or_default() {
            let sub = join(dir, &name);
            if is_dir && !RESERVED.contains(&name.as_str()) && has_pack_yaml(place, &sub) {
                visit(place, &sub, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for (name, is_dir) in place.tree.list("").unwrap_or_default() {
        if is_dir && has_pack_yaml(place, &name) {
            visit(place, &name, &mut out)?;
        }
    }
    Ok(out)
}

fn has_pack_yaml(place: &Place, dir: &str) -> bool {
    matches!(place.tree.read(&join(dir, "pack.yaml")), Ok(Some(_)))
}

/// The `*.yaml` files of a directory, as standalone roles (`.forge/roles/`).
pub fn load_roles_dir(place: &Place) -> Result<Vec<Role>, LoadError> {
    let mut out = Vec::new();
    for (f, is_dir) in place.tree.list("").unwrap_or_default() {
        if !is_dir && f.ends_with(".yaml") {
            out.push(load_role_file(place, &f, Origin::Local, "")?);
        }
    }
    Ok(out)
}

/// Where a role's file is shown in errors.
pub fn role_shown(r: &Role) -> String {
    match r.source {
        PackSource::Builtin => format!("packs/{}", r.file),
        PackSource::Local => r.file.clone(),
    }
}

/// `base` with `added` roles: a pack's role may not have the name of another pack's; a
/// standalone role (`.forge/roles/`) replaces the pack role with its name. Every role's
/// defaults must name known roles.
pub fn merge_roles(base: &RoleDefs, added: &[Role]) -> Result<RoleDefs, LoadError> {
    let mut out = base.clone();
    for r in added.iter().filter(|r| r.origin == Origin::Pack) {
        if let Some(first) = out.get(&r.name) {
            return Err(LoadError {
                file: role_shown(r),
                kind: ErrorKind::Layout,
                message: format!(
                    "role \"{}\" is also defined in {}; role names are global",
                    r.name,
                    role_shown(first)
                ),
            });
        }
        out.insert(r.name.clone(), r.clone());
    }
    for r in added.iter().filter(|r| r.origin == Origin::Local) {
        out.insert(r.name.clone(), r.clone());
    }
    for r in out.values() {
        if let Some(unknown) = unknown_default_refs(r, &out).first() {
            return Err(LoadError {
                file: role_shown(r),
                kind: ErrorKind::Layout,
                message: if r.part_of.contains(unknown) {
                    format!("role {}: part_of names unknown file role {unknown}", r.name)
                } else {
                    format!(
                        "role {}: default names unknown file role @{unknown}",
                        r.name
                    )
                },
            });
        }
    }
    Ok(out)
}

fn walk(
    place: &Place,
    dir: &str,
    id: &str,
    parent: Option<&str>,
    roles: &RoleDefs,
    out: &mut Loaded,
) -> Result<(), LoadError> {
    let pack_rel = join(dir, "pack.yaml");
    let text = place
        .text(&pack_rel)?
        .ok_or_else(|| place.err(dir, ErrorKind::Layout, "not a pack (no pack.yaml)"))?;
    let (mut pack, parsed): (Pack, Parsed) = parse_file(place, &pack_rel, &text, Kind::Pack)?;
    if pack.id != id {
        return Err(place.err(
            &pack_rel,
            ErrorKind::Layout,
            format!(
                "id \"{}\" must equal its path in the pack tree, \"{id}\"",
                pack.id
            ),
        ));
    }
    for section in pack.settings.keys() {
        if let Some(why) = crate::settings::refused(section, place.source == PackSource::Local) {
            return Err(place.err(&pack_rel, ErrorKind::Schema, why));
        }
    }
    if let Some(parent) = parent.and_then(|p| out.packs.get(p))
        && pack.level != parent.level
    {
        return Err(place.err(
            &pack_rel,
            ErrorKind::Layout,
            format!(
                "level {} differs from parent {} ({})",
                pack.level, parent.id, parent.level
            ),
        ));
    }
    for c in pack
        .detect
        .iter()
        .flat_map(|d| d.content_any.iter().flatten())
    {
        if let Err(e) = fancy_regex::Regex::new(&format!("(?m){}", c.pattern)) {
            return Err(place.err(
                &pack_rel,
                ErrorKind::Schema,
                format!(
                    "detect.content_any pattern {} is not a regular expression: {e}",
                    serde_json::Value::from(c.pattern.as_str())
                ),
            ));
        }
    }
    let rules_dir = join(dir, "rules");
    let mut rules = Vec::new();
    for (f, is_dir) in place.tree.list(&rules_dir).unwrap_or_default() {
        let Some(name) = f.strip_suffix(".yaml") else {
            continue;
        };
        if is_dir {
            continue;
        }
        let rel = join(&rules_dir, &f);
        let rule = load_rule_file(place, &rel, Origin::Pack, roles, &mut out.findings)?;
        if rule.id != format!("{id}/{name}") {
            return Err(place.err(
                &rel,
                ErrorKind::Layout,
                format!("id must be \"{id}/{name}\""),
            ));
        }
        rules.push(rule);
    }
    let caps_dir = join(dir, "capabilities");
    let mut capabilities = Vec::new();
    for (f, is_dir) in place.tree.list(&caps_dir).unwrap_or_default() {
        let Some(name) = f.strip_suffix(".yaml") else {
            continue;
        };
        if is_dir {
            continue;
        }
        let rel = join(&caps_dir, &f);
        let cap = load_capability_file(place, &rel, Origin::Pack, &mut out.findings)?;
        if cap.id != format!("{id}/{name}") {
            return Err(place.err(
                &rel,
                ErrorKind::Layout,
                format!("id must be \"{id}/{name}\""),
            ));
        }
        capabilities.push(cap);
    }
    load_languages(place, dir)?;
    let offers_dir = join(dir, "offers");
    let mut offers = Vec::new();
    for (f, is_dir) in place.tree.list(&offers_dir).unwrap_or_default() {
        let Some(name) = f.strip_suffix(".yaml") else {
            continue;
        };
        if is_dir {
            continue;
        }
        let rel = join(&offers_dir, &f);
        let offer = load_offer_file(place, &rel, Origin::Pack)?;
        if offer.id != format!("{id}/{name}") {
            return Err(place.err(
                &rel,
                ErrorKind::Layout,
                format!("id must be \"{id}/{name}\""),
            ));
        }
        offers.push(offer);
    }
    let context_rel = join(dir, "context.md");
    if place
        .tree
        .read(&context_rel)
        .map_err(|e| place.err(&context_rel, ErrorKind::Io, e))?
        .is_some()
    {
        return Err(place.err(
            &context_rel,
            ErrorKind::Layout,
            "a pack's context is its pack.yaml's `context:` list (items `{id?, text, when?}`), not a context.md file",
        ));
    }
    validate::validate_pack(&pack, builtin_vocab(place))
        .map_err(|e| place.err(&pack_rel, ErrorKind::Schema, e))?;
    if place.source == PackSource::Builtin {
        validate::ecosystems_declared(
            &(&pack.detect, &pack.context),
            &crate::ecosystem::builtin().ecosystem_ids(),
        )
        .map_err(|e| place.err(&pack_rel, ErrorKind::Schema, format!("invalid pack: {e}")))?;
    }
    let init_rel = join(dir, "init");
    pack.dir = place.path(dir);
    pack.parent = parent.map(str::to_string);
    pack.children = Vec::new();
    pack.init_dir = place.tree.is_dir(&init_rel).then(|| place.path(&init_rel));
    pack.rules = rules;
    pack.capabilities = capabilities;
    pack.offers = offers;
    pack.source = place.source;
    out.findings.extend(lint::lint_pack(
        &pack,
        &place.shown(&pack_rel),
        &text,
        &parsed.scalars,
    ));
    out.packs.insert(id.to_string(), pack);
    if let Some(parent) = parent.and_then(|p| out.packs.get_mut(p)) {
        parent.children.push(id.to_string());
    }
    for (name, is_dir) in place.tree.list(dir).unwrap_or_default() {
        if RESERVED.contains(&name.as_str()) || !is_dir {
            continue;
        }
        let sub = join(dir, &name);
        if place
            .tree
            .read(&join(&sub, "pack.yaml"))
            .map_err(|e| place.err(&sub, ErrorKind::Io, e))?
            .is_some()
        {
            walk(place, &sub, &format!("{id}/{name}"), Some(id), roles, out)?;
        } else if !place.tree.list(&sub).unwrap_or_default().is_empty() {
            return Err(place.err(&sub, ErrorKind::Layout, "not a pack (no pack.yaml)"));
        }
    }
    Ok(())
}

/// A pack's `languages/*.yaml` (§6.1): schema, checks, each file named after its language. The
/// built-in ones are indexed at build time ([`crate::language`]), which is what rules read; a
/// local pack declares none.
fn load_languages(place: &Place, dir: &str) -> Result<(), LoadError> {
    let lang_dir = join(dir, "languages");
    for (f, is_dir) in place.tree.list(&lang_dir).unwrap_or_default() {
        let rel = join(&lang_dir, &f);
        if place.source == PackSource::Local {
            return Err(place.err(
                &rel,
                ErrorKind::Layout,
                "a local pack declares no languages: languages are built-in pack data (§6.1)",
            ));
        }
        let Some(name) = f.strip_suffix(".yaml").filter(|_| !is_dir) else {
            continue;
        };
        let text = place
            .text(&rel)?
            .ok_or_else(|| place.err(&rel, ErrorKind::Io, "no such file"))?;
        let (lang, _): (crate::language::LanguageFile, Parsed) =
            parse_file(place, &rel, &text, Kind::Language)?;
        if lang.name != name {
            return Err(place.err(&rel, ErrorKind::Layout, format!("name must be \"{name}\"")));
        }
        lang.check()
            .map_err(|e| place.err(&rel, ErrorKind::Schema, format!("invalid language: {e}")))?;
    }
    Ok(())
}

/// `loadLocalRules`: the `*.yaml` files of a directory, as local rules.
pub fn load_rules_dir(place: &Place, roles: &RoleDefs) -> Result<Loaded, LoadError> {
    let mut out = Loaded::default();
    for (f, is_dir) in place.tree.list("").unwrap_or_default() {
        if is_dir || !f.ends_with(".yaml") {
            continue;
        }
        out.rules.push(load_rule_file(
            place,
            &f,
            Origin::Local,
            roles,
            &mut out.findings,
        )?);
    }
    Ok(out)
}

/// The `*.yaml` files of a directory, as standalone capabilities (`.forge/capabilities/`).
pub fn load_capabilities_dir(place: &Place) -> Result<Loaded, LoadError> {
    let mut out = Loaded::default();
    for (f, is_dir) in place.tree.list("").unwrap_or_default() {
        if is_dir || !f.ends_with(".yaml") {
            continue;
        }
        out.capabilities.push(load_capability_file(
            place,
            &f,
            Origin::Local,
            &mut out.findings,
        )?);
    }
    Ok(out)
}

/// The `*.yaml` files of a directory, as standalone offers (`.forge/offers/`).
pub fn load_offers_dir(place: &Place) -> Result<Loaded, LoadError> {
    let mut out = Loaded::default();
    for (f, is_dir) in place.tree.list("").unwrap_or_default() {
        if is_dir || !f.ends_with(".yaml") {
            continue;
        }
        out.offers.push(load_offer_file(place, &f, Origin::Local)?);
    }
    Ok(out)
}
