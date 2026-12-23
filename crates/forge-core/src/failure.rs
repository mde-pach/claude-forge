//! Why a process failed, as its own output says (06.73): never one line picked by position.

/// How many lines of standard error (or output) a failure without declared error lines shows.
const TAIL: usize = 5;
/// How many declared error lines a failure shows at most.
const MATCHED: usize = 10;

/// The reason a failed process gives: the lines `declared` matches, in order (the stream its errors are on, then the
/// other); with no declaration or no match, the last lines of the stream its errors are on, or of the other when that
/// one is empty. Lines are kept as written (trailing space trimmed) and joined by ` | `.
pub fn reason(errors_on: &str, other: &str, declared: Option<&dyn Fn(&str) -> bool>) -> String {
    let lines = |t: &str| -> Vec<String> {
        t.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).map(str::to_owned).collect()
    };
    if let Some(is_error) = declared {
        let matched: Vec<String> =
            lines(errors_on).into_iter().chain(lines(other)).filter(|l| is_error(l)).take(MATCHED).collect();
        if !matched.is_empty() {
            return matched.join(" | ");
        }
    }
    let first = lines(errors_on);
    let from = if first.is_empty() { lines(other) } else { first };
    if from.is_empty() {
        return "it printed nothing".to_owned();
    }
    from[from.len().saturating_sub(TAIL)..].join(" | ")
}
