//! A tool's readers (spec 06 `read.<op>`, 06.70–06.83): how one operation's output becomes findings. The same
//! type is the file's schema and the model: read once, its patterns compiled, its defaults applied. The line
//! reading ([`LineRead`]) is also an audit's report's (06.110).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use forge_core::output::Severity;
use forge_core::template::Template;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::fields::{OneOrMany, True, marker};
use crate::ids::DataName;
use crate::model::condition::{Condition, Run};
use crate::model::holes::{holes, names};
use crate::model::values::{DataEntry, Pattern};

holes! {
    /// What a reader's note of a run that could not run names (`fails`).
    FailsHole {
        /// The tool that ran.
        Tool,
        /// The file of an `each: file` run.
        File,
        /// The run's directory, repository-relative.
        Dir,
        /// Why it failed (06.73).
        Why,
        /// Its exit status.
        Status,
    }
    /// What a skip's note names (`skips[].says`).
    SkipHole {
        /// The tool that ran.
        Tool,
        /// The file of an `each: file` run.
        File,
        /// The run's directory, repository-relative.
        Dir,
    }
    /// What the note of a file a reader cannot check names (`cannot[].says`).
    CannotHole {
        /// The file, from the unit's directory.
        File,
    }
    /// What a file written for the run names (`writes.<name>.text`): a line holding it is written once per code.
    CodeHole {
        /// A code of the rules that call the operation.
        Code,
    }
}

names! {
    /// A field of what a reader read ([`LineRead::fields`]).
    FieldHole,
}

/// What the reader appends to the operation's arguments (`args`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
#[schemars(rename = "ReaderArgs")]
pub enum ArgsFrom {
    /// Nothing (absent).
    #[default]
    #[serde(skip)]
    Nothing,
    /// The files it gets.
    Files,
    /// The codes of the rules that call it.
    Codes,
}

/// Which files the reader gets (`files`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
#[schemars(rename = "ReaderFiles")]
pub enum FilesFrom {
    /// The files the caller gives.
    #[default]
    Given,
    /// The files in the rule's scope.
    Scope,
    /// The change's files.
    Change,
    /// None.
    None,
    /// The top-level files named by `names`.
    Top,
}

/// How often the operation runs (`each`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
#[schemars(rename = "ReaderEach")]
pub enum Each {
    /// Once.
    #[default]
    Run,
    /// Once per file.
    File,
    /// Once per directory.
    Dir,
}

/// The output format (`format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum Format {
    /// Lines.
    #[default]
    Lines,
    /// A JSON document.
    Json,
    /// GitHub annotations (`::error file=…,line=…::message`).
    Annotations,
}

/// Which note a run that could not run gives (`fails_on`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum FailsOn {
    /// `forge-failure` (absent).
    #[default]
    #[serde(skip)]
    Forge,
    /// `machine`.
    Machine,
}

/// What a finding without a base becomes (`attribute.no_base`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum NoBase {
    /// As read (absent).
    #[default]
    #[serde(skip)]
    Keep,
    /// Advice.
    Advice,
}

/// What a written file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenFrom {
    /// This text.
    Text(Template<CodeHole>),
    /// A data entry's value.
    Data(DataEntry),
    /// Blocks kept from the project's files.
    Blocks {
        /// The files, the first that exists.
        files: Vec<String>,
        /// The keys kept.
        keep: Vec<String>,
    },
    /// Nothing but its name.
    Empty,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "KeptBlocks")]
pub(crate) struct KeptBlocks {
    pub(crate) files: Vec<String>,
    pub(crate) keep: Vec<String>,
}

/// A `writes.<name>` as a tool file writes it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    rename = "Written",
    description = "A file Forge writes for the run, named by a placeholder (`writes.<name>`)."
)]
pub(crate) struct WrittenFile {
    pub(crate) file: String,
    pub(crate) text: Option<Template<CodeHole>>,
    pub(crate) data: Option<String>,
    pub(crate) blocks: Option<KeptBlocks>,
}

/// A file Forge writes for the run, named by a placeholder (`writes.<name>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// Its file name in the scratch directory.
    pub file: String,
    /// What it holds.
    pub from: WrittenFrom,
}

/// Forge's copies of the files (`copies`): the operation runs from a directory holding only them, so the
/// project's own files there (an ignore file, a config) are not read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Copies {
    /// Texts neutralised in the copies.
    #[serde(default)]
    pub neutralise: BTreeMap<String, String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "BaseCopy")]
struct BaseFile {
    files: Option<Vec<String>>,
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    tree: bool,
}

/// The base copy a reader needs (`base`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "BaseFile")]
#[schemars(with = "BaseFile")]
pub enum BaseCopy {
    /// These files of the base.
    Files(Vec<String>),
    /// The whole base tree.
    Tree,
}

impl From<BaseFile> for BaseCopy {
    fn from(b: BaseFile) -> BaseCopy {
        if b.tree { BaseCopy::Tree } else { BaseCopy::Files(b.files.unwrap_or_default()) }
    }
}

/// `true` (a report file Forge names) or the report file's name.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "ReportFile")]
enum ReportWord {
    Named(String),
    Forge(True),
}

/// Where the report is read from (`report`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "ReportWord")]
#[schemars(with = "ReportWord")]
pub enum ReportFile {
    /// The output (absent).
    #[default]
    Output,
    /// A file Forge names (`{report}`).
    Forge,
    /// A file of this name in the scratch directory.
    Named(String),
}

impl From<ReportWord> for ReportFile {
    fn from(r: ReportWord) -> ReportFile {
        match r {
            ReportWord::Named(n) => ReportFile::Named(n),
            ReportWord::Forge(_) => ReportFile::Forge,
        }
    }
}

/// File names a reader cannot check, with the note (`cannot[]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cannot {
    /// The file names.
    #[schemars(with = "Vec<String>")]
    pub names: Vec<Glob>,
    /// The note.
    pub says: Template<CannotHole>,
}

fn zero() -> Vec<i32> {
    vec![0]
}

/// The exit statuses (`exit`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exit {
    /// The statuses meaning it ran (`[0]` by default).
    #[serde(default = "zero")]
    pub ok: Vec<i32>,
    /// The statuses meaning it found something.
    #[serde(default)]
    pub found: Vec<i32>,
}

impl Default for Exit {
    fn default() -> Exit {
        Exit { ok: zero(), found: Vec::new() }
    }
}

/// A skip (`skips[]`): output matching `pattern` on a status other than ok gives a `machine` note.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Skip {
    /// The pattern.
    pub pattern: Pattern,
    /// The note's text.
    pub says: Template<SkipHole>,
}

/// A field taken from another list of the document (`lookup`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    /// The list.
    #[schemars(with = "String")]
    pub list: KeyPath,
    /// The key of each element compared.
    pub by: String,
    /// The item's field it is compared with.
    pub is: String,
    /// The element's key taken.
    pub take: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "FieldSpec")]
struct FieldFile {
    #[schemars(with = "Option<OneOrMany<String>>")]
    at: Option<OneOrMany<FieldPath>>,
    join: Option<String>,
    except: Option<String>,
    quoted: Option<String>,
    lookup: Option<Lookup>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "JsonField")]
enum FieldForm {
    #[schemars(with = "String")]
    Path(FieldPath),
    #[schemars(with = "Vec<String>")]
    Paths(Vec<FieldPath>),
    Spec(FieldFile),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "JsonRead")]
struct JsonReadFile {
    #[schemars(with = "String")]
    items: KeyPath,
    fields: IndexMap<String, FieldForm>,
}

/// A field's path: a key path in the item, or with `^` in the value that holds the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPath {
    /// Read in the value that holds the item (`^<path>`).
    pub in_holder: bool,
    /// The key path.
    pub path: KeyPath,
}

impl<'de> Deserialize<'de> for FieldPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FieldPath, D::Error> {
        let text = String::deserialize(d)?;
        let (in_holder, path) = text.strip_prefix('^').map_or((false, text.as_str()), |p| (true, p));
        Ok(FieldPath { in_holder, path: KeyPath::parse(path).map_err(serde::de::Error::custom)? })
    }
}

/// Where a field's value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The first of these paths, in the item, that gives a value.
    At(Vec<FieldPath>),
    /// The line of the item's file that first holds this field's value in quotes.
    Quoted(String),
    /// Another list of the document.
    Lookup(Lookup),
}

/// How one field of an item is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    /// Where from (the field's own name as its path, by default).
    pub source: Source,
    /// How several values are joined (`, ` by default); a joined field also keeps its list.
    pub join: Option<String>,
    /// A field whose equal single value empties this one.
    pub except: Option<String>,
}

/// `json: {items, fields}` (06.76).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "JsonReadFile")]
#[schemars(with = "JsonReadFile")]
pub struct JsonRead {
    /// The items' path.
    pub items: KeyPath,
    /// The fields, in order.
    pub fields: Vec<(String, FieldSpec)>,
}

impl TryFrom<JsonReadFile> for JsonRead {
    type Error = String;

    fn try_from(j: JsonReadFile) -> Result<JsonRead, String> {
        // a field read at its own name: the one key it names
        let own = |name: &str| FieldPath { in_holder: false, path: KeyPath::from(&Segments::new([name])) };
        let fields = j
            .fields
            .into_iter()
            .map(|(name, form)| {
                let at = |paths| FieldSpec { source: Source::At(paths), join: None, except: None };
                let spec = match form {
                    FieldForm::Path(p) => at(vec![p]),
                    FieldForm::Paths(ps) => at(ps),
                    FieldForm::Spec(f) => FieldSpec {
                        source: match (f.quoted, f.lookup, f.at) {
                            (Some(q), _, _) => Source::Quoted(q),
                            (None, Some(l), _) => Source::Lookup(l),
                            (None, None, Some(a)) => Source::At(a.into_vec()),
                            (None, None, None) => Source::At(vec![own(&name)]),
                        },
                        join: f.join,
                        except: f.except,
                    },
                };
                Ok((name, spec))
            })
            .collect::<Result<_, String>>()?;
        Ok(JsonRead { items: j.items, fields })
    }
}

/// What a line pattern does (`role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum LineRole {
    /// It gives a finding (the default).
    #[default]
    Finding,
    /// It starts a finding the next lines add to.
    Start,
    /// It adds its fields to the started finding (or, on a JSON item, to the item).
    Adds,
    /// It ends the started finding.
    End,
}

/// A line pattern (`lines[]`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinePattern {
    /// The text matched on a JSON item (`{message}` by default).
    pub on: Option<Template<FieldHole>>,
    /// The pattern; its named groups become fields.
    pub pattern: Pattern,
    /// The message template (`{message}` by default).
    pub says: Option<Template<FieldHole>>,
    /// What it does.
    #[serde(default)]
    pub role: LineRole,
    /// Only the first enforcement that reads the run reports its findings (06.72).
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub once: bool,
    /// Fields set from templates.
    #[serde(default)]
    pub sets: BTreeMap<String, Template<FieldHole>>,
}

fn level() -> String {
    "level".to_owned()
}

/// `severity`: which levels are errors, which advice, the rest no finding (06.79).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeverityMap {
    /// The field holding the level (`level` by default).
    #[serde(default = "level")]
    pub field: String,
    /// Levels that block (`*`: every one).
    #[serde(default)]
    pub error: Vec<String>,
    /// Levels that never block (`*`: every other).
    #[serde(default)]
    pub advice: Vec<String>,
}

impl SeverityMap {
    /// What a level is: `Some(severity)`, or `None` for no finding.
    pub fn of(&self, level: &str) -> Option<Severity> {
        let has = |l: &[String]| l.iter().any(|x| x == level || x == "*");
        if self.error.iter().any(|x| x == level) {
            Some(Severity::Error)
        } else if self.advice.iter().any(|x| x == level) {
            Some(Severity::Advice)
        } else if has(&self.error) {
            Some(Severity::Error)
        } else if has(&self.advice) {
            Some(Severity::Advice)
        } else {
            None
        }
    }
}

/// How the lines of an output, or a JSON report, are read into findings: a reader's and an audit report's
/// (06.75–06.79, 06.110).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct LineRead {
    /// The format.
    #[serde(default)]
    pub format: Format,
    /// How a JSON report is read.
    pub json: Option<JsonRead>,
    /// Line patterns.
    #[serde(default)]
    pub lines: Vec<LinePattern>,
    /// Severity; every finding an error when absent.
    pub severity: Option<SeverityMap>,
}

/// The fields every finding has, whatever the output says: what the reader makes of the run and of the line.
const FIELDS: &[&str] = &["tool", "file", "dir", "status", "path", "line", "column", "code", "message", "level"];

/// The other keys of a GitHub annotation.
const ANNOTATION: &[&str] = &["col", "title", "endLine", "endColumn"];

impl LineRead {
    /// The fields what it reads can have: the ones every finding has, its patterns' named groups and `sets`, its JSON
    /// report's.
    pub(crate) fn fields(&self) -> BTreeSet<&str> {
        let groups = self.lines.iter().flat_map(|l| l.pattern.groups());
        let sets = self.lines.iter().flat_map(|l| l.sets.keys().map(String::as_str));
        let json = self.json.iter().flat_map(|j| j.fields.iter().map(|(n, _)| n.as_str()));
        let annotation = ANNOTATION.iter().copied().filter(|_| self.format == Format::Annotations);
        FIELDS.iter().copied().chain(groups).chain(sets).chain(json).chain(annotation).collect()
    }

    /// The fields its own texts name, each with where it is written.
    pub(crate) fn named(&self) -> Vec<(String, &str)> {
        let mut out = Vec::new();
        for (i, l) in self.lines.iter().enumerate() {
            let at = format!("/lines/{i}");
            let texts =
                [("on", &l.on), ("says", &l.says)].into_iter().filter_map(|(k, t)| Some((k.to_owned(), t.as_ref()?)));
            let sets = l.sets.iter().map(|(k, t)| (format!("sets/{k}"), t));
            for (key, t) in texts.chain(sets) {
                out.extend(t.holes().map(|h| (format!("{at}/{key}"), h.as_str())));
            }
        }
        if let Some(s) = &self.severity {
            out.push(("/severity/field".to_owned(), s.field.as_str()));
        }
        for (name, f) in self.json.iter().flat_map(|j| &j.fields) {
            let read = match &f.source {
                Source::Quoted(q) => Some(q),
                Source::Lookup(l) => Some(&l.is),
                Source::At(_) => None,
            };
            out.extend(read.into_iter().chain(&f.except).map(|n| (format!("/json/fields/{name}"), n.as_str())));
        }
        out
    }
}

/// How a reader's findings are located, beyond their fields (an audit's report takes the defaults).
#[expect(clippy::struct_excessive_bools, reason = "one field per flag of the tool file (06 Formats)")]
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
pub struct Locating {
    /// Whether lines no pattern matches are findings without a location.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub unmatched: bool,
    /// Whether a finding without a path is about the run's file.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub on_file: bool,
    /// Whether lines and columns count from 0.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub zero_based: bool,
}

/// How a whole-project reader's findings are attributed to the change (chapter 08 applies it).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attribute {
    /// The template that identifies a finding across the base and the change (never its line).
    pub key: Template<FieldHole>,
    /// Whether the same run on the base removes findings it also had.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub rerun: bool,
    /// What a finding becomes without a base.
    #[serde(default)]
    pub no_base: NoBase,
}

/// A reader (`read.<op>`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Reader {
    /// Where it applies, at run time (compiled at load from `when`).
    #[serde(skip, default = "Condition::always")]
    pub when: Condition<Run>,
    #[serde(rename = "when")]
    pub(crate) when_file: Option<crate::wire::condition::Condition>,
    /// What it appends to the arguments.
    #[serde(default)]
    pub args: ArgsFrom,
    /// The files it gets.
    #[serde(default)]
    pub files: FilesFrom,
    /// File names (`top`, `cannot`).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub names: Vec<Glob>,
    /// How often it runs.
    #[serde(default)]
    pub each: Each,
    /// The files it writes, by placeholder.
    #[serde(skip)]
    pub writes: BTreeMap<String, Written>,
    /// The files it writes, by placeholder.
    #[serde(default, rename = "writes")]
    pub(crate) writes_file: BTreeMap<String, WrittenFile>,
    /// Whether it runs on Forge's copies of its files, and what they neutralise.
    pub copies: Option<Copies>,
    /// The base copy it needs.
    pub base: Option<BaseCopy>,
    /// Where its report is.
    #[serde(default)]
    pub report: ReportFile,
    /// File names it cannot check, with the note.
    #[serde(default)]
    pub cannot: Vec<Cannot>,
    /// Whether one run serves every enforcement that reads it (06.72).
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub shared: bool,
    /// The exit statuses.
    #[serde(default)]
    pub exit: Exit,
    /// The note when it could not run.
    pub fails: Option<Template<FailsHole>>,
    /// That note's kind.
    #[serde(default)]
    pub fails_on: FailsOn,
    /// Skips.
    #[serde(default)]
    pub skips: Vec<Skip>,
    /// How its output is read.
    #[serde(flatten)]
    pub read: LineRead,
    /// How what it reads is located.
    #[serde(flatten)]
    pub locating: Locating,
    /// The data entry of the codes kept.
    #[serde(skip)]
    pub keep: Option<DataEntry>,
    /// A data key of codes kept.
    #[serde(rename = "keep")]
    pub(crate) keep_file: Option<String>,
    /// Attribution.
    pub attribute: Option<Attribute>,
}

impl Reader {
    /// The data it reads: the data its `keep` names and the data its `writes` write out.
    pub fn data(&self) -> impl Iterator<Item = &DataName> {
        let written = self.writes.values().filter_map(|w| match &w.from {
            WrittenFrom::Data(d) => Some(d),
            WrittenFrom::Text(_) | WrittenFrom::Blocks { .. } | WrittenFrom::Empty => None,
        });
        written.chain(&self.keep).map(DataEntry::data)
    }

    /// The fields what it reads can have, its attribution key's texts among them.
    pub(crate) fn named(&self) -> Vec<(String, &str)> {
        let key = self.attribute.iter().flat_map(|a| a.key.holes());
        self.read.named().into_iter().chain(key.map(|h| ("/attribute/key".to_owned(), h.as_str()))).collect()
    }
}
