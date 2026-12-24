//! A tool's audit (spec 06 `audit`, 06.104–06.113): whether the project's tool, as configured, reports what a rule
//! expects. The same type is the file's schema and the model.

use std::collections::BTreeMap;

use forge_core::glob::Glob;
use forge_core::keypath::Segments;
use forge_core::template::{Template, TemplateError};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::ids::{EcosystemId, OpName};
use crate::model::holes::{holes, names};
use crate::model::tool_reader::{FieldHole, LineRead};
use crate::model::values::Pattern;

holes! {
    /// What the name of a config file that names a test names (`example.config.file`).
    ExampleFileHole {
        /// The test file's name without its extension.
        Stem,
    }
    /// What the text of a config file that names a test names (`example.config.text`).
    ExampleTextHole in program {
        /// The test's file.
        File,
    }
}

names! {
    /// What the place of a code in a config names (`effective.at[]`): `code`, or a named group of the entry's pattern.
    CodeAtHole,
}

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
    file: Template<ExampleFileHole>,
    text: Template<ExampleTextHole>,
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
        file: Template<ExampleFileHole>,
        /// Its text.
        text: Template<ExampleTextHole>,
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
pub(crate) struct AuditSkip {
    /// The template over the diagnostic's fields.
    pub(crate) on: Template<FieldHole>,
    /// The pattern.
    pub(crate) pattern: Pattern,
    /// The skip's text, over the diagnostic's fields.
    pub(crate) says: Template<FieldHole>,
}

/// The audit's reader (06.110): a reader's line reading, with skips that name their text.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct AuditReport {
    /// How the output is read.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub read: LineRead,
    /// Skips.
    #[serde(default)]
    pub(crate) skips: Vec<AuditSkip>,
}

impl AuditReport {
    /// What the skip a diagnostic with these fields matches says, if one does.
    pub fn skip_for(&self, fields: &BTreeMap<String, String>) -> Option<String> {
        let fill = |t: &Template<FieldHole>| t.fill(|h| fields.get(h.as_str()).map_or("", String::as_str).into());
        self.skips.iter().find(|s| s.pattern.is_match(&fill(&s.on))).map(|s| fill(&s.says))
    }

    /// The fields its texts name, each with where it is written.
    pub(crate) fn named(&self) -> Vec<(String, &str)> {
        let skips = self.skips.iter().enumerate();
        let texts = skips.flat_map(|(i, s)| [("on", &s.on), ("says", &s.says)].map(|(key, t)| (i, key, t)));
        let named = texts.flat_map(|(i, key, t)| t.holes().map(move |h| (format!("/skips/{i}/{key}"), h.as_str())));
        self.read.named().into_iter().chain(named).collect()
    }
}

/// A JSON pointer into a tool's config, its segments templates of a code and its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePointer(Vec<Template<CodeAtHole>>);

impl CodePointer {
    /// Reads a JSON pointer (RFC 6901).
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn parse(text: &str) -> Result<CodePointer, String> {
        let path = Segments::from_pointer(text).map_err(|e| e.to_string())?;
        let segments = path.segments().iter().map(|s| Template::parse(s)).collect::<Result<_, TemplateError>>();
        segments.map(CodePointer).map_err(|e| e.to_string())
    }

    /// The key path of `code`, whose pattern gave `parts` (its named groups).
    pub fn of(&self, code: &str, parts: &[(&str, &str)]) -> Segments {
        let part = |h: &CodeAtHole| match h.as_str() {
            "code" => code,
            name => parts.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v),
        };
        Segments::new(self.0.iter().map(|s| s.fill(|h| part(h).into())))
    }

    /// Whether it ends in `-`: a list the code is appended to.
    pub fn appends(&self) -> bool {
        self.0.last().is_some_and(|s| s.holes().next().is_none() && s.to_string() == "-")
    }

    /// Its segments before the first that names a part of the code or appends to a list (`-`).
    pub(crate) fn fixed(&self) -> Segments {
        let fixed = self.0.iter().take_while(|s| s.holes().next().is_none()).map(ToString::to_string);
        Segments::new(fixed.take_while(|s| s != "-"))
    }

    /// What it names.
    fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().flat_map(Template::holes).map(CodeAtHole::as_str)
    }
}

impl<'de> Deserialize<'de> for CodePointer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CodePointer, D::Error> {
        CodePointer::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Where a code sits in the tool's config: codes matching `code` sit at `pointers` (JSON pointers whose segments'
/// `{group}` placeholders are the pattern's named groups).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeAt {
    /// The code pattern.
    pub code: Pattern,
    /// The pointers, tried in order.
    #[schemars(with = "Vec<String>")]
    pub pointers: Vec<CodePointer>,
    /// Where a code it places has its options (06.146): a pointer with `{code}` and the pattern's named groups.
    #[schemars(with = "Option<String>")]
    pub options: Option<CodePointer>,
}

impl CodeAt {
    /// The names its pointers cannot fill, each with where it is written: neither `code` nor a group of its pattern.
    pub(crate) fn unknown(&self) -> Vec<(String, &str)> {
        let pointers = self.pointers.iter().enumerate().map(|(i, p)| (format!("/pointers/{i}"), p));
        let all = pointers.chain(self.options.iter().map(|p| ("/options".to_owned(), p)));
        let known = |n: &str| n == "code" || self.code.groups().any(|g| g == n);
        all.flat_map(|(at, p)| p.names().map(move |n| (at.clone(), n))).filter(|(_, n)| !known(n)).collect()
    }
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
    pub code: Pattern,
}

/// How the audit reads whether a code is on in the config the tool runs with (06.108).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Effective {
    /// An operation printing the config the tool runs with, for `{file}`: the rule's test, where it is written.
    #[schemars(with = "Option<String>")]
    pub op: Option<OpName>,
    /// How that operation's text names the codes on.
    pub text: Option<EffectiveText>,
    /// Where codes sit in the config.
    #[serde(default)]
    pub at: Vec<CodeAt>,
    /// The levels that count as on (the first is the one Forge writes).
    #[serde(default)]
    pub on: Vec<Value>,
    /// The levels that leave a code at the tool's own, which the config does not say; `null`: what `op` prints does
    /// not state every code that is on, and this one is not stated.
    #[serde(default)]
    pub own: Vec<Value>,
    /// The settings that switch every code off, whatever its level.
    #[serde(default)]
    pub off: Vec<SwitchedOff>,
}

/// A setting that switches a tool's every code off: the config holds `value` at `pointer`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchedOff {
    /// The setting's JSON pointer.
    #[schemars(with = "String")]
    #[serde(deserialize_with = "pointed")]
    pointer: Segments,
    /// What it holds then.
    value: Value,
}

impl SwitchedOff {
    /// Whether `config` says it.
    pub fn holds(&self, config: &Value) -> bool {
        self.pointer.get(config) == Some(&self.value)
    }
}

fn pointed<'de, D: Deserializer<'de>>(d: D) -> Result<Segments, D::Error> {
    Segments::from_pointer(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// A plain-sources unit: it has one of `files` and none of `without` (06.105).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "AppliesSources")]
pub struct Sources {
    /// Globs of the sources.
    #[schemars(with = "Vec<String>")]
    pub(crate) files: Vec<Glob>,
    /// Top-level files that rule it out.
    pub(crate) without: Vec<String>,
}

/// Where the tool applies (06.105).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Applies {
    /// The unit configures the tool through one of these files.
    #[serde(default)]
    pub(crate) files: Vec<String>,
    /// A plain-sources unit.
    pub(crate) sources: Option<Sources>,
    /// The unit depends on the tool's package, by ecosystem.
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, String>")]
    pub deps: BTreeMap<EcosystemId, String>,
}

impl Applies {
    /// Whether the tool applies in a unit with these `files` (06.105): one of its config `files` is there, its
    /// `sources` are, or the unit depends on its package (`depends(ecosystem, package)`).
    pub fn applies(&self, files: &[String], depends: impl Fn(&EcosystemId, &str) -> bool) -> bool {
        let top = |name: &str| files.iter().any(|f| f == name);
        let globbed = |g: &Glob| files.iter().any(|f| g.is_match(f));
        let sources =
            self.sources.as_ref().is_some_and(|s| s.files.iter().any(globbed) && !s.without.iter().any(|f| top(f)));
        self.files.iter().any(|f| top(f)) || sources || self.deps.iter().any(|(eco, pkg)| depends(eco, pkg))
    }
}

/// The `audit` section.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Audit {
    /// The operation run on each test.
    #[schemars(with = "String")]
    pub op: OpName,
    /// How a test is handed over.
    pub example: Example,
    /// The reader.
    pub report: AuditReport,
    /// The config reading.
    pub effective: Option<Effective>,
    /// Where it applies.
    pub applies: Applies,
}
