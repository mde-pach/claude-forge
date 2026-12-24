//! What the guard and a hook read of the packs, one value ([`HookPacks`]): the command models, what the policies in
//! effect judge by, the capabilities' offers, the test blocks, the known servers, the dependency sources. A session saves it with its snapshot
//! (06.10): what a pack file writes is saved as the file's own JSON ([`Saved`]) and read back by the type that read
//! the file, so the guard is the same whether it comes from the catalog or from a snapshot.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Deref;
use std::sync::Arc;

use indexmap::IndexMap;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::catalog::Catalog;
use crate::ids::{CapabilityId, CommandId, FactName, LanguageId, RuleId, ToolId};
use crate::load::globs;
use crate::model::ast::AstRule;
use crate::model::command::Command;
use crate::model::data::TestBlockId;
use crate::model::ecosystem::{DepSource, most_specific};
use crate::model::items::{Judges, Offer};
use crate::model::tool_serve::{McpEdit, McpTools};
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

/// Every command model, found by command name and alias.
#[derive(Debug, Clone, Default)]
pub struct CommandModels {
    models: BTreeMap<CommandId, Saved<Command>>,
    names: HashMap<String, CommandId>,
}

impl CommandModels {
    /// No model: every command is read by the shell grammar alone.
    pub fn none() -> CommandModels {
        CommandModels::default()
    }

    /// The command models, each with its command name (spec 06 Formats). A model's own name is its own whatever
    /// another's aliases; two models of one alias are refused at load (06.9).
    fn new(models: impl IntoIterator<Item = (CommandId, Saved<Command>)>) -> CommandModels {
        let models: BTreeMap<CommandId, Saved<Command>> = models.into_iter().collect();
        let aliases = models.iter().flat_map(|(id, m)| m.aliases.iter().map(move |a| (a.clone(), id.clone())));
        let mut names: HashMap<String, CommandId> = aliases.collect();
        names.extend(models.keys().map(|id| (id.to_string(), id.clone())));
        CommandModels { models, names }
    }

    /// The model of the command `name` (a basename): by name or alias, else, for a versioned model, by the name
    /// without its version (`python3.12`, `pip3`; 04.103).
    pub fn get(&self, name: &str) -> Option<&Command> {
        self.exact(name).or_else(|| self.versioned_base(name).and_then(|b| self.exact(b)))
    }

    /// The name of the versioned command `name` is a versioned name of (`python` for `python3.12`, 04.103); `None`
    /// when `name` is itself a model's name or no versioned model has it.
    pub fn versioned_base<'n>(&self, name: &'n str) -> Option<&'n str> {
        if self.exact(name).is_some() {
            return None;
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        (!base.is_empty() && base != name).then_some(base).filter(|b| self.exact(b).is_some_and(|m| m.versioned))
    }

    fn exact(&self, name: &str) -> Option<&Command> {
        self.names.get(name).and_then(|id| self.models.get(id)).map(Deref::deref)
    }

    /// The models that are a manager of `fact` or declare dependencies for it, in name order.
    pub fn managing<'a>(&'a self, fact: &'a FactName) -> impl Iterator<Item = (&'a CommandId, &'a Command)> + 'a {
        self.models.iter().map(|(id, m)| (id, &**m)).filter(move |(_, m)| {
            m.manager.as_ref().is_some_and(|x| &x.fact == fact) || m.declared.iter().any(|d| &d.fact == fact)
        })
    }
}

impl PartialEq for CommandModels {
    fn eq(&self, other: &CommandModels) -> bool {
        self.models == other.models
    }
}

impl Serialize for CommandModels {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.models.serialize(s)
    }
}

impl<'de> Deserialize<'de> for CommandModels {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CommandModels, D::Error> {
        BTreeMap::<CommandId, Saved<Command>>::deserialize(d).map(CommandModels::new)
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

/// An MCP server the packs know by name (`serve.mcp`): how its tools count, whoever set it up (09 "Tool kind").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownServer {
    /// The tool whose file describes it.
    pub tool: ToolId,
    /// Its name.
    pub server: String,
    /// Its tools by kind, and those refused.
    pub tools: McpTools,
    /// The input keys naming paths (04.97).
    pub paths: Vec<String>,
    /// What its edit tools' inputs say of the text after the edit, by tool (09.50).
    pub edits: IndexMap<String, McpEdit>,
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
        } else if holds(&self.tools.edit) {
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

    /// Every command model, by command name.
    pub fn command_models(&self) -> CommandModels {
        CommandModels::new(self.commands.iter().map(|(id, m)| (id.clone(), m.model.clone())))
    }

    /// The languages with test blocks and a grammar, in name order (03.63).
    pub fn block_languages(&self) -> Vec<BlockLanguage> {
        let of = |(id, l): (&LanguageId, &crate::model::ecosystem::Language)| {
            let grammar = l.grammar.as_deref()?;
            let blocks = self.engine.test_blocks.get(id.as_str())?;
            let blocks = blocks.iter().map(|b| (b.id, b.compiled(grammar))).collect();
            Some(BlockLanguage { id: id.clone(), files: l.files.clone(), parses: l.parses.clone(), blocks })
        };
        self.ecosystems.languages.iter().filter_map(of).collect()
    }

    /// The MCP servers the tool files describe, in tool order.
    pub fn known_servers(&self) -> Vec<KnownServer> {
        let of = |(id, tool): (&ToolId, &crate::model::support::Tool)| {
            let mcp = tool.serve.as_ref()?.mcp.as_ref()?;
            Some(KnownServer {
                tool: id.clone(),
                server: mcp.server.clone(),
                tools: mcp.tools.clone().unwrap_or_default(),
                paths: mcp.paths.clone(),
                edits: mcp.edits.clone(),
            })
        };
        self.tools.iter().filter_map(of).collect()
    }
}
