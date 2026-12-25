//! What `run` names, wherever a pack file runs something: `<tool>/<operation>`, or Forge's own code, `forge/<name>`.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Deserialize;

/// What `run` names.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub(crate) enum Call {
    /// A tool's operation (`uv/lock`).
    Operation { tool: String, op: String },
    /// Forge's own code (`forge/lock-sync`): the engine's, or a pack's.
    Forge(String),
}

/// The word before the `/` that stands for Forge, not for a tool.
const FORGE: &str = "forge";

impl TryFrom<String> for Call {
    type Error = String;

    fn try_from(written: String) -> Result<Call, String> {
        match written.split_once('/') {
            Some((FORGE, name)) => Ok(Call::Forge(name.to_owned())),
            Some((tool, op)) => Ok(Call::Operation { tool: tool.to_owned(), op: op.to_owned() }),
            None => Err(format!("{written:?} is no `<tool>/<operation>` and no `{FORGE}/<name>`")),
        }
    }
}

impl JsonSchema for Call {
    fn schema_name() -> Cow<'static, str> {
        "Call".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "pattern": "^[a-z][a-z0-9-]*/[a-z][a-z0-9-]*$"})
    }
}
