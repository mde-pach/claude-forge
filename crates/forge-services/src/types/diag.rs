//! The diagnostics a change added: a file's diagnostics now, less those its base copy already had.

use std::collections::HashMap;

use forge_sdk::types::{DiagSeverity, Diagnostic, FileDiagnostics};

/// Whether `d` counts: errors always, warnings when `warnings`.
fn counts(d: &Diagnostic, warnings: bool) -> bool {
    match d.severity {
        DiagSeverity::Error => true,
        DiagSeverity::Warning => warnings,
        DiagSeverity::Info => false,
    }
}

/// A diagnostic without its location: code moved within the file keeps its diagnostics.
fn key(d: &Diagnostic) -> (DiagSeverity, Option<&str>, &str) {
    (d.severity, d.code.as_deref(), d.message.as_str())
}

/// The diagnostics of `file.now` its base did not have: one counts only as many times as the file now has more of
/// it than its base.
pub fn added(file: &FileDiagnostics, warnings: bool) -> Vec<Diagnostic> {
    let mut left: HashMap<_, usize> = HashMap::new();
    for d in file.base.iter().filter(|d| counts(d, warnings)) {
        *left.entry(key(d)).or_default() += 1;
    }
    file.now
        .iter()
        .filter(|d| counts(d, warnings))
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
