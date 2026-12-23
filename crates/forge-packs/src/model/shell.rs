//! What a shell command holds (spec 04.73): its text, parsed at load over the placeholders a run fills, each naming
//! something loaded.

use forge_core::keypath::Segments;
use forge_core::template::{Hole, Template};

use crate::ids::{FactName, OpName, RoleName, ToolId};

/// A placeholder of a shell command (04.73).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellHole {
    /// `{files}`: the run's files, relative to the unit.
    Files,
    /// `{file}`: the one file.
    File,
    /// `{base}`: the base copies of the unit.
    Base,
    /// `{tmp}`: the run's scratch directory.
    Tmp,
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
            "tmp" => ShellHole::Tmp,
            "state_dir" => ShellHole::StateDir,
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
                    return Err("only {files}, {file}, {base}, {tmp}, {state_dir}, {role:<name>}, {fact:<name>}, \
                                {setting.<key>} and {op:<tool>/<op>} can stand here (04.73)"
                        .to_owned());
                }
            }
        })
    }

    /// The shell's `${name}`, an escaped brace, and a regular expression's `{6}`.
    fn is_text(before: &str, name: &str) -> bool {
        before.ends_with(['$', '\\']) || name.chars().all(|c| c.is_ascii_digit() || c == ',')
    }
}

/// A shell command of a rule.
#[derive(Debug, Clone)]
pub struct Script {
    /// What `sh -c` runs, once filled.
    pub text: Template<ShellHole>,
    /// The tools put on its PATH.
    pub path: Vec<ToolId>,
}

impl Script {
    /// Every tool it runs: those on its PATH, then those of its `{op:<tool>/<op>}`.
    pub fn tools(&self) -> impl Iterator<Item = &ToolId> {
        self.path.iter().chain(self.text.holes().filter_map(|h| match h {
            ShellHole::Op(tool, _) => Some(tool),
            _ => None,
        }))
    }
}
