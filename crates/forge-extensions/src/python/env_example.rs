//! `env-example-py`: a pydantic-settings class's fields in a changed file are in the `.env` template next to it
//! (the core: [`crate::support::env_template`]).

use forge_sdk::action::Change;

use crate::support::env_template::{self, Default, Field, Settings};
use crate::support::pyast::{self, N, args, assign, bases, body, ident, is_class, last_name, line, name_of, string};
use crate::support::{Answer, Call};

/// The check: the settings fields of a changed file are in its `.env` template.
pub(crate) fn check(call: &Call<'_>, _: &Change) -> Answer {
    env_template::check(call, &SETTINGS)
}

/// pydantic-settings' `BaseSettings` classes.
const SETTINGS: Settings = Settings { fits: |text| text.contains("BaseSettings"), fields };

/// The fields of each `BaseSettings` subclass at the module's top (`env_prefix`, `alias`, `case_sensitive` applied);
/// fields with `AliasChoices` or `AliasPath` are left out.
fn fields(text: &str) -> Vec<Field> {
    let Some(module) = pyast::parse(text) else { return Vec::new() };
    let settings = |st: &N| is_class(st) && bases(st).iter().any(|b| last_name(b).contains("BaseSettings"));
    body(&module.root()).iter().filter(|st| settings(st)).flat_map(class_fields).collect()
}

/// The fields of one settings class.
fn class_fields(class: &N) -> Vec<Field> {
    let prefix = option(class, "env_prefix").and_then(|v| string(&v)).unwrap_or_default();
    let sensitive = option(class, "case_sensitive").is_some_and(|v| v.text() == "True");
    let mut out = Vec::new();
    for st in body(class) {
        let (Some(a), Some(annotation)) = (assign(&st), st.field("type")) else { continue };
        let Some(name) = a.targets.first().and_then(ident).filter(|n| n != "model_config") else { continue };
        let names = |name: &str| st.dfs().any(|n| ident(&n).as_deref() == Some(name));
        if annotation.text().contains("ClassVar") || names("AliasChoices") || names("AliasPath") {
            continue;
        }
        let alias = ["validation_alias", "alias"].iter().find_map(|k| string(&option(&st, k)?));
        let key = alias.unwrap_or_else(|| format!("{prefix}{name}"));
        out.push(Field {
            line: line(&st),
            key: if sensitive { key } else { key.to_uppercase() },
            default: default_of(a.value.as_ref()),
            class: name_of(class),
        });
    }
    out
}

/// The value `node` gives `name`: a keyword argument (`SettingsConfigDict(env_prefix=…)`) or an assignment
/// (`class Config: env_prefix = …`).
fn option<'r>(node: &N<'r>, name: &str) -> Option<N<'r>> {
    node.dfs().find_map(|n| match &*n.kind() {
        "keyword_argument" => n.field("name").filter(|k| k.text() == name).and_then(|_| n.field("value")),
        "assignment" => n.field("left").filter(|k| k.text() == name).and_then(|_| n.field("right")),
        _ => None,
    })
}

/// Whether a field's value (`3`, `Field(...)`) gives it a default.
fn default_of(value: Option<&N>) -> Default {
    let Some(value) = value else { return Default::Required };
    if value.kind() != "call" || last_name(value) != "Field" {
        return Default::Defaulted;
    }
    let a = args(value);
    let named = a.kw.iter().find(|(k, _)| k == "default" || k == "default_factory").map(|(_, v)| v);
    match a.pos.first().or(named) {
        Some(v) if v.kind() != "ellipsis" => Default::Defaulted,
        _ => Default::Required,
    }
}
