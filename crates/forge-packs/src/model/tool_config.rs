//! Where the project configures a tool, how Forge's settings reach it, and how its codes are written there (spec 06
//! `config`, 06.56–06.69, 06.108, 06.145). The same types are the file's schema and the model: key paths parsed once.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob, has_wildcard};
use forge_core::keypath::{KeyPath, Segments, names_of};
use forge_core::template::{Template, TemplateError};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, adding, marker, one_or_many, part, refused_at};
use crate::ids::OpName;
use crate::issues::ptr;
use crate::model::holes::names;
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

/// A file it shares with other tools.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SharedConfigFile")]
struct SharedFile {
    /// The file it shares with other tools, or several.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    files: Vec<String>,
    /// Where its settings are in it: `tool.ruff`.
    #[schemars(with = "String")]
    key: KeyPath,
    /// The file is its configuration even without that key: `pytest.ini`.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    always: bool,
}

#[derive(JsonSchema)]
#[schemars(untagged, rename = "ConfigFile")]
#[expect(dead_code, reason = "the schema of a location")]
enum LocationFile {
    /// A file of its own.
    Own(String),
    /// A file it shares with other tools.
    Shared(SharedFile),
}

/// A place where the project configures the tool: one name of an entry of `files`.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    /// The entry it is written in.
    pub(crate) entry: usize,
    /// The file name.
    pub file: String,
    /// The file in any directory of the unit, as a glob compiled at load (`**/<file>`).
    pub anywhere: Glob,
    /// Its format, by its name (the `config-formats` data, 03.59); `None` for a module or a file no entry names.
    pub format: Option<DataFormat>,
    /// Where the tool's settings are in it; `None`: it is the tool's own.
    pub key: Option<KeyPath>,
    /// Whether it counts whenever the file exists, its table or section missing (`always`).
    pub always: bool,
}

impl Location {
    /// The part of `text`, this place's file, that configures the tool, and what it holds: the first table or section
    /// at its key, the whole text as a string for the tool's own file; `Ok(None)` when it is not there, `Err` when the
    /// file does not parse.
    pub fn held(&self, text: &str) -> Result<Option<(Within, Value)>, String> {
        let Some(key) = &self.key else { return Ok(Some((Within::File, Value::String(text.to_owned())))) };
        let format = self.format.ok_or_else(|| format!("{} has no format", self.file))?;
        let doc = format.parse(text)?;
        let found = key.matches(&doc).into_iter().find(|m| m.value.is_object());
        Ok(found.map(|m| (self.part(m.place), m.value.clone())))
    }

    /// Every value at its key in `text`, this place's file; `None`: it is not the tool's.
    pub fn settings(&self, text: Option<&str>) -> Result<Option<Vec<Value>>, String> {
        let Some(text) = text else { return Ok(None) };
        let Some(key) = &self.key else { return Ok(Some(vec![Value::String(text.to_owned())])) };
        let format = self.format.ok_or_else(|| format!("{} has no format", self.file))?;
        let found: Vec<Value> = key.matches(&format.parse(text)?).into_iter().map(|m| m.value.clone()).collect();
        Ok((self.always || !found.is_empty()).then_some(found))
    }

    /// The settings `text`, this place's file, holds here ([`Location::held`]).
    pub fn read(&self, text: &str) -> Result<Option<Value>, String> {
        Ok(self.held(text)?.map(|(_, settings)| settings))
    }

    /// The part its key names, whatever the file holds; `None` for a key that can be at several places.
    pub fn named(&self) -> Option<Within> {
        self.key.as_ref().map_or(Some(Within::File), |key| Some(self.part(key.literal()?)))
    }

    fn part(&self, at: Segments) -> Within {
        match self.format {
            Some(DataFormat::Ini) => Within::Section(at.segments().join(".")),
            _ => Within::Table(at),
        }
    }
}

/// `files` as written: a name is a file of the tool's own, a mapping names files it shares, each read with its own
/// error. Every name is one place.
fn locations<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Location>, D::Error> {
    let mut out = Vec::new();
    for (entry, written) in Vec::<Value>::deserialize(d)?.iter().enumerate() {
        let at = ptr("", entry);
        let (names, key, always) = match written {
            Value::String(name) => (vec![name.clone()], None, false),
            shared => {
                let shared: SharedFile = part(shared, &at).map_err(serde::de::Error::custom)?;
                (shared.files, Some(shared.key), shared.always)
            }
        };
        for file in names.iter().flat_map(|name| alternatives(name)) {
            let anywhere = (Glob::new(&format!("**/{file}"), Dialect::Files).map_err(|e| e.to_string()))
                .and_then(|glob| if has_wildcard(&file) { Err(format!("{file}: {WILD}")) } else { Ok(glob) })
                .map_err(|why| serde::de::Error::custom(refused_at(&at, why)))?;
            // the loader says its format, once the packs' data is read
            out.push(Location { entry, file, anywhere, format: None, key: key.clone(), always });
        }
    }
    Ok(out)
}

/// Why a configuration file's name has no other wildcard.
const WILD: &str = "a configuration file is named, its alternatives between braces (`knip.{ts,js}`): the first of the \
                    list a directory has is the one read";

/// The names `name` writes with alternatives (`knip.{ts,js}`), in order.
fn alternatives(name: &str) -> Vec<String> {
    let braces = name.split_once('{').and_then(|(start, rest)| Some((start, rest.split_once('}')?)));
    let Some((start, (inside, end))) = braces else { return vec![name.to_owned()] };
    inside.split(',').flat_map(|one| alternatives(&format!("{start}{one}{end}"))).collect()
}

#[derive(JsonSchema)]
#[schemars(untagged, rename = "Extends")]
#[expect(dead_code, reason = "the schema of `extends`")]
enum ExtendsText {
    /// The configuration is a program that imports it.
    Import(True),
    /// The key that names it, `+` at its end when it holds a list.
    Key(#[schemars(length(min = 1))] String),
}

/// How one config of the tool extends another file (06.61).
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(with = "ExtendsText")]
pub struct Extends {
    /// The key that names the file; `None`: the config is a module, which imports it.
    pub key: Option<String>,
    /// Whether the key holds a list of paths (else one path).
    pub list: bool,
}

// `true` is the one, a name the other, each read with its own error
impl<'de> Deserialize<'de> for Extends {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Extends, D::Error> {
        let read = match Value::deserialize(d)? {
            word @ Value::Bool(_) => part::<True>(&word, "").map(|True| Extends { key: None, list: false }),
            key => part::<String>(&key, "").map(|text| {
                let (key, list) = adding(&text);
                Extends { key: Some(key.to_owned()), list }
            }),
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
/// `.` in quotes; `{code}` is the code, `{<group>}` a named group of `matches`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "CodePlace")]
pub struct CodeAt {
    /// The codes it is about; without it, every code no entry before takes.
    pub matches: Option<Pattern>,
    /// The key holding the code's level, or a list the code is in, written with `+` at its end
    /// (`lint.extend-select+`). Of several, where the config may say it: Forge writes at the first.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub on_at: Vec<CodePath>,
    /// The key holding the code's options.
    #[schemars(with = "Option<String>")]
    pub options_at: Option<CodePath>,
    /// The keys, relative to the tool's settings, holding the codes its config selects, each a whole code or the
    /// start of several (ruff's `F`): what a rule's `only: selected` asks about.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub selected_by: Vec<KeyPath>,
    /// The word that selects every code there.
    pub all: Option<String>,
    /// The operation that lists the codes on where nothing is selected, asked once for each release. Its `{file}` is
    /// the configuration file being judged.
    #[schemars(with = "Option<String>")]
    pub by_default: Option<OpName>,
}

impl CodeAt {
    /// The named groups of `code`, when it is one of its codes.
    pub fn parts<'t>(&self, code: &'t str) -> Option<Vec<(&str, &'t str)>> {
        self.matches.as_ref().map_or_else(|| Some(Vec::new()), |pattern| pattern.fields(code))
    }

    /// Its paths, each with where it is written.
    fn paths(&self) -> impl Iterator<Item = (String, &CodePath)> {
        let on = self.on_at.iter().enumerate().map(|(i, p)| (format!("/on_at/{i}"), p));
        on.chain(self.options_at.iter().map(|p| ("/options_at".to_owned(), p)))
    }

    /// The keys which, set in the project's config, replace the list Forge adds the codes to: those that select codes,
    /// but for that list.
    pub fn hidden_by(&self) -> impl Iterator<Item = Segments> {
        let list = self.on_at.first().filter(|on| on.adds).map(CodePath::fixed);
        let selected = self.selected_by.iter().filter_map(|key| key.first().literal());
        selected.filter(move |key| list.as_ref().is_some_and(|list| list != key))
    }

    /// The keys, relative to the tool's settings, that hold its codes or their options, or replace them.
    pub(crate) fn keys(&self) -> impl Iterator<Item = Segments> {
        self.paths().map(|(_, p)| p.fixed()).chain(self.hidden_by()).filter(|k| !k.is_empty())
    }

    /// What is wrong in it, each with where it is written.
    fn wrong(&self) -> Vec<(String, String)> {
        let known = |n: &str| n == "code" || self.matches.iter().flat_map(Pattern::groups).any(|g| g == n);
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
        let of_selected = [("/all", self.all.is_some()), ("/by_default", self.by_default.is_some())];
        for (at, _) in of_selected.iter().filter(|(_, given)| *given && self.selected_by.is_empty()) {
            out.push(((*at).to_owned(), "it is about the codes `selected_by` holds (06.167)".to_owned()));
        }
        out
    }
}

/// Where the project configures the tool, and how the settings its rules need are written there. Forge writes in the
/// project's config only for a tool with `extends` or `codes`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The project's configuration: the first of these a directory has, else the nearest directory above.
    /// `configured: <tool>` asks for it, and a pinned tool the project configures is on the agent's PATH (one without
    /// `config`, and with `path` in `source`, where its pack is active).
    #[serde(deserialize_with = "locations")]
    #[schemars(with = "Vec<LocationFile>", length(min = 1))]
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
    /// Where a code is switched on; of a list, the first whose `matches` fits the code.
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
    /// The operation that prints what the tool runs with for `{file}`: the list of codes when it has `findings`, else
    /// its configuration as JSON. Left out, the files are read.
    #[schemars(with = "Option<String>")]
    pub shown_by: Option<OpName>,
    /// The option of the tool's command line that gives it a config file.
    pub flag: Option<String>,
    /// The environment variable that gives it one.
    pub variable: Option<String>,
    /// Where its settings say which files it leaves out, for a tool that reads such a file all the same when its
    /// command line names it and has no flag against that: Forge does not give them.
    pub excludes: Option<Excludes>,
}

/// The files a tool's settings leave out.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Excludes {
    /// The keys that say them, among the tool's settings.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub keys: Vec<KeyPath>,
    /// How they are written.
    pub by: ExcludedBy,
}

/// How a tool's settings write the files it leaves out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum ExcludedBy {
    /// An expression found in the path from the configuration's directory, `/` before it and after a directory.
    Regex,
    /// Names or paths with wildcards, separated by commas or lines: a name is of a file or directory anywhere, a path is
    /// from the configuration's directory.
    Names,
}

impl Excludes {
    /// Whether `settings` leave out `path`, itself or a directory above it, from the configuration's directory.
    #[expect(clippy::disallowed_methods, reason = "the project's own patterns, read with its settings")]
    pub fn leave_out(&self, settings: &Value, path: &str) -> bool {
        let said = self.keys.iter().flat_map(|key| key.matches(settings));
        let texts: Vec<&str> = said
            .flat_map(|m| m.value.as_array().map_or_else(|| vec![m.value], |all| all.iter().collect()))
            .filter_map(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .collect();
        let dirs = path.match_indices('/').map(|(end, _)| &path[..end]);
        match self.by {
            ExcludedBy::Regex => {
                let mut all = dirs.map(|dir| format!("/{dir}/")).chain([format!("/{path}")]);
                // black reads one of several lines as a commented one
                let verbose = |text: &str| if text.contains('\n') { format!("(?x){text}") } else { text.to_owned() };
                let patterns: Vec<Pattern> =
                    texts.iter().filter_map(|text| Pattern::new(&verbose(text)).ok()).collect();
                all.any(|at| patterns.iter().any(|pattern| pattern.is_match(&at)))
            }
            ExcludedBy::Names => {
                let mut all = dirs.chain([path]);
                let names = texts
                    .iter()
                    .flat_map(|text| text.split([',', '\n']))
                    .map(str::trim)
                    .filter(|name| !name.is_empty());
                let globs: Vec<(bool, Glob)> = names
                    .filter_map(|name| {
                        let at = name.trim_start_matches("./").trim_end_matches('/');
                        Some((name.contains('/'), Glob::new(at, Dialect::Names).ok()?))
                    })
                    .collect();
                all.any(|at| {
                    globs.iter().any(|(whole, glob)| {
                        glob.is_match(if *whole { at } else { at.rsplit('/').next().unwrap_or(at) })
                    })
                })
            }
        }
    }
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
            let files = self.files.iter().map(|l| (format!("/files/{}", l.entry), &l.file));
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
