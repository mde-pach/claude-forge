//! The errors a change added: a file's diagnostics now, less those its base copy already had.

use std::collections::HashMap;

use forge_sdk::types::{DiagSeverity, Diagnostic, FileDiagnostics};

/// A diagnostic without its location: code moved within the file keeps its diagnostics.
fn key(d: &Diagnostic) -> (DiagSeverity, Option<&str>, &str) {
    (d.severity, d.code.as_deref(), d.message.as_str())
}

/// The errors of `file.now` its base did not have: one counts only as many times as the file now has more of
/// it than its base.
pub fn added(file: &FileDiagnostics) -> Vec<Diagnostic> {
    let counts = |d: &&Diagnostic| d.severity == DiagSeverity::Error;
    let mut left: HashMap<_, usize> = HashMap::new();
    for d in file.base.iter().filter(counts) {
        *left.entry(key(d)).or_default() += 1;
    }
    file.now
        .iter()
        .filter(counts)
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
