//! A tool's audit (spec 06 `audit`, 06.104–06.113): whether the project's tool, as configured, reports what a rule
//! expects. The same type is the file's schema and the model.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::Segments;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::model::tool_reader::{LineRead, pattern};
use crate::model::values::Pattern;

/// How a test is handed to the tool, as a word (`stdin`, `file`, `files`).
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "ExampleGiven")]
enum ExampleGiven {
    Stdin,
    File,
    Files,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ExampleConfig")]
struct ExampleConfig {
    file: String,
    text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ExampleConfigEntry")]
struct ExampleConfigEntry {
    config: ExampleConfig,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Example")]
enum ExampleFile {
    Given(ExampleGiven),
    Config(ExampleConfigEntry),
}

/// How a test is handed to the tool (`audit.example`, 06.109).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "ExampleFile")]
#[schemars(with = "ExampleFile")]
pub enum Example {
    /// On standard input.
    Stdin,
    /// As one file, named on the command line.
    File,
    /// As the files of a fixture.
    Files,
    /// In a config file Forge writes to name it.
    Config {
        /// The config file's name.
        file: String,
        /// Its text (`{file}`: the test's file).
        text: String,
    },
}

impl From<ExampleFile> for Example {
    fn from(e: ExampleFile) -> Example {
        match e {
            ExampleFile::Given(ExampleGiven::Stdin) => Example::Stdin,
            ExampleFile::Given(ExampleGiven::File) => Example::File,
            ExampleFile::Given(ExampleGiven::Files) => Example::Files,
            ExampleFile::Config(c) => Example::Config { file: c.config.file, text: c.config.text },
        }
    }
}

/// A skip of the audit's report: a diagnostic matching `pattern` on the `on` template makes the audit `skipped`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditSkip {
    /// The template over the diagnostic's fields.
    pub on: String,
    /// The pattern.
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub pattern: Pattern,
    /// The skip's text.
    pub says: String,
}

/// The audit's reader (06.110): a reader's line reading, with skips that name their text.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct AuditReport {
    /// How the output is read.
    #[serde(flatten)]
    pub read: LineRead,
    /// Skips.
    #[serde(default)]
    pub skips: Vec<AuditSkip>,
}

impl AuditReport {
    /// The skip a diagnostic with these fields matches, if any; `render` fills a skip's `on` template.
    pub fn skip_for(&self, render: impl Fn(&str) -> String) -> Option<&AuditSkip> {
        self.skips.iter().find(|s| s.pattern.is_match(&render(&s.on)))
    }
}

/// Where a code sits in the tool's config: codes matching `code` sit at `pointers` (JSON pointers whose segments'
/// `{group}` placeholders are the pattern's named groups).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeAt {
    /// The code pattern.
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub code: Pattern,
    /// The pointers, tried in order.
    #[serde(deserialize_with = "crate::model::values::pointers")]
    #[schemars(with = "Vec<String>")]
    pub pointers: Vec<Segments>,
    /// Where a code it places has its options (06.146): a pointer with `{code}` and the pattern's named groups.
    #[serde(default, deserialize_with = "crate::model::values::some_pointer")]
    #[schemars(with = "Option<String>")]
    pub options: Option<Segments>,
}

/// Codes on, read from an operation's text: the lines after the line `after`, until the line `until` (both
/// texts, compared with the trimmed line), each code matching `code`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectiveText {
    /// The line that starts the list.
    pub after: String,
    /// The line that ends it.
    pub until: String,
    /// A code (its `code` group, else the whole match).
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub code: Pattern,
}

/// How the audit reads whether a code is on in the config the tool runs with (06.108).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Effective {
    /// An operation printing the effective config (given an empty file in the rule's scope).
    pub op: Option<String>,
    /// How that operation's text names the codes on.
    pub text: Option<EffectiveText>,
    /// Where codes sit in the config.
    #[serde(default)]
    pub at: Vec<CodeAt>,
    /// The levels that count as on (the first is the one Forge writes).
    #[serde(default)]
    pub on: Vec<Value>,
}

/// A plain-sources unit: it has one of `files` and none of `without` (06.105).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "AppliesSources")]
pub struct Sources {
    /// Globs of the sources.
    pub files: Vec<String>,
    /// Top-level files that rule it out.
    pub without: Vec<String>,
}

/// Where the tool applies (06.105).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Applies {
    /// The unit configures the tool through one of these files.
    #[serde(default)]
    pub files: Vec<String>,
    /// A plain-sources unit.
    pub sources: Option<Sources>,
    /// The unit depends on the tool's package, by ecosystem.
    #[serde(default)]
    pub deps: BTreeMap<String, String>,
}

impl Applies {
    /// Whether the tool applies in a unit with these `files` (06.105): one of its config `files` is there, its
    /// `sources` are, or the unit depends on its package (`depends(ecosystem, package)`).
    pub fn applies(&self, files: &[String], depends: impl Fn(&str, &str) -> bool) -> bool {
        let top = |name: &str| files.iter().any(|f| f == name);
        let globbed = |g: &str| Glob::new(g, Dialect::FILES).is_ok_and(|g| files.iter().any(|f| g.is_match(f)));
        let sources = self
            .sources
            .as_ref()
            .is_some_and(|s| s.files.iter().any(|g| globbed(g)) && !s.without.iter().any(|f| top(f)));
        self.files.iter().any(|f| top(f)) || sources || self.deps.iter().any(|(eco, pkg)| depends(eco, pkg))
    }
}

/// The `audit` section.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Audit {
    /// The operation run on each test.
    pub op: String,
    /// How a test is handed over.
    pub example: Example,
    /// The reader.
    pub report: AuditReport,
    /// The config reading.
    pub effective: Option<Effective>,
    /// Where it applies.
    pub applies: Applies,
    /// The reason an unsatisfied audit counts under (06.113).
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub unsatisfied: String,
}
