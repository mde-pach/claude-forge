//! The core of `env-example-py` and `env-example-ts`: a settings field of a file the change touched appears in the
//! `.env` template of the nearest directory that has one (the role `env-template`): always when it has no
//! default, and also with a default when the template already lists at least half of that class's variables. A
//! template that lists none of them is not about it.

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::action::{ActionResponse, Attribution, Candidate};

use super::text::{dir_of, line_no};
use super::{Answer, Call, regex};

/// The role of the `.env` templates.
const TEMPLATES: &str = "env-template";

/// Whether a settings field has a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Default {
    /// It has none: the variable must be set.
    Required,
    /// It has one.
    Defaulted,
}

/// One settings field: its line (from 0), its environment variable, whether it has a default, its class.
#[derive(Debug, Clone)]
pub(crate) struct Field {
    /// Its line, from 0.
    pub(crate) line: usize,
    /// The environment variable it reads.
    pub(crate) key: String,
    /// Whether it has a default.
    pub(crate) default: Default,
    /// The settings class (or schema) it belongs to.
    pub(crate) class: String,
}

/// What a language's settings code is: whether a file holds it, and its fields.
pub(crate) struct Settings {
    /// Whether a file's text may hold settings.
    pub(crate) fits: fn(&str) -> bool,
    /// The fields of a file's text.
    pub(crate) fields: fn(&str) -> Vec<Field>,
}

/// The check: nothing for the whole project (it holds what a change does); for each of the run's files holding
/// settings, the fields its nearest template leaves out.
pub(crate) fn check(call: &Call<'_>, settings: &Settings) -> Answer {
    if call.change().is_none() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let templates = call.role(TEMPLATES)?;
    let mut found = Vec::new();
    for f in call.files() {
        let Some(text) = call.read(f)? else { continue };
        if !(settings.fits)(&text) {
            continue;
        }
        let Some(paths) = nearest(templates, dir_of(f)) else {
            continue;
        };
        let mut have = BTreeSet::new();
        for p in &paths {
            for l in call.read(p)?.unwrap_or_default().lines() {
                if let Some(c) = regex!(r"^[ \t]*(?:export[ \t]+)?#?[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*=").captures(l)
                {
                    have.insert(c[1].to_uppercase());
                }
            }
        }
        found.extend(missing(f, &(settings.fields)(&text), &have, &paths.join(", "), call));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The templates of the nearest directory at or above `dir` that has one, by path.
fn nearest(templates: &[String], dir: &str) -> Option<Vec<String>> {
    let mut d = dir;
    loop {
        let mut here: Vec<String> = templates.iter().filter(|t| dir_of(t) == d).cloned().collect();
        if !here.is_empty() {
            here.sort();
            return Some(here);
        }
        if d.is_empty() {
            return None;
        }
        d = dir_of(d);
    }
}

/// The candidates of `file`'s fields the templates (`have`, upper-cased) leave out.
fn missing(file: &str, fields: &[Field], have: &BTreeSet<String>, shown: &str, call: &Call<'_>) -> Vec<Candidate> {
    let found = |k: &str| {
        let k = k.to_uppercase();
        have.contains(&k) || have.iter().any(|h| h.starts_with(&format!("{k}_")))
    };
    let mut total: BTreeMap<&str, usize> = BTreeMap::new();
    let mut listed: BTreeMap<&str, usize> = BTreeMap::new();
    for fl in fields {
        *total.entry(&fl.class).or_default() += 1;
        if found(&fl.key) {
            *listed.entry(&fl.class).or_default() += 1;
        }
    }
    fields
        .iter()
        .filter(|fl| {
            let got = listed.get(fl.class.as_str()).copied().unwrap_or(0);
            let all = total.get(fl.class.as_str()).copied().unwrap_or(0);
            got > 0 && !found(&fl.key) && (fl.default == Default::Required || got * 2 >= all)
        })
        .map(|fl| {
            call.at_line(
                file,
                line_no(fl.line),
                format!(
                    "{} is not in {shown}; add it there (a placeholder value is fine) so the next person to set up the project knows it exists",
                    fl.key
                ),
            )
        })
        .collect()
}
