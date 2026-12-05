//! Zod env schemas' keys, for `forge_env_example_ts` (the core: [`crate::support::env`]).

use crate::support::env::{Field, Settings};
use crate::support::util::re;

/// t3-env's createEnv, or a z.object(...) parsed from process.env.
pub const SETTINGS: Settings = Settings {
    fits: |text| {
        (text.contains("createEnv(") || text.contains("process.env")) && text.contains("z.")
    },
    fields: fields_ts,
};

/// `forge_env_fields_ts`: the keys of a Zod env schema (t3-env createEnv, or z.object(...)
/// parsed from process.env): UPPER_CASE keys whose value is a z. chain on the same line;
/// required = no .default(), .optional() or .catch().
fn fields_ts(text: &str) -> Vec<Field> {
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let c = re(r#"^[ \t]*["']?([A-Z][A-Z0-9_]*)["']?[ \t]*:[ \t]*z\."#).captures(l)?;
            Some(Field {
                line: i + 1,
                key: c[1].to_owned(),
                required: !re(r"\.(?:default|optional|catch)\(").is_match(l),
                class: "env".into(),
            })
        })
        .collect()
}
