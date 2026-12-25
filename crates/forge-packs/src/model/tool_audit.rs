//! A tool's audit (spec 06 `audit`, 06.104–06.113): whether the project's tool, as configured, reports what a rule
//! expects.

use forge_core::template::Template;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::ids::OpName;
use crate::model::condition::{Condition, Plan};
use crate::model::holes::holes;

holes! {
    /// What the name of the config file an audit writes names (`example_config.file`).
    ExampleFileHole {
        /// A name no other file has.
        Unique,
    }
    /// What the text of that file names (`example_config.text`).
    ExampleTextHole in program {
        /// The test's file.
        File,
    }
}

/// A config file written for each of a rule's tests, for a tool that takes its files from its config: the operation is
/// given it instead of the test's files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExampleConfig {
    /// Its name, at the top of the unit: `{unique}` is a text no other file's name has.
    pub file: Template<ExampleFileHole>,
    /// Its text: `{file}` is the test's file, its first when it has several.
    pub text: Template<ExampleTextHole>,
}

/// How a rule's tests are tried on the project's tool. An operation that reads standard input gets a test there;
/// another gets its files, written in the project while the audit runs.
#[derive(Debug, Clone)]
pub struct Audit {
    /// The operation run on each test; its `findings` say what it reports (06.110).
    pub op: OpName,
    /// Where the tool applies besides the units that configure it or depend on its package (06.105).
    pub also_when: Option<Condition<Plan>>,
    /// The config file that names a test.
    pub example_config: Option<ExampleConfig>,
}
