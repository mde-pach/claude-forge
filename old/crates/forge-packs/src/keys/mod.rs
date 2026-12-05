//! The `keys` target (§6.2, §10.5): assertions on the settings of config files, each a file
//! (its format, its place), a key path, an operation, and the change's base to compare with.
//! The engine knows formats, paths and operations; which files, keys and values matter is the
//! rule's (pack data).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{CheckTarget, OneOrMany, Rule, Stage, Target};

pub mod path;
use path::Path;

/// The words of the keys target, as the model's vocabulary.
macro_rules! vocabulary_keys {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        pub enum $name {
            $($(#[$vm])* #[serde(rename = $text)] $variant),+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

/// Assertions on config files' keys (§6.2 `keys`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeysTarget {
    /// The files whose settings it asserts, in order: repository-relative globs, each with its
    /// format and the table that holds the settings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<KeysFile>,
    /// A tool whose adapter's `config` (§16.2) adds its places: its own files (the settings at
    /// the top), and its table of a shared file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub config: Option<String>,
    /// `each` (the default): every file of `files` the change touched, and every literal path;
    /// `first`: the first file of `files` that holds (it exists, and has its table or
    /// `always`), as a tool picks its config; none: nothing is asserted.
    #[serde(default, skip_serializing_if = "KeysPick::is_each")]
    pub pick: KeysPick,
    /// `empty`: a file the change created or deleted is compared as an empty document (every
    /// entry it has is new; every entry it had is removed). By default a file missing on one
    /// side is not compared. Comparisons only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent: Option<KeysAbsent>,
    /// Its findings are advice, under `--turn` only (as `forge_advise`, §10.7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advise: bool,
    /// What the agent reads once after its findings: `accept`, the engine's text (restore what
    /// the change loosened, or ask the user to accept it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<KeysHint>,
    /// The offer step (§3.5) whose edit a file the agent's turn created gets, as `forge apply`
    /// makes it, before it is asserted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<KeysSetup>,
    #[schemars(length(min = 1))]
    pub assert: Vec<KeyAssertion>,
}

impl KeysTarget {
    /// Whether it compares the base and the change of one file (the comparisons), rather than
    /// asking what the change made fail (the requirements).
    pub fn ops(&self) -> impl Iterator<Item = KeyOp> + '_ {
        self.assert.iter().map(|a| a.op)
    }
}

/// A place of settings: a file (a repository-relative glob), its format (by default from its
/// name: `.json` jsonc, `.yaml`/`.yml` yaml, `.toml` toml, `.ini`/`.cfg` ini, `.npmrc` npmrc),
/// and the table holding the settings (dotted; an INI file's section).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeysFile {
    /// A repository-relative glob or path (`pnpm-workspace.yaml`, `**/pyproject.toml`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// The file's format, when its name does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<KeysFormat>,
    /// The dotted table holding the settings (`tool.uv`); an INI file's section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub table: Option<String>,
    /// With `pick: first`: the file holds without its table.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
}

vocabulary_keys!(
    /// A config file's format.
    KeysFormat {
        Json = "json",
        /// JSON with comments and trailing commas.
        Jsonc = "jsonc",
        Yaml = "yaml",
        Toml = "toml",
        /// Sections of `key = value` (Python's configparser): section → key → text.
        Ini = "ini",
        /// `key=value` lines (`#` and `;` comments): key → text, a key set twice (or written
        /// `key[]`) a list, a value in quotes without them.
        KvLines = "kv-lines",
        /// The first line that is not empty or a `#` comment, as one value.
        Text = "text",
    }
);

vocabulary_keys!(
    /// Which files a keys target reads.
    #[derive(Default)]
    KeysPick { #[default] Each = "each", First = "first" }
);

impl KeysPick {
    fn is_each(&self) -> bool {
        *self == KeysPick::Each
    }
}

vocabulary_keys!(
    /// A keys target's hint.
    KeysHint {
        /// "Restore it, or ask the user to accept this change."
        Accept = "accept",
    }
);

vocabulary_keys!(
    /// How a file missing on one side of a comparison is read.
    KeysAbsent { Empty = "empty" }
);

vocabulary_keys!(
    /// What an assertion holds (§6.2 `keys`).
    KeyOp {
        // comparisons of a changed file with its base copy
        /// An entry the base did not have.
        NoNewEntries = "no-new-entries",
        /// An entry the base had is gone.
        NoRemovedEntries = "no-removed-entries",
        /// An entry of the base no entry of `by` covers now (itself, a prefix of it, or `all`).
        CoverageByPrefix = "coverage-by-prefix",
        /// A value that was on (`value`, else true) is not.
        StaysOn = "stays-on",
        /// A value that is on (`value`, else true) was not.
        StaysOff = "stays-off",
        /// The value differs from the base's.
        Unchanged = "unchanged",
        /// A value lower than the base's on its `levels` (or a number, `stricter`).
        NoLoosen = "no-loosen",
        // requirements: what fails now and did not at the base
        /// A duration of at least `at_least` (`cooldown`: Forge's cooldown).
        AtLeast = "at-least",
        /// Every version the values allow is `version` or later.
        VersionAtLeast = "version-at-least",
        /// The list has one of `values`.
        ContainsAny = "contains-any",
        /// The version satisfies each range `of` names.
        Satisfies = "satisfies",
        /// The lowest majors the ranges at `key` and `with` allow are the same.
        SameMajor = "same-major",
        /// An entry whose name is in `set` has a value `allowed` matches.
        InSet = "in-set",
    }
);

impl KeyOp {
    /// Whether it compares a file with its base copy (else: a requirement, which fails now and
    /// did not at the base).
    pub fn compares(self) -> bool {
        !matches!(
            self,
            KeyOp::AtLeast
                | KeyOp::VersionAtLeast
                | KeyOp::ContainsAny
                | KeyOp::Satisfies
                | KeyOp::SameMajor
                | KeyOp::InSet
        )
    }
}

vocabulary_keys!(
    /// Which numbers are stricter (`no-loosen` on numbers).
    Stricter {
        Higher = "higher",
        /// A limit: lower is stricter, and 0 or less is none.
        Lower = "lower",
    }
);

vocabulary_keys!(
    /// The unit of a bare number (`at-least`).
    DurationUnit { Days = "days", Minutes = "minutes", Seconds = "seconds" }
);

impl DurationUnit {
    pub fn seconds(self) -> u64 {
        match self {
            DurationUnit::Days => 86_400,
            DurationUnit::Minutes => 60,
            DurationUnit::Seconds => 1,
        }
    }
}

/// The offer step a file the turn created gets (`keys` `setup`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeysSetup {
    /// The offer's id (`python/uv/setup`).
    #[schemars(length(min = 1))]
    pub offer: String,
    /// The step's `id` in that offer.
    #[schemars(length(min = 1))]
    pub step: String,
}

/// A key of another file (`satisfies`' ranges).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyRef {
    /// The other file, a repository-relative path (`package.json`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// Its format, when its name does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<KeysFormat>,
    /// The key path, or several, read there (`engines.node`).
    pub key: OneOrMany<String>,
}

/// A set of names read from another file (`in-set`): the names its `keys` give, the first
/// source of a name winning; `workspaces`: the file is read in each workspace package (§5.3,
/// `file` relative to it); `unless`: a file whose key has one of these entries gives no names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeySet {
    /// The file the names are read from (`pnpm-workspace.yaml`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// Its format, when its name does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<KeysFormat>,
    /// `true`: the file is read in each workspace package, `file` relative to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workspaces: bool,
    /// A file whose key has one of these entries gives no names (`catalogMode: strict`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<KeyIf>,
    /// The paths giving the names, each with what `{set}` says for them.
    #[schemars(length(min = 1))]
    pub keys: Vec<KeySetKey>,
}

/// Names of a set: a path ending in a wildcard gives the names it matches (its last capture);
/// another, the text values at it. `as` is what `{set}` says for them (`{1}`…: the path's
/// captures).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeySetKey {
    /// A key path; one ending in a wildcard gives the names it matches (`catalog.*`).
    #[schemars(length(min = 1))]
    pub key: String,
    /// What `{set}` says for these names (`"catalog:{1}"`).
    #[serde(rename = "as")]
    pub as_: String,
}

/// A precondition on the document (`if`): the key's entries include one of `any`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyIf {
    /// The key path read (`catalogMode`).
    #[schemars(length(min = 1))]
    pub key: String,
    /// The entries, one of which it must include (`[strict]`).
    #[schemars(length(min = 1))]
    pub any: Vec<String>,
}

/// One assertion: a key path (or several), an operation and its parameters, and what the
/// agent reads when it fails (`says`).
///
/// A path is dot-separated: a name (`"a.b"` quoted when it holds a dot), `*` (every key of a
/// map, every item of a list), `/regex/` (the keys it matches), `{a,b}` (these keys), each with
/// an optional `[k=v]` (the maps whose `k` is `v`) or `[k=*]` (a list of maps indexed by `k`).
/// A name met on a list reads each item. `a.b|c.d`: the first of these paths that is there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyAssertion {
    /// The key path, or several (their values together).
    pub key: OneOrMany<String>,
    pub op: KeyOp,
    /// The finding: `{key}`, `{table}`, `{1}`… (what the wildcards matched), `{entry}`,
    /// `{entry.<path>}`, `{before}`, `{after}`, `{value}`, `{want}`, `{duration}`, `{pins}`,
    /// `{range}`, `{range_key}`, `{with}`, `{with_value}`, `{file}`, `{setup}` (the target's
    /// setup step's value of the key, as it writes it), `{set}` (in-set: the set's `as`).
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// The file it reads instead of the target's (a repository-relative path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<KeysFormat>,
    /// Only on documents whose key has one of these entries (at the side compared: the base
    /// for what was removed, now for what was added).
    #[serde(rename = "if", default, skip_serializing_if = "Option::is_none")]
    pub if_: Option<KeyIf>,

    // ---- entries (no-new-entries, no-removed-entries, coverage-by-prefix, contains-any)
    /// A text value is a list: `words`, `lines`, or a separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub split: Option<String>,
    /// With `split: words`: options whose value is the next word (`-p no:x` is one entry).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value_flags: Vec<String>,
    /// Only the entries matching this regular expression count; with a group, the entry is
    /// what it captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub matching: Option<String>,
    /// Each entry split again by this separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub each: Option<String>,
    /// The entries are what these regular expressions match in a text value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<String>,
    /// no-new-entries over a wildcard: only a new match whose value matches this counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub values_matching: Option<String>,
    /// Entries compared without their spaces.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_space: bool,
    /// coverage-by-prefix: the key paths whose entries cover now. no-new-entries: a new entry
    /// counts only when the base's entries of these key paths covered it (by prefix, or `all`):
    /// ignoring a code the selection did not have loosens nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<OneOrMany<String>>,
    /// coverage-by-prefix and no-new-entries: the entry that covers every other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub all: Option<String>,
    /// no-new-entries with `by`: what covers when the base sets none of `by` (the tool's default
    /// selection: ruff's `E4`, `E7`, `E9`, `F`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_default: Vec<String>,
    /// contains-any: the entries one of which the list has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,

    // ---- values (stays-on, stays-off, no-loosen)
    /// stays-on / stays-off: the value that is on (default: true, or a text that reads true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// stays-on / stays-off: on is any value set but this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<Value>,
    /// no-loosen: the levels, lowest first (a list: equal levels).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<OneOrMany<String>>,
    /// no-loosen on numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stricter: Option<Stricter>,
    /// no-loosen: the level an unset key is at (default: the lowest), or `ignore` (an unset
    /// side is not compared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub unset: Option<String>,
    /// A map value is read at this key (a rule's `{level: …}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub object_key: Option<String>,
    /// A path that stops at a text holds that text for every key below it (a group's level).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inherit: bool,

    // ---- requirements
    /// at-least: `cooldown` (Forge's cooldown), or a duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub at_least: Option<String>,
    /// at-least: the unit of a bare number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<DurationUnit>,
    /// at-least: a value may be a duration (`3d`, `72h`, `7 days`, `P1W`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub durations: bool,
    /// version-at-least: the first version that holds; none: the target's `setup` step's value
    /// of the key, read through `pattern` (one source for the setup and the requirement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub version: Option<String>,
    /// version-at-least: a value counts when it matches; its group is the version range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub pattern: Option<String>,
    /// version-at-least: no value at all fails too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// satisfies: the ranges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<KeyRef>,
    /// same-major: the other key paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<OneOrMany<String>>,
    /// in-set: the names the entries at `key` (a path ending in a wildcard) are held to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<KeySet>,
    /// in-set: an entry whose value matches this regular expression holds. The entries
    /// comparisons (`no-new-entries`, `no-removed-entries`): an entry it matches (after
    /// `matching` and `each`) is not counted, a value allowlist (pytest's `--allow-hosts`
    /// loopback hosts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub allowed: Option<String>,
}

/// A path rather than a glob.
pub fn literal(file: &str) -> bool {
    !file.contains(['*', '?', '[', '{'])
}

/// The check that runs a rule's keys targets (§10.5): one per rule, at the index of its first
/// keys target, in the `lint` stage, when a file they read changed: `forge_keys`, or
/// `forge_advise forge_keys` when its findings are advice.
pub fn check_of(rule: &Rule) -> Option<(usize, CheckTarget)> {
    let mut first = None;
    let mut when: Vec<String> = Vec::new();
    let mut advise = false;
    let add = |f: &str, when: &mut Vec<String>| {
        if !when.iter().any(|w| w == f) {
            when.push(f.to_owned());
        }
    };
    for (i, t) in rule.enforce.iter().enumerate() {
        let Target::Keys(k) = t else { continue };
        first.get_or_insert(i);
        advise |= k.advise;
        for f in &k.files {
            add(&f.file, &mut when);
        }
        if let Some(tool) = &k.config
            && let Some(c) = crate::adapter::Adapter::builtin(tool).and_then(|a| a.config.clone())
        {
            for p in &c.places {
                add(&format!("**/{}", p.file), &mut when);
            }
        }
        for a in &k.assert {
            if let Some(f) = &a.file {
                add(f, &mut when);
            }
            if let Some(o) = &a.of {
                add(&o.file, &mut when);
            }
            if let Some(set) = &a.set {
                add(
                    &if set.workspaces {
                        format!("**/{}", set.file)
                    } else {
                        set.file.clone()
                    },
                    &mut when,
                );
            }
        }
    }
    let run = if advise {
        "forge_advise forge_keys"
    } else {
        "forge_keys"
    };
    first.map(|i| {
        (
            i,
            CheckTarget {
                stage: Stage::Lint,
                run: run.to_owned(),
                changed_run: None,
                fix_run: None,
                fix_lints: None,
                format_stdin: None,
                when_changed: Some(when),
                config_files: None,
                fail_on_warnings: None,
                timeout: None,
                base: None,
            },
        )
    })
}

/// A duration in seconds: `3d`, `72h`, `90s`, `500ms`, `2w`, `5m`; `7 days`, `36 hours`,
/// `2 weeks`; ISO 8601's `P1W`, `P3D`, `PT72H`.
pub fn duration_seconds(v: &str) -> Option<f64> {
    let v = v.trim().to_lowercase();
    let short = regex::Regex::new(r"^([0-9]+(?:\.[0-9]+)?)(ms|s|m|h|d|w)$").ok()?;
    if let Some(c) = short.captures(&v) {
        let n: f64 = c[1].parse().ok()?;
        let unit = match &c[2] {
            "ms" => 0.001,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            "d" => 86_400.0,
            _ => 604_800.0,
        };
        return Some(n * unit);
    }
    let iso = regex::Regex::new(
        r"^p(?:([0-9]+)w)?(?:([0-9]+)d)?(?:t(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)s)?)?$",
    )
    .ok()?;
    if v.len() > 1
        && let Some(c) = iso.captures(&v)
        && !v.ends_with('t')
    {
        let part = |i: usize, s: f64| {
            c.get(i)
                .and_then(|m| m.as_str().parse::<f64>().ok())
                .map_or(0.0, |n| n * s)
        };
        return Some(
            part(1, 604_800.0) + part(2, 86_400.0) + part(3, 3600.0) + part(4, 60.0) + part(5, 1.0),
        );
    }
    let words =
        regex::Regex::new(r"^([0-9]+)[ \t]*(weeks?|days?|hours?|minutes?|seconds?)$").ok()?;
    if let Some(c) = words.captures(&v) {
        let n: f64 = c[1].parse().ok()?;
        let unit = match &c[2][..1] {
            "w" => 604_800.0,
            "d" => 86_400.0,
            "h" => 3600.0,
            "m" => 60.0,
            _ => 1.0,
        };
        return Some(n * unit);
    }
    None
}

/// What is wrong with a keys target beyond its schema (§6.3): a key path, a regular expression,
/// an operation without what it needs.
pub fn validate(t: &KeysTarget) -> Result<(), String> {
    if t.files.is_empty() && t.config.is_none() {
        return Err("a keys target names its files or a tool's config".into());
    }
    if t.pick == KeysPick::First && t.files.iter().any(|f| !literal(&f.file)) {
        return Err("pick: first reads paths, not globs".into());
    }
    for a in &t.assert {
        let op = a.op;
        let mut keys: Vec<&String> = a.key.as_slice().iter().collect();
        keys.extend(a.by.iter().flat_map(|b| b.as_slice()));
        keys.extend(a.with.iter().flat_map(|b| b.as_slice()));
        keys.extend(a.of.iter().flat_map(|o| o.key.as_slice()));
        keys.extend(a.if_.iter().map(|c| &c.key));
        if let Some(set) = &a.set {
            keys.extend(set.keys.iter().map(|k| &k.key));
            keys.extend(set.unless.iter().map(|c| &c.key));
        }
        for k in keys {
            Path::parse(k)?;
        }
        for p in a
            .patterns
            .iter()
            .chain(&a.matching)
            .chain(&a.values_matching)
            .chain(&a.pattern)
            .chain(&a.allowed)
        {
            if regex::Regex::new(&format!("(?-u:{p})"))
                .or_else(|_| regex::Regex::new(p))
                .is_err()
            {
                return Err(format!("{op}: {p} is not a regular expression"));
            }
        }
        let need = |ok: bool, what: &str| -> Result<(), String> {
            if ok {
                Ok(())
            } else {
                Err(format!("{op} needs {what}"))
            }
        };
        match op {
            KeyOp::NoLoosen => need(
                a.levels.is_empty() != a.stricter.is_none(),
                "levels or stricter (one of them)",
            )?,
            KeyOp::VersionAtLeast => need(
                a.version.is_some() || t.setup.is_some(),
                "version, or the target's setup (whose value of the key gives it)",
            )?,
            KeyOp::ContainsAny => need(!a.values.is_empty(), "values")?,
            _ if !a.by_default.is_empty() && (op != KeyOp::NoNewEntries || a.by.is_none()) => {
                need(false, "no by_default: it goes with no-new-entries and by")?
            }
            KeyOp::Satisfies => need(a.of.is_some(), "of (the ranges)")?,
            KeyOp::SameMajor => need(a.with.is_some(), "with (the other keys)")?,
            KeyOp::InSet => {
                need(a.set.is_some(), "set (where the names are)")?;
                need(
                    a.key
                        .as_slice()
                        .iter()
                        .all(|k| Path::parse(k).is_ok_and(|p| p.ends_wild())),
                    "a key path ending in a wildcard (the entries' names)",
                )?
            }
            KeyOp::AtLeast => need(
                a.unit.is_some() || a.durations,
                "a unit for bare numbers, or durations",
            )?,
            KeyOp::StaysOn | KeyOp::StaysOff => need(
                !(a.value.is_some() && a.unless.is_some()),
                "value or unless, not both",
            )?,
            _ => {}
        }
        if let Some(at) = &a.at_least
            && at != "cooldown"
            && duration_seconds(at).is_none()
        {
            return Err(format!(
                "{op}: at_least is cooldown or a duration, not {at}"
            ));
        }
    }
    Ok(())
}
