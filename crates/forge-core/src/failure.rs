//! Why a process failed, as its own output says (06.73): never one line picked by position.

/// How many lines of each stream a failure without declared error lines shows.
const TAIL: usize = 5;
/// How many declared error lines a failure shows at most.
const MATCHED: usize = 10;

/// The reason a failed process gives: the lines `declared` matches, in order (the stream its errors are on, then the
/// other); with no declaration or no match, the last lines of the one, then of the other. Lines are kept as written (trailing space trimmed) and joined by ` | `.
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
    let last = |t: &str| {
        let all = lines(t);
        all[all.len().saturating_sub(TAIL)..].to_vec()
    };
    match [last(errors_on), last(other)].concat() {
        said if said.is_empty() => "it printed nothing".to_owned(),
        said => said.join(" | "),
    }
}
