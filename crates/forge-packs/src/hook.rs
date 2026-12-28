//! What the guard and a hook read of the packs, one value ([`HookPacks`]): the command models, what the policies in
//! effect judge by, the capabilities' offers, the test blocks, the known servers, the dependency sources. A session saves it with its snapshot
//! (06.10): what a pack file writes is saved as the file's own JSON ([`Saved`]) and read back by the type that read
//! the file, so the guard is the same whether it comes from the catalog or from a snapshot.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Deref;
use std::sync::Arc;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::catalog::Catalog;
use crate::ids::{CapabilityId, CommandId, EcosystemId, FactName, LanguageId, PackId, RuleId, ToolId};
use crate::load::globs;
use crate::model::ast::AstRule;
use crate::model::command::{Command, VERSION};
use crate::model::data::TestBlockId;
use crate::model::ecosystem::{Create, DepSource, Manager, most_specific};
use crate::model::guard::Judges;
use crate::model::items::Offer;
use crate::model::support::Tool;
use crate::model::tool_serve::McpTools;
use crate::model::values::Globs;

/// A value with the JSON it was read from: saved as that JSON, read back by the same type. Two are equal when they
/// are written the same. A clone shares both.
#[derive(Debug)]
pub struct Saved<T> {
    written: Arc<Value>,
    value: Arc<T>,
}

impl<T> Saved<T> {
    /// `value`, read from `written`.
    pub(crate) fn new(written: Value, value: T) -> Saved<T> {
        Saved { written: Arc::new(written), value: Arc::new(value) }
    }
}

impl<T> Clone for Saved<T> {
    fn clone(&self) -> Saved<T> {
        Saved { written: Arc::clone(&self.written), value: Arc::clone(&self.value) }
    }
}

impl<T> Deref for Saved<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> PartialEq for Saved<T> {
    fn eq(&self, other: &Saved<T>) -> bool {
        self.written == other.written
    }
}

impl<T> Serialize for Saved<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.written.serialize(s)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Saved<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Saved<T>, D::Error> {
        let written = Value::deserialize(d)?;
        let value = T::deserialize(&written).map_err(D::Error::custom)?;
        Ok(Saved::new(written, value))
    }
}

/// What the guard reads of an ecosystem (spec 03 Formats).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Ecosystem {
    /// The pack whose file declares it.
    pack: PackId,
    /// The fact naming its package manager.
    manager: Option<FactName>,
    /// The package a project initializer is.
    create: Option<Create>,
    programs: Option<Programs>,
}

/// Where an ecosystem's programs are installed, from a directory of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Programs {
    /// The environment's directory (`node_modules`).
    folder: String,
    /// Its executables' directory (`.bin`).
    bin: String,
    /// An installed package's own manifest (`package.json`).
    manifest: Option<String>,
}

/// A place a program is installed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramPlace {
    /// Its path, from a directory of the project.
    pub path: String,
    /// Whether the program itself is there, installed when it can be run; otherwise its package's manifest, which is
    /// only read.
    pub executable: bool,
}

/// Every command model, found by command name and alias, with what the guard reads of the ecosystems they install
/// from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandModels {
    read: ModelsRead,
    names: HashMap<String, CommandId>,
}

/// What a session saves of [`CommandModels`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct ModelsRead {
    models: BTreeMap<CommandId, Saved<Command>>,
    ecosystems: BTreeMap<EcosystemId, Ecosystem>,
    managers: BTreeMap<String, Manager>,
}

impl CommandModels {
    /// No model: every command is read by the shell grammar alone.
    pub fn none() -> CommandModels {
        CommandModels::default()
    }

    /// The command models, each with its command name (spec 06 Formats). A model's own name is its own whatever
    /// another's other names; two models of one name are refused at load (06.9).
    fn new(read: ModelsRead) -> CommandModels {
        let others = read.models.iter().flat_map(|(id, m)| m.names.iter().map(move |n| (n.clone(), id.clone())));
        let mut names: HashMap<String, CommandId> = others.collect();
        names.extend(read.models.keys().map(|id| (id.to_string(), id.clone())));
        CommandModels { read, names }
    }

    /// The model of the command `name` (a basename): by name or alias, else by the alias its name without its
    /// version has (`python3.12`, `pip3`; 04.103).
    pub fn get(&self, name: &str) -> Option<&Command> {
        self.id(name).and_then(|id| self.read.models.get(id)).map(Deref::deref)
    }

    /// The id of the model [`CommandModels::get`] gives.
    pub fn id(&self, name: &str) -> Option<&CommandId> {
        self.names.get(name).or_else(|| self.names.get(&versions_of(self.versioned_base(name)?)))
    }

    /// The name of the command `name` is a versioned name of (`python` for `python3.12`, 04.103); `None` when `name`
    /// is itself a model's name or no alias stands for its versions.
    pub fn versioned_base<'n>(&self, name: &'n str) -> Option<&'n str> {
        if self.names.contains_key(name) {
            return None;
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        (!base.is_empty() && base != name && self.names.contains_key(&versions_of(base))).then_some(base)
    }

    /// The facts naming the managers a policy of `pack` holds a project to (04.114): of the ecosystems its pack declares,
    /// of every one where it declares none.
    pub fn manager_facts(&self, pack: Option<&PackId>) -> Vec<&FactName> {
        let of = |own: bool| {
            let declared = self.read.ecosystems.values().filter(move |e| !own || Some(&e.pack) == pack);
            declared.filter_map(|e| e.manager.as_ref()).collect::<Vec<_>>()
        };
        Some(of(true)).filter(|own| !own.is_empty()).unwrap_or_else(|| of(false))
    }

    /// The fact naming the manager of the ecosystem `model` installs from.
    pub fn manager_fact(&self, model: &Command) -> Option<&FactName> {
        self.read.ecosystems.get(model.ecosystem.as_ref()?)?.manager.as_ref()
    }

    /// How packages are put into a project where `fact` has this `value`; `None` when nothing says.
    pub fn manager(&self, fact: &FactName, value: &str) -> Option<&Manager> {
        let manager = self.read.managers.get(value)?;
        (self.read.ecosystems.get(&manager.ecosystem)?.manager.as_ref() == Some(fact)).then_some(manager)
    }

    /// The places the program `name` of `model`'s ecosystem is installed in, in the order they are looked at; none
    /// when nothing says where it is.
    pub fn program_places(&self, model: &Command, name: &str) -> Vec<ProgramPlace> {
        let ecosystem = model.ecosystem.as_ref().and_then(|id| self.read.ecosystems.get(id));
        let Some(p) = ecosystem.and_then(|e| e.programs.as_ref()) else { return Vec::new() };
        let program = ProgramPlace { path: format!("{}/{}/{name}", p.folder, p.bin), executable: true };
        let package = |m| ProgramPlace { path: format!("{}/{name}/{m}", p.folder), executable: false };
        std::iter::once(program).chain(p.manifest.as_ref().map(package)).collect()
    }

    /// The package `create x` runs, as `model`'s ecosystem names it.
    pub fn initializer(&self, model: &Command, x: &str) -> Option<String> {
        Some(self.read.ecosystems.get(model.ecosystem.as_ref()?)?.create.as_ref()?.package(x))
    }
}

/// The alias that stands for every version of the command `base`.
fn versions_of(base: &str) -> String {
    format!("{base}{VERSION}")
}

impl Serialize for CommandModels {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.read.serialize(s)
    }
}

impl<'de> Deserialize<'de> for CommandModels {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CommandModels, D::Error> {
        ModelsRead::deserialize(d).map(CommandModels::new)
    }
}

/// A language with test blocks (03.63), and what makes a file one of its files (03.39, 03.40).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockLanguage {
    /// Its name.
    pub id: LanguageId,
    #[serde(serialize_with = "written_names", deserialize_with = "read_names")]
    files: Globs,
    parses: Vec<String>,
    /// Its test block rules, each with what it matches.
    pub blocks: Vec<(TestBlockId, AstRule)>,
}

fn written_names<S: Serializer>(files: &Globs, s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(files.patterns())
}

fn read_names<'de, D: Deserializer<'de>>(d: D) -> Result<Globs, D::Error> {
    globs::names(&Vec::<String>::deserialize(d)?).map_err(|e| D::Error::custom(e.why))
}

impl BlockLanguage {
    /// Those of `languages` the file at `path` is of, the most specific first (03.39).
    pub fn of_path<'l>(languages: &'l [BlockLanguage], path: &str) -> Vec<&'l BlockLanguage> {
        most_specific(languages.iter(), |l| (&l.files, &l.parses), path)
    }
}

impl PartialEq for BlockLanguage {
    fn eq(&self, other: &BlockLanguage) -> bool {
        let of = |l: &BlockLanguage| l.files.patterns().collect::<Vec<_>>();
        (&self.id, &self.parses, &self.blocks) == (&other.id, &other.parses, &other.blocks) && of(self) == of(other)
    }
}

/// An MCP server the packs know by name (`mcp`): how its tools count, whoever set it up (09 "Tool kind").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownServer {
    /// The tool whose file describes it: its name.
    pub tool: ToolId,
    /// Its tools by kind, those refused, and what their inputs say.
    pub tools: McpTools,
}

/// How a server's tool counts (09 "Tool kind").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTool<'a> {
    /// It reads.
    Read,
    /// It edits.
    Edit,
    /// The server's tool file refuses it, with this reason.
    Refused(&'a str),
    /// Its tool file does not say: it may read or change the files it names.
    Undeclared,
}

impl KnownServer {
    /// How its tool `name` counts.
    pub fn kind(&self, name: &str) -> ServerTool<'_> {
        let holds = |tools: &[String]| tools.iter().any(|t| t == name);
        if let Some(r) = self.tools.refused.iter().find(|r| holds(&r.tools)) {
            ServerTool::Refused(&r.says)
        } else if self.tools.edit.contains_key(name) {
            ServerTool::Edit
        } else if holds(&self.tools.read) {
            ServerTool::Read
        } else {
            ServerTool::Undeclared
        }
    }
}

/// What the guard and the hooks' decisions read of the packs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookPacks {
    /// The command models.
    pub commands: CommandModels,
    /// What each policy in effect judges calls by.
    pub policies: BTreeMap<RuleId, Saved<Judges>>,
    /// What each capability in effect offers, in the plan's order.
    pub capabilities: Vec<Offer>,
    /// The languages with test blocks, in name order.
    pub test_blocks: Vec<BlockLanguage>,
    /// The servers known by name.
    pub servers: Vec<KnownServer>,
    /// The dependency sources: which packages an edit adds to a manifest (04.111).
    pub dependencies: Vec<DepSource>,
}

impl Catalog {
    /// What a hook reads of the packs where `policies` and `capabilities` are in effect.
    pub fn hook_packs(&self, policies: &BTreeSet<&RuleId>, capabilities: &[&CapabilityId]) -> HookPacks {
        let judges = |id: &&RuleId| self.policy(id).map(|p| (p.id.clone(), p.judges.clone()));
        HookPacks {
            commands: self.command_models(),
            policies: policies.iter().filter_map(judges).collect(),
            capabilities: capabilities.iter().filter_map(|id| Some(self.capability(id)?.offer.clone())).collect(),
            test_blocks: self.block_languages(),
            servers: self.known_servers(),
            dependencies: self.ecosystems.dependencies.clone(),
        }
    }

    /// Every command model, by command name, with what the guard reads of the ecosystems.
    pub fn command_models(&self) -> CommandModels {
        let ecosystem = |e: &crate::model::ecosystem::Ecosystem| Ecosystem {
            pack: e.pack.clone(),
            manager: e.manager.clone(),
            create: e.create.clone(),
            programs: e.environment.as_ref().and_then(|env| {
                Some(Programs {
                    folder: env.folder.clone()?,
                    bin: env.bin.clone()?,
                    manifest: e.package_manifest.as_ref().map(|m| m.file.clone()),
                })
            }),
        };
        CommandModels::new(ModelsRead {
            models: self.commands.iter().map(|(id, m)| (id.clone(), m.model.clone())).collect(),
            ecosystems: self.ecosystems.ecosystems.iter().map(|(id, e)| (id.clone(), ecosystem(e))).collect(),
            managers: self.ecosystems.managers.clone(),
        })
    }

    /// The languages with test blocks and a grammar, in name order (03.63).
    pub fn block_languages(&self) -> Vec<BlockLanguage> {
        let of = |(id, l): (&LanguageId, &crate::model::ecosystem::Language)| {
            let grammar = l.grammar.as_deref()?;
            let blocks = self.engine.test_blocks.get(id.as_str())?;
            let blocks = blocks.iter().map(|(id, search)| (*id, search.compiled(grammar))).collect();
            Some(BlockLanguage { id: id.clone(), files: l.files.clone(), parses: l.parses.clone(), blocks })
        };
        self.ecosystems.languages.iter().filter_map(of).collect()
    }

    /// The MCP servers the tool files describe, in tool order.
    pub fn known_servers(&self) -> Vec<KnownServer> {
        let of = |t: &Tool| Some(KnownServer { tool: t.id.clone(), tools: t.mcp.as_ref()?.tools.clone() });
        self.tools().filter_map(of).collect()
    }
}
