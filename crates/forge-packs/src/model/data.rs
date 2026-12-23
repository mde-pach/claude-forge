//! The engine data (spec 03.56, 03 Formats "Engine data"): the data names the engine itself reads, each read once
//! at load into its type. The type is also the schema each file of the name is validated against (02.38),
//! published as `schemas/data/<name>.schema.json` (02 Formats). Its entries stay in [`Catalog::data`] as JSON too,
//! for texts (`{locks[js.pm].exec}`) and pack extensions.
//!
//! [`Catalog::data`]: crate::Catalog::data

use std::collections::BTreeMap;

use forge_core::glob::Glob;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::fields::{OneOrMany, one_or_many, refusal, schema_of};
use crate::ids::DataName;
use crate::model::ast::AstRule;
use crate::model::values::DataFormat;

/// `locks.<manager>` (03.57): what `lock-sync` and `lock-updated` read of a package manager.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    /// Its lock files, in the order it reads them.
    pub files: Vec<String>,
    /// The lock file it creates.
    pub default: String,
    /// The manifest the lock derives from.
    pub manifest: String,
    /// The command that writes the lock, said to the agent.
    pub command: String,
    /// The order its lock is looked for in by `lock-updated`; absent: not looked for.
    pub rank: Option<u32>,
    /// The install that updates the lock; absent: `command`.
    pub install: Option<String>,
    /// How it runs a package's command (read by texts, `{locks[<manager>].exec}`).
    pub exec: Option<String>,
    /// The rule that keeps the lock in sync itself: `lock-updated` leaves it to that rule where it is active.
    pub kept_by: Option<String>,
}

/// `comments.<language>` (03.58): the files of a language and what starts a line that is only a comment.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Comments {
    /// Globs of the files' names or paths.
    #[schemars(with = "Vec<String>")]
    pub files: Vec<Glob>,
    /// What starts a comment line.
    pub prefixes: Vec<String>,
}

/// `hook-managers.<manager>` (10.44): a hook manager Forge adds its commit-time check to.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HookManager {
    /// The order managers are tried in.
    pub rank: u32,
    /// The files whose presence says the project uses it.
    pub detect: Vec<String>,
    /// How to tell it is installed.
    pub installed: Installed,
    /// The command that installs it.
    pub install: String,
    /// Its name, said to the user.
    pub name: Option<String>,
    /// The file the block goes in; absent: the detected one.
    pub file: Option<String>,
    /// The block Forge adds.
    pub block: Block,
}

/// How a hook manager is seen to be installed.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Installed {
    /// Git's pre-commit hook matches a pattern.
    Hook(Hook),
    /// Git's `core.hooksPath` is one of these.
    HooksPath(HooksPath),
}

/// `{hook}`: the pattern git's pre-commit hook matches.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    /// The pattern.
    pub hook: String,
}

/// `{hooks_path}`: the values of git's `core.hooksPath` that say it is installed.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HooksPath {
    /// The paths.
    pub hooks_path: Vec<String>,
}

/// The block a hook manager's file gets.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Block {
    /// A shell hook.
    Shell(Shell),
    /// An entry of a YAML file.
    Yaml(Yaml),
}

/// `shell`.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    /// `shell`.
    Shell,
}

/// `{yaml}`: an entry of a YAML file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Yaml {
    /// Where and what.
    pub yaml: YamlBlock,
}

/// Where a YAML hook block goes and what it is.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YamlBlock {
    /// The mapping path the entry goes under.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub map: Vec<String>,
    /// The list the entry goes in.
    pub list: Option<String>,
    /// The entry's key.
    pub key: Option<String>,
    /// The entry.
    pub entry: Option<String>,
    /// A list item.
    pub item: Option<String>,
    /// Keys whose presence leaves the file alone.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub unless: Vec<String>,
}

/// One rule of `test-blocks.<language>` (03.63): an ast-grep rule object naming a block.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TestBlock {
    /// What the rule matches.
    pub id: TestBlockId,
    /// The ast-grep rule.
    pub rule: Map<String, Value>,
    /// Its constraints.
    pub constraints: Option<Map<String, Value>>,
    /// Its utility rules.
    pub utils: Option<Map<String, Value>>,
}

impl TestBlock {
    /// Its rule, for the `grammar` of its language.
    pub(crate) fn compiled(&self, grammar: &str) -> AstRule {
        AstRule::new(grammar.to_owned(), &self.rule, self.constraints.as_ref(), self.utils.as_ref())
    }
}

/// What a test block rule matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, strum::IntoStaticStr)]
pub enum TestBlockId {
    /// A test.
    #[serde(rename = "forge-test")]
    #[strum(serialize = "forge-test")]
    Test,
    /// A scope around tests (a `describe`, a test class).
    #[serde(rename = "forge-test-scope")]
    #[strum(serialize = "forge-test-scope")]
    Scope,
    /// Test support code (fakes, fixtures, helpers).
    #[serde(rename = "forge-test-support")]
    #[strum(serialize = "forge-test-support")]
    Support,
}

/// The data name of the test blocks (03.63).
pub(crate) const TEST_BLOCKS: &str = "test-blocks";

macro_rules! engine_data {
    ($($(#[$doc:meta])* $field:ident: $name:expr => $ty:ty,)+) => {
        /// The engine data, each name's merged entries by key in its type.
        #[derive(Debug, Clone, Default)]
        pub struct EngineData {
            $($(#[$doc])* pub $field: BTreeMap<String, $ty>,)+
        }

        impl EngineData {
            /// The engine data names, each with the schema of one of its files (a map from key to entry).
            pub(crate) fn schemas() -> Vec<(&'static str, Value)> {
                vec![$(($name, schema_of::<BTreeMap<String, $ty>>()),)+]
            }

            /// Why a file of the data `name` does not read as its type, with where it does not; `None` when it
            /// does, or when `name` is not engine data.
            pub(crate) fn refusal(name: &str, file: &Value) -> Option<(String, String)> {
                $(if name == $name {
                    return refusal::<BTreeMap<String, $ty>>(file);
                })+
                None
            }

            /// The engine data of the merged data (entries that do not read were reported at load).
            pub(crate) fn read(data: &BTreeMap<DataName, BTreeMap<String, Value>>) -> EngineData {
                EngineData { $($field: entries(data, $name),)+ }
            }
        }
    };
}

engine_data! {
    /// `locks` (03.57), by package manager.
    locks: "locks" => Lock,
    /// `comments` (03.58), by language.
    comments: "comments" => Comments,
    /// `config-formats` (03.59): a file name, or `*.<extension>`, to its format.
    config_formats: "config-formats" => DataFormat,
    /// `hook-managers` (10.44), by manager.
    hook_managers: "hook-managers" => HookManager,
    /// `test-blocks` (03.63), by language.
    test_blocks: TEST_BLOCKS => Vec<TestBlock>,
}

fn entries<T: for<'de> Deserialize<'de>>(
    data: &BTreeMap<DataName, BTreeMap<String, Value>>,
    name: &str,
) -> BTreeMap<String, T> {
    let Some(entries) = DataName::parse(name).ok().and_then(|n| data.get(&n)) else {
        return BTreeMap::new();
    };
    entries.iter().filter_map(|(k, v)| Some((k.clone(), T::deserialize(v).ok()?))).collect()
}

impl EngineData {
    /// The format of the file at `path`: the `config-formats` entry of its name, else of `*.<extension>` (03.59).
    pub fn format_of(&self, path: &str) -> Option<DataFormat> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let by_extension = || self.config_formats.get(&format!("*.{}", name.rsplit_once('.')?.1));
        self.config_formats.get(name).or_else(by_extension).copied()
    }

    /// The prefixes of a comment line in `path` (unit-relative): its first language's whose globs match its name
    /// or path; none when no language's do.
    pub fn comment_prefixes(&self, path: &str) -> &[String] {
        let name = path.rsplit('/').next().unwrap_or(path);
        self.comments
            .values()
            .find(|c| c.files.iter().any(|g| g.is_match(name) || g.is_match(path)))
            .map_or(&[], |c| &c.prefixes)
    }
}
