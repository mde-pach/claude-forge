//! The unit's OpenAPI documents, found by their content (an `openapi` / `swagger` version near the top): what
//! `openapi-lint` and `openapi-breaking` both read.

use forge_sdk::files::FileView;

use crate::support::{ExtError, regex};

/// How far into a file its OpenAPI version is looked for.
const HEAD_BYTES: usize = 4096;

/// Whether `rel` is an OpenAPI or Swagger document (JSON or YAML).
pub(super) fn is_spec(view: &FileView, rel: &str) -> Result<bool, ExtError> {
    if !(rel.ends_with(".json") || rel.ends_with(".yaml") || rel.ends_with(".yml")) {
        return Ok(false);
    }
    let Some(text) = view.read_text(rel)? else {
        return Ok(false);
    };
    let head = text.get(..HEAD_BYTES).unwrap_or(&text);
    Ok(regex!(r#"["']?(openapi|swagger)["']?\s*:\s*["']?[0-9]"#).is_match(head))
}
