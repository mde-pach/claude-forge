//! PEP 508 requirement strings and pip's requirements files (their PEP 440 specifiers are forge-sdk's
//! `version` notations).

use std::sync::LazyLock;

use forge_sdk::version::{DepVersion, pep440_lowest};
use regex::Regex;

/// A PEP 508 requirement: its name as written and its version specifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Requirement {
    /// The distribution's name as written (`FastAPI`).
    pub(super) name: String,
    /// The text after the name and its extras, markers included (`>=0.110 ; python_version>"3"`).
    pub(super) specifier: String,
}

impl Requirement {
    /// Reads a requirement string (`fastapi[all]>=0.110 ; python_version>"3"`); `None` when it names nothing.
    pub(super) fn parse(req: &str) -> Option<Requirement> {
        static REQ: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").expect("a valid regex")
        });
        let c = REQ.captures(req)?;
        Some(Requirement { name: c[1].to_owned(), specifier: c[2].to_owned() })
    }

    /// The lowest version its specifier admits.
    pub(super) fn lowest(&self) -> DepVersion {
        pep440_lowest(&self.specifier)
    }
}

/// A requirements file's requirements, in order: options, includes, editable installs, URLs and comments skipped;
/// `name @ url` keeps its name.
pub(super) fn requirements_lines(text: &str) -> Vec<Requirement> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.find(" #").map_or(raw, |i| &raw[..i]).trim();
        let line = line.split(';').next().unwrap_or("");
        let line = line.split(" @ ").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') || line.contains("://") {
            continue;
        }
        out.extend(Requirement::parse(line));
    }
    out
}
