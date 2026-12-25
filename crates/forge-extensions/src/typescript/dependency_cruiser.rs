//! `dependency-cruiser` (pack `typescript/dependency-cruiser`, rule `rules`): the project's own `depcruise`, with its
//! config, on the rule's files; its JSON result read.
//!
//! A violation says which import breaks a rule, not where it is written, nor what the rule is for: its line is looked
//! up in the importing file, its rule's comment among the rules the run used. A cycle or an orphan can come from a
//! change in another file, so each violation is compared with those of the base ([`Attribution::OnlyNew`]).

use std::collections::BTreeMap;

use forge_sdk::SdkError;
use forge_sdk::action::{ActionResponse, Attribution, Candidate, Note, NoteKind, SameAs, Severity};
use forge_sdk::tools::ToolCall;
use serde::Deserialize;

use crate::support::{Answer, Call, ExtError};

/// The tool.
const TOOL: &str = "depcruise";

/// `depcruise --output-type json`.
#[derive(Deserialize)]
struct Report {
    summary: Summary,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    violations: Vec<Violation>,
    #[serde(default)]
    rule_set_used: RuleSet,
}

/// The rules the run used.
#[derive(Default, Deserialize)]
struct RuleSet {
    #[serde(default)]
    forbidden: Vec<Rule>,
    #[serde(default)]
    required: Vec<Rule>,
}

#[derive(Deserialize)]
struct Rule {
    #[serde(default)]
    name: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    comment: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Violation {
    #[serde(rename = "type", default)]
    kind: String,
    from: String,
    #[serde(default)]
    to: String,
    rule: Rule,
    #[serde(default)]
    cycle: Vec<Hop>,
    #[serde(default)]
    via: Vec<Hop>,
    /// The import as written.
    unresolved_to: Option<String>,
}

/// A module a violation goes through: its name alone before 16.
#[derive(Deserialize)]
#[serde(untagged)]
enum Hop {
    Named { name: String },
    Name(String),
}

impl Violation {
    /// The modules it goes through.
    fn through(&self) -> String {
        let hops = if self.cycle.is_empty() { &self.via } else { &self.cycle };
        let names: Vec<&str> = hops.iter().map(|(Hop::Named { name } | Hop::Name(name))| name.as_str()).collect();
        names.join(" -> ")
    }

    /// What it imports; `None` when it is about its own module.
    fn target(&self) -> Option<&str> {
        Some(self.to.as_str()).filter(|to| !to.is_empty() && *to != self.from)
    }

    /// What the agent reads; `why`: its rule's comment.
    fn message(&self, why: Option<&&str>) -> String {
        let why = why.map(|c| format!(" ({c})")).unwrap_or_default();
        let rule = format!("the project's dependency-cruiser rule `{}`{why}", self.rule.name);
        let said = match (self.kind.as_str(), self.target()) {
            ("cycle", _) => {
                format!(
                    "is in an import cycle ({} -> {}), which {rule} forbids: break the cycle",
                    self.from,
                    self.through()
                )
            }
            ("" | "dependency", Some(to)) => {
                format!("imports {to}, which {rule} forbids: import what the rule allows instead")
            }
            (_, Some(to)) => format!("-> {to} breaks {rule}: change the code so it holds"),
            (_, None) => format!("breaks {rule}: change the code so it holds"),
        };
        format!("{said}. The rules are the project's: change them only if the user asks.")
    }

    /// The first line of `text`, its module, that quotes the import; 0 when none does.
    fn line(&self, text: &str) -> u32 {
        let quotes = |line: &str| {
            let import = self.unresolved_to.as_deref().unwrap_or_default();
            !import.is_empty() && ['"', '\'', '`'].iter().any(|q| line.contains(&format!("{q}{import}{q}")))
        };
        text.lines().position(quotes).map_or(0, forge_core::lines::number)
    }
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let nothing = || ActionResponse::ran(Vec::new(), Attribution::OnlyNew);
    let files = call.files().iter().filter(|f| MODULES.iter().any(|ext| f.ends_with(ext)));
    let files: Vec<&String> = files.collect();
    if files.is_empty() {
        return Ok(nothing());
    }
    let out = call.pass_tool(&ToolCall::new(TOOL, "cruise").files(files))?;
    let could_not = |why: &str| -> ExtError {
        let why = format!("not checked: dependency-cruiser could not run ({why})");
        SdkError::ToolUnavailable(Note::new(NoteKind::ForgeFailure, why)).into()
    };
    // its status is 0 whatever the violations
    if !out.exited_with(&[0]) {
        return Err(could_not(out.failure()));
    }
    let report: Report = serde_json::from_str(&out.stdout).map_err(|e| could_not(&format!("its report: {e}")))?;
    let RuleSet { forbidden, required } = &report.summary.rule_set_used;
    let comments: BTreeMap<&str, &str> = (forbidden.iter().chain(required))
        .map(|r| (r.name.as_str(), r.comment.trim().trim_end_matches('.')))
        .filter(|(_, comment)| !comment.is_empty())
        .collect();
    let mut found = Vec::new();
    for v in &report.summary.violations {
        let severity = match v.rule.severity.as_str() {
            "error" => call.severity(),
            "warn" => Severity::Advice,
            _ => continue,
        };
        let line = v.line(&call.read(&v.from)?.unwrap_or_default());
        let key = [&v.rule.name, &v.kind, v.target().unwrap_or_default(), &v.through()].join("\t");
        let same = Some(SameAs { key, about: Vec::new() });
        let message = v.message(comments.get(v.rule.name.as_str()));
        found.push(Candidate { same, severity, ..call.at_line(&v.from, line, message) });
    }
    Ok(ActionResponse::ran(found, Attribution::OnlyNew))
}

/// The extensions of the files dependency-cruiser reads imports of.
const MODULES: [&str; 10] = [".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx", ".vue", ".svelte"];
