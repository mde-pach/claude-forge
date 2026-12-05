//! `commands/<cmd>.yaml` (spec 06 Formats; read by the guard, spec 04).

use schemars::JsonSchema;
use serde::Deserialize;

use super::{OneOrMany, True};

/// What the guard knows about a command line beyond the shell. Its name is the file stem.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandFile {
    pub(crate) aliases: Option<Vec<String>>,
    pub(crate) versioned: Option<True>,
    pub(crate) options: Option<OptionClasses>,
    pub(crate) does: Option<Does>,
    pub(crate) subcommands: Option<Vec<Subcommand>>,
    pub(crate) exec: Option<Exec>,
    pub(crate) bins: Option<True>,
    pub(crate) alone: Option<Alone>,
    pub(crate) wrapper: Option<Wrapper>,
    pub(crate) environment: Option<True>,
    pub(crate) environment_var: Option<String>,
    pub(crate) managed_by: Option<String>,
    pub(crate) manager: Option<Manager>,
    pub(crate) declared: Option<Vec<Declared>>,
    pub(crate) local: Option<Vec<String>>,
    pub(crate) shell: Option<Shell>,
    pub(crate) interprets: Option<Interprets>,
    pub(crate) nested: Option<Nested>,
    pub(crate) stdin: Option<Stdin>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Does {
    Install,
    Add,
    Sync,
    Change,
    ToolInstall,
    Venv,
    Run,
    Exec,
    Create,
    Read,
}

/// Option classes: the first eight take the next word, the others take none.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OptionClasses {
    pub(crate) value: Option<Vec<String>>,
    pub(crate) dir: Option<Vec<String>>,
    pub(crate) requirements: Option<Vec<String>>,
    pub(crate) with: Option<Vec<String>>,
    pub(crate) interpreter: Option<Vec<String>>,
    pub(crate) package: Option<Vec<String>>,
    pub(crate) module: Option<Vec<String>>,
    pub(crate) files_from: Option<Vec<String>>,
    pub(crate) editable: Option<Vec<String>>,
    pub(crate) elsewhere: Option<Vec<String>>,
    pub(crate) dry_run: Option<Vec<String>>,
    pub(crate) program: Option<Vec<String>>,
    pub(crate) writes: Option<Vec<String>>,
    pub(crate) locked: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Subcommand {
    #[schemars(length(min = 1))]
    pub(crate) sub: Vec<String>,
    pub(crate) does: Option<Does>,
    pub(crate) options: Option<OptionClasses>,
    pub(crate) exec: Option<Exec>,
    pub(crate) elsewhere: Option<True>,
    pub(crate) leading: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exec {
    pub(crate) always: Option<True>,
    pub(crate) installed: Option<Vec<Installed>>,
    pub(crate) scoped: Option<True>,
    pub(crate) paths: Option<True>,
    pub(crate) remote: Option<String>,
    pub(crate) fetches: Option<Vec<String>>,
    pub(crate) late_options: Option<True>,
    pub(crate) initializer: Option<Initializer>,
    pub(crate) templates: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Installed {
    pub(crate) path: String,
    pub(crate) executable: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Initializer {
    pub(crate) name: String,
    pub(crate) scope: String,
    pub(crate) scoped: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Alone {
    pub(crate) does: Does,
    pub(crate) options: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wrapper {
    pub(crate) value: Option<Vec<String>>,
    pub(crate) chdir: Option<Vec<String>>,
    pub(crate) split: Option<Vec<String>>,
    pub(crate) operand: Option<True>,
    pub(crate) lookup: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manager {
    pub(crate) fact: String,
    pub(crate) values: Option<Vec<String>>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: String,
    pub(crate) detail: Option<String>,
    pub(crate) add: Option<String>,
    pub(crate) sync: Option<String>,
    pub(crate) requirements: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declared {
    pub(crate) fact: String,
    pub(crate) values: Vec<String>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: String,
    pub(crate) detail: String,
    pub(crate) pin: Option<String>,
    pub(crate) spec: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Shell {
    pub(crate) script: OneOrMany<String>,
    pub(crate) files: Option<bool>,
    pub(crate) applets: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stdin {
    pub(crate) value: Option<Vec<String>>,
    pub(crate) program: Option<Vec<String>>,
    pub(crate) reads: Option<Vec<String>>,
    pub(crate) before: Option<Vec<String>>,
    pub(crate) clusters: Option<True>,
}

/// What text the command runs as a nested command line besides a `shell` script option (resolution 89).
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Interprets {
    /// What it reads on its input, when given no script (`echo 'rm -rf x' | sh`).
    Stdin,
    /// Its arguments, joined (`eval 'rm -rf x'`).
    Argument,
}

/// Commands nested in the arguments: the words after `after` up to one of `until` run (`find -exec … ;`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nested {
    pub(crate) after: OneOrMany<String>,
    #[schemars(length(min = 1))]
    pub(crate) until: Vec<String>,
}
