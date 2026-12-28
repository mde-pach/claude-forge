//! What a shell command holds (spec 04.73): its text, parsed at load over the placeholders a run fills, each naming
//! something loaded.

use forge_core::keypath::Segments;
use forge_core::template::{Hole, Template, means};

use crate::ids::{FactName, OpName, RoleName, ToolId};
use crate::model::tool_findings::Findings;

/// A placeholder of a shell command (04.73).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellHole {
    /// `{files}`: the run's files, relative to the unit.
    Files,
    /// `{file}`: the one file.
    File,
    /// `{base}`: the base copies of the unit.
    Base,
    /// `{scratch}`: the folder of this run, empty at first and removed after it.
    Scratch,
    /// `{state_dir}`: the rule's state directory (04.131).
    StateDir,
    /// `{role:<name>}`: the role's files, one per line.
    Role(RoleName),
    /// `{fact:<name>}`: a fact's value.
    Fact(FactName),
    /// `{setting.<key>}`: a setting of the rule's pack.
    Setting(Segments),
    /// `{op:<tool>/<op>}`: the operation's command line.
    Op(ToolId, OpName),
}

impl Hole for ShellHole {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn parse(name: &str) -> Result<ShellHole, String> {
        let said = |e: crate::ids::IdError| e.to_string();
        Ok(match name {
            "files" => ShellHole::Files,
            "file" => ShellHole::File,
            "base" => ShellHole::Base,
            "scratch" => ShellHole::Scratch,
            "state_dir" => ShellHole::StateDir,
            "tmp" => return Err("the folder of a run is {scratch} (04.73)".to_owned()),
            _ => {
                if let Some(role) = name.strip_prefix("role:") {
                    ShellHole::Role(RoleName::parse(role).map_err(said)?)
                } else if let Some(fact) = name.strip_prefix("fact:") {
                    ShellHole::Fact(FactName::parse(fact).map_err(said)?)
                } else if let Some(key) = name.strip_prefix("setting.") {
                    ShellHole::Setting(Segments::parse(key).map_err(|e| e.to_string())?)
                } else if let Some(op) = name.strip_prefix("op:") {
                    let (tool, op) = op.split_once('/').ok_or("an operation is {op:<tool>/<op>}")?;
                    ShellHole::Op(ToolId::parse(tool).map_err(said)?, OpName::parse(op).map_err(said)?)
                } else {
                    return Err("only {files}, {file}, {base}, {scratch}, {state_dir}, {role:<name>}, {fact:<name>}, \
                                {setting.<key>} and {op:<tool>/<op>} can stand here (04.73)"
                        .to_owned());
                }
            }
        })
    }

    /// A script's braces are its own (`${name}`, `awk '{print}'`, `HEAD^{commit}`) unless they are shaped as Forge's
    /// (04.73): a plain name or a prefix, well or badly spelt.
    fn is_text(before: &str, name: &str) -> bool {
        let ours = PREFIXES.iter().any(|p| name.starts_with(p))
            || means(name, PLAIN)
            || name == "tmp"
            || misspelt_prefix(name);
        before.ends_with('$') || !ours
    }

    const ESCAPED: bool = true;
}

/// The placeholders that are one name.
const PLAIN: [&str; 5] = ["files", "file", "base", "scratch", "state_dir"];
/// What starts the others.
const PREFIXES: [&str; 4] = ["role:", "fact:", "setting.", "op:"];

/// Whether `name` is a prefix badly spelt, then a name.
fn misspelt_prefix(name: &str) -> bool {
    let Some((word, rest)) = name.split_once([':', '.']) else { return false };
    rest.starts_with(|c: char| c.is_ascii_lowercase()) && means(word, ["role", "fact", "setting"])
}

/// A shell command of a rule.
#[derive(Debug, Clone)]
pub struct Script {
    /// What `sh -c` runs, once filled.
    pub text: Template<ShellHole>,
    /// How what it prints is read; `None`: as lines `path:line: message` (04.74).
    pub findings: Option<Box<Findings>>,
}

impl Script {
    /// Every tool it runs: those of its `{op:<tool>/<op>}`.
    pub(crate) fn tools(&self) -> impl Iterator<Item = &ToolId> {
        self.text.holes().filter_map(|h| match h {
            ShellHole::Op(tool, _) => Some(tool),
            _ => None,
        })
    }

    /// Whether it names the files of its run: all of them, or the one of a run in each.
    pub fn takes_files(&self) -> bool {
        self.text.holes().any(|hole| matches!(hole, ShellHole::Files | ShellHole::File))
    }
}
