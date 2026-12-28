//! How an operation's output becomes findings (spec 06 `operations.<op>.findings`, 06.70–06.83), and what Forge puts
//! beside its run (`prepares`, `copies`, `not_ready`). The same types are the file's schema and the model: read once,
//! their patterns compiled.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::KeyPath;
use forge_core::output::Severity;
use forge_core::pattern::escape;
use forge_core::template::Template;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use crate::fields::{OneOrMany, True, many_of_text, marker, of_text, one_or_many, part, some_of_text, told_apart};
use crate::model::holes::names;
use crate::model::reading::Field;
use crate::model::steps::{End, Part};
use crate::model::values::Pattern;
use forge_core::holes;

holes! {
    /// What the note of a run that is not ready names (`not_ready[].says`).
    pub NotReadyHole {
        /// The tool that ran.
        Tool,
        /// The file of a run on one file.
        File,
        /// The run's directory, repository-relative.
        Dir,
        /// Why it failed (06.73).
        Why,
    }
    /// What a file written for the run names (`prepares.<file>`): a line holding it is written once per code.
    pub CodeHole in program {
        /// A code the call names.
        Code,
    }
}

names! {
    /// A field a finding is read with ([`Findings::fields`]).
    FieldHole,
}

/// A file Forge writes in the run's scratch directory before it (`prepares.<file>`).
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub enum Prepared {
    /// This text.
    #[schemars(with = "String")]
    Text(Template<CodeHole>),
    /// The value of a data entry.
    Data(PreparedData),
    /// Blocks kept from a file of the project.
    Kept(KeptBlocks),
}

impl Prepared {
    /// Whether it says the codes its call takes (06.72).
    pub(crate) fn names_a_code(&self) -> bool {
        matches!(self, Prepared::Text(text) if text.holes().next().is_some())
    }
}

told_apart!(Prepared { Value::is_string => Prepared::Text, |w| w.get("data").is_some() => Prepared::Data; Prepared::Kept });

/// `{data: <data>.<key>}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparedData {
    /// The entry (`<data>.<key>`).
    pub(crate) data: String,
    /// Its value, once loaded.
    #[serde(skip)]
    pub text: String,
}

/// The project's own configuration (`config.files`), with only these keys.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeptBlocks {
    /// The keys kept.
    #[serde(deserialize_with = "blocks_of")]
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub keep: Part,
}

/// The top-level blocks of a YAML text under these keys: a key's line, and the indented, blank or comment lines after
/// it.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn blocks_of<'de, D: Deserializer<'de>>(d: D) -> Result<Part, D::Error> {
    let keys: Vec<String> = Vec::<String>::deserialize(d)?.iter().map(|key| escape(key)).collect();
    let pattern = |text: &str| Pattern::new(text).map_err(serde::de::Error::custom);
    let from = pattern(&format!(r#"^["']?(?:{})["']?\s*:"#, keys.join("|")))?;
    Ok(Part { from, end: End::Until(pattern(r"^[^ \t#\r\n]")?) })
}

/// The run is made from a directory holding only Forge's copies of its files (`copies`), so the project's own files
/// there (an ignore file, a config) are not read. A copy it changed is a finding, with `says`, when no other names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Copies {
    /// Texts the copies do not show: each is replaced by as many `x`.
    pub hide: Vec<String>,
}

/// Output that says the machine or the project is not ready for the tool (`not_ready[]`): on a status that is not ok, a
/// `machine` note.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotReady {
    /// What its output holds.
    #[serde(deserialize_with = "of_text")]
    pub matches: Pattern,
    /// The note's text.
    pub says: Template<NotReadyHole>,
}

/// The exit statuses of a run that worked (`exits`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exits {
    /// It checked, whatever it found.
    pub ok: Vec<i32>,
    /// It found something. Where no form is read (`lines`, `gnu`, `json`, `data`), that is one finding, with `says`.
    #[serde(default)]
    pub found: Vec<i32>,
}

/// Something said for each value of a field: the value itself, or a glob whose `*` stands for any text. The closest
/// entry holds: the value itself, else the glob with the most text of its own.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline)]
pub struct ByValue<T>(BTreeMap<String, T>);

impl<T> Default for ByValue<T> {
    fn default() -> ByValue<T> {
        ByValue(BTreeMap::new())
    }
}

impl<T> ByValue<T> {
    /// What is said for `value`.
    pub fn get(&self, value: &str) -> Option<&T> {
        let globbed = || {
            let matching = self.0.iter().filter(|(glob, _)| stands_for(glob, value));
            matching.max_by_key(|(glob, _)| glob.chars().filter(|c| *c != '*').count()).map(|(_, said)| said)
        };
        self.0.get(value).or_else(globbed)
    }
}

/// Whether `glob`, where `*` is any text, is `value`.
fn stands_for(glob: &str, value: &str) -> bool {
    match glob.split_once('*') {
        None => glob == value,
        Some((start, rest)) => value.strip_prefix(start).is_some_and(|after| {
            let ends = after.char_indices().map(|(i, _)| i).chain([after.len()]);
            ends.into_iter().any(|i| stands_for(rest, &after[i..]))
        }),
    }
}

/// One text for each value of a field.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessageBy {
    /// The field.
    pub(crate) by: String,
    /// The text by value; `""` when the field was not read, `*` for any other.
    #[schemars(with = "BTreeMap<String, String>")]
    pub(crate) cases: ByValue<Template<FieldHole>>,
}

/// A finding's text, made of the fields read (`says`).
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub enum Message {
    /// One text.
    #[schemars(with = "String")]
    Text(Template<FieldHole>),
    /// One for each value of a field.
    By(MessageBy),
}

told_apart!(Message { Value::is_string => Message::Text; Message::By });

impl Message {
    /// The text for a finding with these `fields`; `None`: it says none for them.
    fn of(&self, fields: &BTreeMap<String, String>) -> Option<&Template<FieldHole>> {
        match self {
            Message::Text(text) => Some(text),
            Message::By(m) => m.cases.get(fields.get(&m.by).map_or("", String::as_str)),
        }
    }

    fn texts(&self) -> Vec<&Template<FieldHole>> {
        match self {
            Message::Text(text) => vec![text],
            Message::By(m) => m.cases.0.values().collect(),
        }
    }
}

/// What a finding at a level does (`levels`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub(crate) enum Weight {
    /// It blocks.
    Blocks,
    /// It is advice.
    Advises,
}

/// How an operation's output becomes findings (`findings`, 06.75–06.83).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Findings {
    /// A reader kept in a data file: `sarif`. An option written beside it stands for the reader's own; of `fields`,
    /// only the fields written.
    pub(crate) data: Option<String>,
    /// Only this part of the output is read.
    pub within: Option<Part>,
    /// Forms of a finding in a text, the first that fits; its named groups are the fields. A form is tried from the
    /// start of each line that is not blank, and may go on over the next lines, to the end of the part read; the
    /// lines it took are not read again. `.` stops at the end of a line; `\s` and `[^:]` do not, but a `path` or a
    /// `name` never holds the end of a line: such a match is none.
    #[serde(default, deserialize_with = "many_of_text")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub lines: Vec<Pattern>,
    /// A line `path:line[:column]: message` that no form fits is a finding too.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub gnu: bool,
    /// The findings in a JSON or an XML output: the values at these keys, where `**` is any depth. The output is read
    /// as one document when the key's first step is there in it; else as a list, with one entry for each line that is
    /// a document. For a tool that prints one a line, that step says which: `*[reason=compiler-message]`.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub json: Vec<KeyPath>,
    /// Where each field of a finding is. A `path` that names no file as it is written is tried again without `file://`
    /// and with its `%20` decoded, in every form of output. `^` starts at what holds the finding, `{key}` is the key it
    /// was under, and `{<field>}` in a key is what another field is. `path`, `line` and `column` are the first value
    /// of several. `dir` is what a `path` that is relative starts from.
    #[serde(default)]
    #[schemars(with = "IndexMap<String, Field>")]
    pub fields: IndexMap<String, Field>,
    /// The message, made of the fields; left out, the field `message`, else the line.
    pub says: Option<Message>,
    /// The findings that say the tool could not read the file, whatever codes a rule takes: the values of their fields
    /// (or globs; `""`: the field was not read). Without it, those that have no code, where the others have one.
    #[serde(default, deserialize_with = "each_many")]
    #[schemars(with = "Option<IndexMap<String, OneOrMany<String>>>")]
    pub(crate) unreadable: IndexMap<String, Vec<String>>,
    /// What each value of the field `level` does, or of the exit status when no level is read; one it does not name is
    /// no finding. Without it, every finding blocks.
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, Weight>")]
    pub(crate) levels: ByValue<Weight>,
    /// The statuses of a run that worked. Without it, any but 0 fails the check, whatever is read.
    pub exits: Option<Exits>,
    /// The fields that say two findings are one (`code` and `message`), when they are compared with the base's.
    #[serde(default = "same_as")]
    pub same_as: Vec<String>,
    /// `0` when the tool counts lines and columns from 0.
    #[serde(default = "one")]
    #[schemars(range(min = 0, max = 0))]
    pub counts_from: u32,
    /// The files that hold the output. A name alone is in `{scratch}`: `report.json`, `*.trx`. A path is in the
    /// project, and only the files this run wrote are read: `**/target/test-reports/*.xml`.
    pub report: Option<String>,
    /// A message about a module (its group `module`) that is not installed: one a declared dependency provides is the
    /// machine's state, not a finding (08.45).
    #[serde(default, deserialize_with = "some_of_text")]
    pub uninstalled: Option<Pattern>,
}

fn one() -> u32 {
    1
}

fn same_as() -> Vec<String> {
    vec!["code".to_owned(), "message".to_owned()]
}

fn each_many<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<IndexMap<String, Vec<T>>, D::Error> {
    let read = IndexMap::<String, OneOrMany<T>>::deserialize(d)?;
    Ok(read.into_iter().map(|(name, given)| (name, given.into_vec())).collect())
}

/// The fields a finding is made of.
const FIELDS: &[&str] = &["dir", "path", "line", "column", "code", "message", "level"];

impl Findings {
    /// Whether it says a form of finding to read in an output.
    pub fn reads_a_form(&self) -> bool {
        self.in_json() || self.gnu || !self.lines.is_empty()
    }

    /// Whether its findings have codes.
    pub(crate) fn reads_codes(&self) -> bool {
        self.fields.contains_key("code") || self.lines.iter().any(|l| l.groups().any(|g| g == "code"))
    }

    /// Whether its findings are values of JSON documents.
    pub fn in_json(&self) -> bool {
        !self.json.is_empty()
    }

    /// The fields of a value of `json`, each after those its keys name; `Err`: those that wait for one another.
    pub fn in_order(&self) -> Result<Vec<(&str, &Field)>, Vec<&str>> {
        let mut left: Vec<(&str, &Field)> = self.fields.iter().map(|(name, field)| (name.as_str(), field)).collect();
        let mut out = Vec::new();
        while !left.is_empty() {
            let waits = |(_, field): &(&str, &Field)| field.names().any(|n| left.iter().any(|(other, _)| *other == n));
            let (waiting, ready): (Vec<_>, Vec<_>) = left.iter().copied().partition(waits);
            if ready.is_empty() {
                return Err(left.into_iter().map(|(name, _)| name).collect());
            }
            out.extend(ready);
            left = waiting;
        }
        Ok(out)
    }

    /// What a finding read with these `fields` weighs, on a run that ended with `status`; `None`: it is none (06.79).
    pub fn severity(&self, fields: &BTreeMap<String, String>, status: i32) -> Option<Severity> {
        if self.levels.0.is_empty() {
            return Some(Severity::Error);
        }
        let weight = match fields.get("level") {
            Some(level) => self.levels.get(level),
            None => self.levels.get(&status.to_string()).or_else(|| self.levels.get("")),
        };
        weight.map(|w| match w {
            Weight::Blocks => Severity::Error,
            Weight::Advises => Severity::Advice,
        })
    }

    /// Whether a finding read with these `fields` says that the tool could not read the file (06.72).
    pub fn unread(&self, fields: &BTreeMap<String, String>) -> bool {
        let field = |name: &str| fields.get(name).map_or("", String::as_str);
        if self.unreadable.is_empty() {
            return self.reads_codes() && field("code").is_empty();
        }
        self.unreadable.iter().all(|(name, values)| values.iter().any(|value| stands_for(value, field(name))))
    }

    /// The text of a finding read with these `fields`, from the line `raw`.
    pub fn text(&self, fields: &BTreeMap<String, String>, raw: &str) -> String {
        let field = |name: &str| fields.get(name).map(String::as_str);
        match self.says.as_ref().and_then(|m| m.of(fields)) {
            Some(text) => text.fill(|h| field(h.as_str()).unwrap_or_default().into()),
            None => field("message").unwrap_or(raw).trim().to_owned(),
        }
    }

    /// What is wrong in it, each with where it is written.
    pub(crate) fn wrong(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (name, _) in self.fields.iter().filter(|(_, field)| field.of_file()) {
            let why = "an output is no file: `{path}` and `{stem}` are of the files packages are read in";
            out.push((crate::issues::ptr("/fields", name), why.to_owned()));
        }
        if self.in_json() == self.fields.is_empty() {
            let says = "`json` says where the findings are, `fields` what they hold";
            out.push(("/fields".to_owned(), says.to_owned()));
        }
        let reads_part = self.within.is_some() || self.report.is_some() || self.uninstalled.is_some();
        let judged = (self.says.is_some() || self.exits.is_some()) && !reads_part && self.unreadable.is_empty();
        if self.in_json() && self.gnu || !self.reads_a_form() && !judged {
            let says = "findings are read from `lines` (or `gnu`), or from `json` (and the `lines` beside it); without them, \
                        `says` and `exits` alone say what a run found (06.175)";
            out.push((String::new(), says.to_owned()));
        }
        for (name, field) in &self.fields {
            for other in field.names().filter(|other| !self.fields.contains_key(*other)) {
                let why = format!("`{{{other}}}` is the field `{other}`, and nothing here reads it");
                out.push((crate::issues::ptr("/fields", name), why));
            }
        }
        if let Err(waiting) = self.in_order() {
            out.push(("/fields".to_owned(), format!("each of {} names another of them", waiting.join(", "))));
        }
        if let Some(Err(why)) = self.report.as_ref().map(|report| Glob::new(report, Dialect::Names)) {
            out.push(("/report".to_owned(), why.to_string()));
        }
        if self.report.as_ref().is_some_and(|report| report.contains("{scratch}")) {
            out.push(("/report".to_owned(), "a name alone is in `{scratch}`: `report.json` (06.170)".to_owned()));
        }
        let both = |exits: &Exits| exits.found.iter().copied().find(|status| exits.ok.contains(status));
        if let Some(status) = self.exits.as_ref().and_then(both) {
            out.push((
                "/exits/found".to_owned(),
                format!("{status} is in `ok` too: a status means one of them (06.73)"),
            ));
        }
        let groups = self.lines.iter().flat_map(Pattern::groups);
        let known: BTreeSet<&str> =
            FIELDS.iter().copied().chain(groups).chain(self.fields.keys().map(String::as_str)).collect();
        let texts = self.says.iter().flat_map(Message::texts).flat_map(Template::holes).map(FieldHole::as_str);
        let by = self.says.iter().filter_map(|m| match m {
            Message::By(m) => Some(m.by.as_str()),
            Message::Text(_) => None,
        });
        let named: Vec<(&str, &str)> = (texts.chain(by).map(|n| ("/says", n)))
            .chain(self.same_as.iter().map(|n| ("/same_as", n.as_str())))
            .chain(self.unreadable.keys().map(|n| ("/unreadable", n.as_str())))
            .collect();
        for (at, name) in named.iter().filter(|(_, name)| !known.contains(name)) {
            out.push(((*at).to_owned(), format!("{{{name}}} is no field these findings are read with (06.75)")));
        }
        for (i, line) in self.lines.iter().enumerate() {
            let at = if self.lines.len() == 1 { "/lines".to_owned() } else { format!("/lines/{i}") };
            for group in line.groups().filter(|g| !FIELDS.contains(g) && !named.iter().any(|(_, n)| n == g)) {
                out.push((at.clone(), format!("the group {group} is read by nothing here (06.75)")));
            }
        }
        if self.uninstalled.as_ref().is_some_and(|p| !p.groups().any(|g| g == "module")) {
            out.push(("/uninstalled".to_owned(), "it names the module: a group `module` (06.82)".to_owned()));
        }
        out
    }
}

/// An operation's `findings`: its own, or those of another operation of its tool, by name.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
#[schemars(rename = "FindingsOf")]
pub(crate) enum FindingsOf {
    /// As this operation of the tool reads them.
    As(String),
    /// Its own.
    Own(#[schemars(with = "Findings")] Box<WrittenFindings>),
}

/// Findings as a file writes them, whose reader may be kept in a data file (`data`).
#[derive(Debug, Clone)]
pub(crate) struct WrittenFindings {
    pub(crate) own: Findings,
    written: Value,
}

impl<'de> Deserialize<'de> for WrittenFindings {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<WrittenFindings, D::Error> {
        let written = Value::deserialize(d)?;
        let own = part(&written, "").map_err(serde::de::Error::custom)?;
        Ok(WrittenFindings { own, written })
    }
}

impl WrittenFindings {
    /// The findings of the data file `reader`, with what is written beside its name in place of its own; `None` when
    /// that file does not read.
    pub(crate) fn over(&self, reader: &BTreeMap<String, Value>) -> Option<Findings> {
        let mut whole: Map<String, Value> = reader.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (option, written) in self.written.as_object().into_iter().flatten().filter(|(k, _)| *k != "data") {
            match (whole.get_mut(option), written) {
                (Some(Value::Object(fields)), Value::Object(own)) if option == "fields" => {
                    fields.extend(own.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
                _ => {
                    whole.insert(option.clone(), written.clone());
                }
            }
        }
        Findings::deserialize(Value::Object(whole)).ok()
    }
}

/// Whether the data file `read` holds a reader of findings.
pub(crate) fn is_reader(read: &Value) -> bool {
    Findings::deserialize(read)
        .is_ok_and(|findings| findings.data.is_none() && findings.reads_a_form() && findings.wrong().is_empty())
}

told_apart!(FindingsOf { Value::is_string => FindingsOf::As; FindingsOf::Own });
