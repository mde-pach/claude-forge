//! Reading and taking out what Forge owns in a project's tool config (an include line, an owned key) from the
//! record alone (10.57): the dialect comes from the file's name, the key and value from the record. Adding and
//! taking out are the dialect's (forge-tools, 06.61, 10.61).

use forge_tools::config::{DialectKind, Removal};
use serde_json::Value;

use crate::place::KeyPath;

pub(crate) use forge_tools::config::holds;

/// What a config holds at a key (`None` when the key is absent, or the format cannot be read).
pub(crate) fn value_at(file: &str, text: &str, key: &KeyPath) -> Option<Value> {
    DialectKind::of_config(file)?
        .dialect()
        .get(text, key.segments())
}

/// Takes `key` = `value` out of `text`. `created`: Forge created the file, which goes when left holding nothing.
pub(crate) fn take_out(
    file: &str,
    text: &str,
    key: &KeyPath,
    value: &Value,
    created: bool,
) -> Removal {
    match DialectKind::of_config(file) {
        Some(kind) => kind
            .dialect()
            .remove_include(text, key.segments(), value, created),
        None => Removal::Manual(format!("take {key} = {value} out of {file}")),
    }
}
