//! `env-example-ts`: a Zod env schema's keys in a changed file are in the `.env` template next to it (the core:
//! [`crate::support::env_template`]).

use forge_sdk::{Registry, kind};

use crate::support::env_template::{self, Default, Field, Settings};
use crate::support::{Call, regex, respond};

/// Registers `env-example-ts`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("env-example-ts", |req, ports| {
        respond(req, ports, |c: &Call<'_>| env_template::check(c, &SETTINGS))
    });
}

/// t3-env's `createEnv`, or a `z.object(...)` parsed from `process.env`.
const SETTINGS: Settings = Settings {
    fits: |text| (text.contains("createEnv(") || text.contains("process.env")) && text.contains("z."),
    fields,
};

/// The keys of a Zod env schema: UPPER_CASE keys whose value is a `z.` chain on the same line; required without
/// `.default()`, `.optional()` or `.catch()`.
fn fields(text: &str) -> Vec<Field> {
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let c = regex!(r#"^[ \t]*["']?([A-Z][A-Z0-9_]*)["']?[ \t]*:[ \t]*z\."#).captures(l)?;
            let default = if regex!(r"\.(?:default|optional|catch)\(").is_match(l) {
                Default::Defaulted
            } else {
                Default::Required
            };
            Some(Field { line: i, key: c[1].to_owned(), default, class: "env".to_owned() })
        })
        .collect()
}
