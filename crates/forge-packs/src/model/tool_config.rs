//! Where the project configures a tool, how Forge's settings reach it, and how its codes are written there (spec 06
//! `config`, 06.56–06.69, 06.108, 06.145). The same types are the file's schema and the model: key paths parsed once.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::{KeyPath, Segments, names_of};
use forge_core::pattern::{PatternError, escape};
use forge_core::template::{Template, TemplateError};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, adding, marker, one_or_many, part};
use crate::ids::OpName;
use crate::model::holes::names;
use crate::model::steps::{End, Part};
use crate::model::tool_release::ByRelease;
use crate::model::values::{DataFormat, Pattern};

names! {
    /// What the place of a code in a config names: `code`, or a named group of its entry's pattern.
    CodeHole,
}

/// How Forge reads and edits one config format (spec 06 "Dialect").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
#[schemars(rename = "Dialect")]
pub enum DialectKind {
    /// TOML.
    Toml,
    /// JSON with comments.
    Json,
    /// YAML.
    Yaml,
    /// An ESLint flat config module (`eslint.config.js`): Forge's file is imported.
    EslintFlat,
}

impl DialectKind {
    /// The dialect of a config file known by its name alone, so a recorded include is taken out with no pack read
    /// (10.61). A JavaScript or TypeScript module is an ESLint flat config.
    pub fn of_config(name: &str) -> Option<DialectKind> {
        match name.rsplit_once('.')?.1 {
            "toml" => Some(DialectKind::Toml),
            "json" | "jsonc" => Some(DialectKind::Json),
            "yaml" | "yml" => Some(DialectKind::Yaml),
            "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => Some(DialectKind::EslintFlat),
            _ => None,
        }
    }
}

/// What part of a file a location is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Within {
    /// The whole file (the tool's own).
    File,
    /// A table of a shared file, by its key path (`tool.ruff` is `[tool, ruff]`).
    Table(Segments),
    /// A section of a shared INI file: its `key`, once the loader knows the file's format.
    Section(String),
}

impl Within {
    /// The key path of its settings in the file, a section's its one name; `None` for the whole file.
    pub fn settings(&self) -> Option<Segments> {
        match self {
            Within::File => None,
            Within::Table(t) => Some(t.clone()),
            Within::Section(s) => Some(Segments::new([s])),
        }
    }

    /// The key path of a table location; empty for the whole file or an INI section.
    pub fn table(&self) -> Segments {
        match self {
            Within::Table(t) => t.clone(),
            Within::File | Within::Section(_) => Segments::default(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SharedConfigFile")]
struct SharedFile {
    /// The file's name.
    file: String,
    /// The table or section holding the tool's settings: `tool.ruff`.
    #[schemars(with = "String")]
    key: Segments,
    /// The file is the tool's config even when it does not have the `key`.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    always: bool,
}

#[derive(JsonSchema)]
#[schemars(untagged, rename = "ConfigFile")]
#[expect(dead_code, reason = "the schema of a location")]
enum LocationFile {
    /// A file of the tool's own.
    Own(String),
    /// A part of a file other tools share.
    Shared(SharedFile),
}

/// A place where the project configures the tool.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(with = "LocationFile")]
pub struct Location {
    /// The file name.
    pub file: String,
    /// The file in any directory of the unit, as a glob compiled at load (`**/<file>`).
    pub anywhere: Glob,
    /// Its format, by its name (the `config-formats` data, 03.59); `None` for a module or a file no entry names.
    pub format: Option<DataFormat>,
    /// The part of it.
    pub within: Within,
    /// Whether it counts whenever the file exists, its table or section missing (`always`).
    pub always: bool,
}

impl Location {
    /// The settings `text`, this place's file, holds here: the table's value read in the file's format, the section's
    /// keys, the whole file's text as a string; `Ok(None)` when the part is not there, `Err` when the file does not
    /// parse.
    pub fn read(&self, text: &str) -> Result<Option<Value>, String> {
        match &self.within {
            Within::File => Ok(Some(Value::String(text.to_owned()))),
            Within::Table(table) => {
                let format = self.format.ok_or_else(|| format!("{} has no format", self.file))?;
                Ok(format.settings(text, Some(table))?.filter(Value::is_object))
            }
            Within::Section(section) => DataFormat::Ini.settings(text, Some(&Segments::new([section]))),
        }
    }
}

// a name is a file of the tool's own, a mapping a part of a shared one, each read with its own error
impl<'de> Deserialize<'de> for Location {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Location, D::Error> {
        let (file, within, always) = match Value::deserialize(d)? {
            Value::String(file) => (file, Within::File, false),
            shared => {
                let SharedFile { file, key, always } = part(&shared, "").map_err(serde::de::Error::custom)?;
                (file, Within::Table(key), always)
            }
        };
        let anywhere = Glob::new(&format!("**/{file}"), Dialect::Files).map_err(serde::de::Error::custom)?;
        // the loader says its format, once the packs' data is read
        Ok(Location { file, anywhere, format: None, within, always })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ExtendsKey")]
struct ExtendsKey {
    /// The key of the tool's settings that names the files they extend.
    key: String,
    /// The key holds a list of files, not one.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    list: bool,
}

#[derive(JsonSchema)]
#[schemars(untagged, rename = "Extends")]
#[expect(dead_code, reason = "the schema of `extends`")]
enum ExtendsFile {
    /// The config is a program: it imports the file.
    Import(True),
    /// A key names it.
    Key(ExtendsKey),
}

/// How one config of the tool extends another file (06.61).
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(with = "ExtendsFile")]
pub struct Extends {
    /// The key that names the file; `None`: the config is a module, which imports it.
    pub key: Option<String>,
    /// Whether the key holds a list of paths (else one path).
    pub list: bool,
}

// `true` is the one, a mapping the other, each read with its own error
impl<'de> Deserialize<'de> for Extends {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Extends, D::Error> {
        let read = match Value::deserialize(d)? {
            word @ Value::Bool(_) => part::<True>(&word, "").map(|True| Extends { key: None, list: false }),
            key => part(&key, "").map(|ExtendsKey { key, list }| Extends { key: Some(key), list }),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// A place in the tool's config that depends on the code: a key path whose names hold `{code}` or a named group of
/// its entry's pattern, `+` at its end adding to the list there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePath {
    names: Vec<Template<CodeHole>>,
    /// Whether the code is added to the list at the path, instead of having a level there.
    pub adds: bool,
}

impl CodePath {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn parse(text: &str) -> Result<CodePath, String> {
        let (path, adds) = adding(text);
        let names = names_of(path)?.iter().map(|n| Template::parse(n)).collect::<Result<_, TemplateError>>();
        Ok(CodePath { names: names.map_err(|e| e.to_string())?, adds })
    }

    /// The key path of `code`, whose pattern gave `parts` (its named groups).
    pub fn of(&self, code: &str, parts: &[(&str, &str)]) -> Segments {
        let name = |h: &CodeHole| match h.as_str() {
            "code" => code,
            name => parts.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v),
        };
        Segments::new(self.names.iter().map(|n| n.fill(|h| name(h).into())))
    }

    /// Its names before the first that depends on the code.
    pub fn fixed(&self) -> Segments {
        Segments::new(self.names.iter().take_while(|n| n.holes().next().is_none()).map(ToString::to_string))
    }

    /// What it depends on.
    fn holes(&self) -> impl Iterator<Item = &str> {
        self.names.iter().flat_map(Template::holes).map(CodeHole::as_str)
    }
}

impl<'de> Deserialize<'de> for CodePath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CodePath, D::Error> {
        CodePath::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Where the tool's config switches a code on, its settings being the root. A path names one key, a name holding
/// `.` in quotes; `{code}` is the code, `{<group>}` a named group of the pattern `code`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "CodePlace")]
pub struct CodeAt {
    /// The codes it is about; without it, every code no entry before takes.
    pub code: Option<Pattern>,
    /// The key holding the code's level, or a list the code is in, written with `+` at its end
    /// (`lint.extend-select+`). Of several, where the config may say it: Forge writes at the first.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub on_at: Vec<CodePath>,
    /// The key holding the code's options.
    #[schemars(with = "Option<String>")]
    pub options_at: Option<CodePath>,
    /// A key which, set in the project's config, replaces the list Forge adds the codes to: apply says to use that
    /// list instead.
    #[schemars(with = "Option<String>")]
    pub hidden_by: Option<Segments>,
    /// The keys, relative to the tool's settings, holding the codes its config selects, each a whole code or the start of
    /// several (ruff's `F`): what a rule's `only_if` asks about.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub selected_by: Vec<KeyPath>,
    /// The word that selects every code there.
    pub all: Option<String>,
    /// The codes selected where those keys hold none, release by release.
    #[serde(default)]
    pub by_default: ByRelease<Vec<String>>,
}

impl CodeAt {
    /// The named groups of `code`, when it is one of its codes.
    pub fn parts<'t>(&self, code: &'t str) -> Option<Vec<(&str, &'t str)>> {
        self.code.as_ref().map_or_else(|| Some(Vec::new()), |pattern| pattern.fields(code))
    }

    /// Its paths, each with where it is written.
    fn paths(&self) -> impl Iterator<Item = (String, &CodePath)> {
        let on = self.on_at.iter().enumerate().map(|(i, p)| (format!("/on_at/{i}"), p));
        on.chain(self.options_at.iter().map(|p| ("/options_at".to_owned(), p)))
    }

    /// The keys, relative to the tool's settings, that hold its codes or their options, or replace them.
    pub(crate) fn keys(&self) -> impl Iterator<Item = Segments> {
        self.paths().map(|(_, p)| p.fixed()).chain(self.hidden_by.clone()).filter(|k| !k.is_empty())
    }

    /// What is wrong in it, each with where it is written.
    fn wrong(&self) -> Vec<(String, String)> {
        let known = |n: &str| n == "code" || self.code.iter().flat_map(Pattern::groups).any(|g| g == n);
        let mut out = Vec::new();
        for (at, path) in self.paths() {
            for name in path.holes().filter(|n| !known(n)) {
                let why = format!("{{{name}}} is neither the code nor a named group of its pattern (06.145)");
                out.push((at.clone(), why));
            }
        }
        if self.on_at.is_empty() {
            out.push(("/on_at".to_owned(), "it says no place for its codes (06.145)".to_owned()));
        }
        if self.options_at.as_ref().is_some_and(|p| p.adds) {
            out.push((
                "/options_at".to_owned(),
                "a code's options are at a key, not added to a list (06.146)".to_owned(),
            ));
        }
        if self.hidden_by.is_some() && !self.on_at.first().is_some_and(|p| p.adds) {
            let why = "it is about codes added to a list: `on_at` ends with `+` (06.65)";
            out.push(("/hidden_by".to_owned(), why.to_owned()));
        }
        let of_selected = [("/all", self.all.is_some()), ("/by_default", self.by_default.values().next().is_some())];
        for (at, _) in of_selected.iter().filter(|(_, given)| *given && self.selected_by.is_empty()) {
            out.push(((*at).to_owned(), "it is about the codes `selected_by` holds (06.167)".to_owned()));
        }
        out
    }
}

/// An operation whose text lists the codes that are on.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(try_from = "ShownText")]
#[schemars(with = "ShownText", rename = "ShownCodes")]
pub struct ShownCodes {
    /// The operation.
    op: OpName,
    /// The list, from the line before it.
    list: Part,
    /// A code in a line of it: its group `code`, else the whole match.
    code: Pattern,
}

/// An operation whose text lists the codes that are on.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ShownText {
    /// The operation.
    #[schemars(with = "String")]
    op: OpName,
    /// The line before the list.
    after: String,
    /// The line after the list.
    until: String,
    /// A code in a line between: its group `code`, else the whole match.
    code: Pattern,
}

impl TryFrom<ShownText> for ShownCodes {
    type Error = PatternError;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(ShownText { op, after, until, code }: ShownText) -> Result<ShownCodes, PatternError> {
        let line = |text: &str| Pattern::new(&format!(r"^\s*{}\s*$", escape(text.trim())));
        Ok(ShownCodes { op, list: Part { from: line(&after)?, end: End::Until(line(&until)?) }, code })
    }
}

impl ShownCodes {
    /// The codes that `output` lists, each once.
    pub fn read(&self, output: &str) -> Vec<String> {
        let lines: Vec<&str> = output.lines().collect();
        let list = self.list.ranges(&lines).into_iter().next().map_or(0..0, |list| list.start + 1..list.end);
        let mut out = Vec::new();
        for c in lines[list].iter().flat_map(|l| self.code.captures_iter(l)) {
            let code = c.name("code").or_else(|| c.get(0)).map_or("", |m| m.as_str()).to_owned();
            if !out.contains(&code) {
                out.push(code);
            }
        }
        out
    }
}

/// The operation that prints the config the tool runs with for `{file}` (06.108).
#[derive(Debug, Clone, PartialEq, JsonSchema)]
#[schemars(untagged)]
pub enum ShownBy {
    /// As a JSON document, read like a config of the tool.
    #[schemars(with = "String")]
    Config(OpName),
    /// As a text that lists the codes that are on.
    Codes(ShownCodes),
}

// a name is the one, a mapping the other, each read with its own error
impl<'de> Deserialize<'de> for ShownBy {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ShownBy, D::Error> {
        let read = match Value::deserialize(d)? {
            op @ Value::String(_) => part(&op, "").map(ShownBy::Config),
            codes => part(&codes, "").map(ShownBy::Codes),
        };
        read.map_err(serde::de::Error::custom)
    }
}

impl ShownBy {
    /// The operation.
    pub fn op(&self) -> &OpName {
        match self {
            ShownBy::Config(op) => op,
            ShownBy::Codes(codes) => &codes.op,
        }
    }

    /// Where its name is written, under `shown_by`.
    pub(crate) fn op_at(&self) -> &'static str {
        match self {
            ShownBy::Config(_) => "",
            ShownBy::Codes(_) => "/op",
        }
    }
}

/// Where the project configures the tool, and how the settings its rules need are written there. Forge writes in the
/// project's config only for a tool with `extends` or `codes`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The project's config is the first of these files a directory has, else the first the nearest directory above
    /// it has.
    pub files: Vec<Location>,
    /// The file Forge creates in a project that uses the tool and has no config of it; without it, none is.
    pub create: Option<String>,
    /// The tool's config can extend another file: the settings the rules need are in a file of Forge's,
    /// `.forge/tools/<tool>.settings.<extension>`, which the project's config extends. Without it, they are written in
    /// the project's config itself.
    pub extends: Option<Extends>,
    /// The settings Forge's file starts with.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    pub starts_with: serde_json::Map<String, Value>,
    /// Where a code is switched on; of several entries, the first whose `code` matches.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<CodeAt>>")]
    pub codes: Vec<CodeAt>,
    /// The levels at which a code blocks in Forge's runs. Forge switches a code on at the first.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Value>>")]
    pub on_when: Vec<Value>,
    /// The levels that leave a code as the tool has it, which its config does not tell; `null`: so does a code that
    /// `shown_by` prints no level for.
    #[serde(default)]
    pub as_the_tool_does: Vec<Value>,
    /// The settings that switch every code off, whatever its level: `{linter.enabled: false}`.
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, Value>")]
    pub all_off: BTreeMap<Segments, Value>,
    /// The operation that prints the config the tool runs with for `{file}`: as JSON, its name alone. Without it, the
    /// config files are read.
    pub shown_by: Option<ShownBy>,
    /// The option of the tool's command line that gives it a config file.
    pub flag: Option<String>,
    /// The environment variable that gives it one.
    pub variable: Option<String>,
}

impl Config {
    /// The dialect of the tool's files: the one its first file's name says (06.149).
    pub fn dialect(&self) -> Option<DialectKind> {
        DialectKind::of_config(&self.files.first()?.file)
    }

    /// Whether Forge writes the settings the rules need (06.61): in a file the project's config extends, or in that
    /// config.
    pub fn is_written(&self) -> bool {
        self.extends.is_some() || !self.codes.is_empty()
    }

    /// The name of Forge's own files for `tool`, in `.forge/tools` and `.forge/personal/tools` (06.59, 06.66).
    pub fn layer_file(&self, tool: &str) -> Option<String> {
        let named = self.create.as_deref().or_else(|| self.files.first().map(|l| l.file.as_str()))?;
        Some(format!("{tool}.settings.{}", named.rsplit_once('.')?.1))
    }

    /// What is wrong in it, each with where it is written.
    pub(crate) fn wrong(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if self.is_written() {
            // what Forge writes in a project's config is taken out with no pack read, the file's name alone saying its
            // format
            let files = self.files.iter().enumerate().map(|(i, l)| (format!("/files/{i}"), &l.file));
            for (at, name) in files.chain(self.create.iter().map(|name| ("/create".to_owned(), name))) {
                let said = DialectKind::of_config(name);
                if said.is_none() || said != self.dialect() {
                    let why = "its extension does not say the format the tool's settings are written in (06.149)";
                    out.push((at, format!("{name}: {why}")));
                }
            }
        }
        for (i, codes) in self.codes.iter().enumerate() {
            out.extend(codes.wrong().into_iter().map(|(at, why)| (format!("/codes/{i}{at}"), why)));
            if self.extends.is_none() && codes.options_at.is_some() {
                let why = "Forge writes a code's options in its own file only, which the config `extends` (06.146)";
                out.push((format!("/codes/{i}/options_at"), why.to_owned()));
            }
            if self.extends.is_none() && codes.on_at.iter().any(|p| p.adds) {
                let why = "Forge adds codes to a list in its own file only, which the config `extends` (06.145)";
                out.push((format!("/codes/{i}/on_at"), why.to_owned()));
            }
        }
        if self.on_when.is_empty() && self.codes.iter().flat_map(|c| &c.on_at).any(|p| !p.adds) {
            out.push(("/codes".to_owned(), "`on_when` says the level that switches a code on (06.145)".to_owned()));
        }
        out
    }
}
