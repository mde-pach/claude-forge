//! The diagnostics a change added: a file's diagnostics now, less those its base copy already had.

use std::collections::HashMap;

use forge_sdk::types::{DiagSeverity, Diagnostic, FileDiagnostics};

/// Which diagnostics count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weigh {
    /// Errors only.
    Errors,
    /// Errors and warnings.
    ErrorsAndWarnings,
}

impl Weigh {
    /// The weighing a request's `warnings` field asks for.
    pub fn of_request(warnings: bool) -> Weigh {
        if warnings { Weigh::ErrorsAndWarnings } else { Weigh::Errors }
    }

    fn counts(self, d: &Diagnostic) -> bool {
        match (self, d.severity) {
            (_, DiagSeverity::Error) | (Weigh::ErrorsAndWarnings, DiagSeverity::Warning) => true,
            (Weigh::Errors, DiagSeverity::Warning) | (_, DiagSeverity::Info) => false,
        }
    }
}

/// A diagnostic without its location: code moved within the file keeps its diagnostics.
fn key(d: &Diagnostic) -> (DiagSeverityKey, Option<&str>, &str) {
    (DiagSeverityKey::of(d.severity), d.code.as_deref(), d.message.as_str())
}

#[derive(PartialEq, Eq, Hash)]
enum DiagSeverityKey {
    Error,
    Warning,
    Info,
}

impl DiagSeverityKey {
    fn of(s: DiagSeverity) -> DiagSeverityKey {
        match s {
            DiagSeverity::Error => DiagSeverityKey::Error,
            DiagSeverity::Warning => DiagSeverityKey::Warning,
            DiagSeverity::Info => DiagSeverityKey::Info,
        }
    }
}

/// The diagnostics of `file.now` its base did not have: one counts only as many times as the file now has more of
/// it than its base.
pub fn added(file: &FileDiagnostics, weigh: Weigh) -> Vec<Diagnostic> {
    let mut left: HashMap<_, usize> = HashMap::new();
    for d in file.base.iter().filter(|d| weigh.counts(d)) {
        *left.entry(key(d)).or_default() += 1;
    }
    file.now
        .iter()
        .filter(|d| weigh.counts(d))
        .filter(|d| match left.get_mut(&key(d)) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .cloned()
        .collect()
}
