//! The agent's own calls of a tool (06.102): what Forge's launcher on the session's PATH runs. A [`Launch`] is a tool
//! resolved in a unit as rules resolve it, with each operation's leading words and the words its template fills from
//! values (06.150); a call that starts with an operation's leading words gets those words, unless it passes their
//! flag itself. It is kept with the identities of what it was made from, so a later call runs it without planning.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use forge_core::glob::{expand, has_wildcard};
use forge_packs::model::support::Tool;
use serde::{Deserialize, Serialize};

use crate::resolve::ResolvedTool;
use crate::unit::{UnitView, environments_of};

/// A tool resolved for the agent's calls in one unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    /// The program and the words before the tool's own (the resolution's `argv`).
    pub argv: Vec<String>,
    /// The executable name the resolution runs, when `argv` ends with it (a launcher's `{tool}`) or is it.
    pub name: String,
    /// Each operation's leading words and value words.
    pub ops: Vec<LaunchOp>,
    /// The paths and globs whose identities keep it.
    pub kept_by: Vec<KeptBy>,
    /// Their identities when it was made.
    pub identities: String,
}

/// What a kept answer was made from: a path, or what a glob matches under a directory; only the glob's own text
/// is a pattern, the directory (a home, a unit) is a path whatever it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeptBy {
    /// A path, absent or present.
    Path(PathBuf),
    /// The files `pattern` matches under `base` ([`forge_core::glob::expand`]).
    Glob {
        /// The directory a relative pattern is under.
        base: PathBuf,
        /// The pattern.
        pattern: String,
    },
}

/// One operation of a [`Launch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchOp {
    /// The template's words before its first option or placeholder (`[check]`): a call starting with them is this
    /// operation.
    pub lead: Vec<String>,
    /// The words of each value its template names with a flag (`{environment.interpreter:--python}`), by flag.
    pub values: Vec<(String, Vec<String>)>,
}

impl Launch {
    /// The launch of `resolved` (of the tool `spec`) in `unit`: its operations on the resolved version's range.
    pub fn of(spec: &Tool, resolved: &ResolvedTool, unit: &dyn UnitView) -> Launch {
        let span = resolved.version.as_ref().and_then(|v| spec.span(v));
        let ops = span
            .into_iter()
            .flat_map(|s| s.ops.values().flatten())
            .map(|template| LaunchOp {
                lead: template.iter().take_while(|w| !w.starts_with('-') && !w.contains('{')).cloned().collect(),
                values: template.iter().filter_map(|w| flagged(spec, resolved, w)).collect(),
            })
            .filter(|op| !op.values.is_empty())
            .collect();
        let exe = Path::new(&resolved.argv[0]);
        let name = match resolved.argv.as_slice() {
            [_] => exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            [.., last] => last.clone(),
            [] => String::new(),
        };
        let dir = unit.root().join(unit.dir());
        let mut kept_by = vec![KeptBy::Path(exe.to_path_buf()), KeptBy::Path(dir.clone())];
        for env in environments_of(unit, spec) {
            kept_by.extend(env.root.iter().chain(&env.bin).cloned().map(KeptBy::Path));
        }
        kept_by.extend(
            crate::provided::kept_globs(spec, &resolved.values)
                .map(|pattern| KeptBy::Glob { base: dir.clone(), pattern }),
        );
        let identities = identities(&kept_by);
        Launch { argv: resolved.argv.clone(), name, ops, kept_by, identities }
    }

    /// Whether what it was made from is unchanged.
    pub fn still(&self) -> bool {
        identities(&self.kept_by) == self.identities
    }

    /// The argv of the agent's call of the executable `name` with `args`: the program (`name` beside the resolved
    /// one, or in its place in a launcher's words), then `args` with the value words of the operation they start
    /// with inserted after its leading words; `None` when `name` cannot be run from it.
    pub fn call(&self, name: &str, args: &[String]) -> Option<Vec<String>> {
        let mut argv = self.argv.clone();
        if name != self.name {
            match argv.as_mut_slice() {
                [one] => *one = Path::new(one).with_file_name(name).to_string_lossy().into_owned(),
                [.., last] => *last = name.to_owned(),
                [] => return None,
            }
            if argv.len() == 1 && !Path::new(&argv[0]).is_file() {
                return None;
            }
        }
        let starts = |op: &&LaunchOp| args.starts_with(&op.lead);
        let longest = self.ops.iter().filter(starts).map(|op| op.lead.len()).max();
        let mut added: Vec<String> = Vec::new();
        let mut flags: Vec<&str> = Vec::new();
        for op in self.ops.iter().filter(starts).filter(|op| Some(op.lead.len()) == longest) {
            for (flag, words) in &op.values {
                let passed =
                    args.iter().any(|a| a == flag || a.strip_prefix(flag.as_str()).is_some_and(|r| r.starts_with('=')));
                if !passed && !flags.contains(&flag.as_str()) {
                    flags.push(flag);
                    added.extend(words.iter().cloned());
                }
            }
        }
        let at = longest.unwrap_or(0);
        argv.extend(args[..at].iter().cloned());
        argv.extend(added);
        argv.extend(args[at..].iter().cloned());
        Some(argv)
    }
}

/// The words of a template word naming a value with a flag (`{name:--flag}`), with the flag: `None` for any other.
fn flagged(spec: &Tool, resolved: &ResolvedTool, word: &str) -> Option<(String, Vec<String>)> {
    let inner = word.strip_prefix('{')?.strip_suffix('}')?;
    let (name, flag) = inner.split_once(':')?;
    if !name.starts_with("environment.") && !spec.provided.contains_key(name) {
        return None;
    }
    let items = resolved.values.get(name).filter(|v| !v.is_empty())?;
    Some((flag.to_owned(), items.iter().flat_map(|i| [flag.to_owned(), i.clone()]).collect()))
}

/// The identities (path, size, modification time) of `kept`: each path, an absent one counted as absent, and for a
/// glob the files on this machine it matches ([`forge_core::glob::expand`], hidden names too, as launch candidates are
/// matched, 06.123).
pub fn identities(kept: &[KeptBy]) -> String {
    let id = |p: &Path| {
        std::fs::metadata(p)
            .map(|m| format!("{}:{}:{}.{}", p.display(), m.size(), m.mtime(), m.mtime_nsec()))
            .unwrap_or_else(|_| format!("{}:-", p.display()))
    };
    let mut out = Vec::new();
    for k in kept {
        match k {
            KeptBy::Glob { base, pattern } if has_wildcard(pattern) => {
                out.push(format!("{}|{pattern}:", base.display()));
                out.extend(expand(base, pattern).iter().map(|p| id(p)));
            }
            KeptBy::Glob { base, pattern } => out.push(id(&base.join(pattern))),
            KeptBy::Path(p) => out.push(id(p)),
        }
    }
    out.join(",")
}

/// The launches of a repository, kept between calls in its state (`launch.json`) for the plan they were made under.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launches {
    /// The key of the session plan they were made under.
    pub plan: String,
    /// The units' directories (`""` for the root).
    pub units: Vec<String>,
    /// By `<tool> <unit directory>`.
    pub launches: BTreeMap<String, Launch>,
}

impl Launches {
    /// The key of `tool`'s launch in the unit at `dir`.
    pub fn key(tool: &str, dir: &str) -> String {
        format!("{tool} {dir}")
    }

    /// The directory of the unit holding `rel` (repository-relative): the deepest unit directory it is in.
    pub fn unit_of(&self, rel: &str) -> &str {
        forge_core::relpath::deepest(&self.units, rel).map_or("", String::as_str)
    }
}
