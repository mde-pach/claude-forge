//! Environment variables (`env.sh`): the .env template lists what the settings code reads.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::Report;

use crate::support::data::Run;
use crate::support::util::{dirname, join, re};

/// One settings field: its line, environment variable, whether it has no default, its class.
pub struct Field {
    pub line: usize,
    pub key: String,
    pub required: bool,
    pub class: String,
}

/// The role of the .env templates.
const TEMPLATES: &str = "env-template";

/// The .env templates of a directory (the role `env-template`), by name.
fn templates_in(run: &Run<'_>, dir: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(run.path(dir)) else {
        return vec![];
    };
    let mut v: Vec<String> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| run.role(TEMPLATES, &join(dir, n)))
        .collect();
    v.sort();
    v
}

/// What a language's settings code is: whether a file holds it, and its fields.
pub struct Settings {
    pub fits: fn(&str) -> bool,
    pub fields: fn(&str) -> Vec<Field>,
}

/// `forge_env_example_py`, `forge_env_example_ts`: not with `--all`. A settings field or env
/// schema key of a file the change touched appears in the .env template of the nearest directory
/// that has one: always when it has no default, and also with a default when the template
/// already lists at least half of that class's variables. A template that lists none of them is
/// not about it.
pub fn env_example(run: &Run<'_>, settings: &Settings) -> Report {
    let mut r = Report::default();
    if run.all() {
        return r;
    }
    for f in run.files() {
        let Some(text) = run.read(f) else { continue };
        if !(settings.fits)(&text) {
            continue;
        }
        let mut d = dirname(f);
        let names = loop {
            let t = templates_in(run, &d);
            if !t.is_empty() || d == "." {
                break t;
            }
            d = dirname(&d);
        };
        if names.is_empty() {
            continue;
        }
        let paths: Vec<String> = names.iter().map(|n| join(&d, n)).collect();
        let mut have: BTreeSet<String> = BTreeSet::new();
        for p in &paths {
            for l in run.read(p).unwrap_or_default().lines() {
                if let Some(c) =
                    re(r"^[ \t]*(?:export[ \t]+)?#?[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*=")
                        .captures(l)
                {
                    have.insert(c[1].to_uppercase());
                }
            }
        }
        let found = |k: &str| {
            let k = k.to_uppercase();
            have.contains(&k) || have.iter().any(|h| h.starts_with(&format!("{k}_")))
        };
        let fields = (settings.fields)(&text);
        let mut tot: BTreeMap<&str, usize> = BTreeMap::new();
        let mut got: BTreeMap<&str, usize> = BTreeMap::new();
        for fl in &fields {
            *tot.entry(&fl.class).or_default() += 1;
            if found(&fl.key) {
                *got.entry(&fl.class).or_default() += 1;
            }
        }
        let shown = paths.join(", ");
        for fl in &fields {
            let g = got.get(fl.class.as_str()).copied().unwrap_or(0);
            if g == 0 || found(&fl.key) {
                continue;
            }
            if fl.required || g * 2 >= tot[fl.class.as_str()] {
                r.findings.push(run.at(
                    f,
                    Some(fl.line as u32),
                    format!(
                        "{} is not in {shown}; add it there (a placeholder value is fine) so the next person to set up the project knows it exists",
                        fl.key
                    ),
                ));
            }
        }
    }
    r
}
