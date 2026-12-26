//! A tool's audit (spec 06 `audit`, 06.104–06.113): whether the project's tool, as configured, reports what a rule
//! expects.

use forge_core::template::Template;
use indexmap::IndexMap;
use serde::Deserialize;

use crate::ids::OpName;
use crate::model::condition::{Condition, Plan};
use crate::model::holes::holes;

holes! {
    /// What the name of the config file an audit writes names (`example_config`).
    ExampleFileHole {
        /// A name no other file has.
        Unique,
    }
    /// What the text of that file names (`example_config`).
    ExampleTextHole in program {
        /// The test's file.
        File,
    }
}

/// A config file written for each of a rule's tests, for a tool that takes its files from its config: the operation is
/// given it instead of the test's files. Written `{<file>: <text>}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "IndexMap<String, Template<ExampleTextHole>>")]
pub struct ExampleConfig {
    /// Its name, at the top of the unit: `{unique}` is a text no other file's name has.
    pub file: Template<ExampleFileHole>,
    /// Its text: `{file}` is the test's file, its first when it has several.
    pub text: Template<ExampleTextHole>,
}

impl TryFrom<IndexMap<String, Template<ExampleTextHole>>> for ExampleConfig {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(written: IndexMap<String, Template<ExampleTextHole>>) -> Result<ExampleConfig, String> {
        let [(file, text)] = <[_; 1]>::try_from(written.into_iter().collect::<Vec<_>>())
            .map_err(|_| "it is one file and its text".to_owned())?;
        Ok(ExampleConfig { file: Template::parse(&file).map_err(|e| e.to_string())?, text })
    }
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
