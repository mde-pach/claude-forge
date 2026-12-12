//! Why a process failed, as its own output says (06.73): never one line picked by position.

/// How many lines of standard error (or output) a failure without declared error lines shows.
const TAIL: usize = 5;
/// How many declared error lines a failure shows at most.
const MATCHED: usize = 10;

/// The reason a failed process gives: the lines `declared` matches, in order (standard output, then standard error);
/// with no declaration or no match, the last lines of its standard error, or of its standard output when standard
/// error is empty. Lines are kept as written (trailing space trimmed) and joined by ` | `.
pub fn reason(stdout: &str, stderr: &str, declared: Option<&dyn Fn(&str) -> bool>) -> String {
    let lines = |t: &str| -> Vec<String> {
        t.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).map(str::to_owned).collect()
    };
    if let Some(is_error) = declared {
        let matched: Vec<String> =
            lines(stdout).into_iter().chain(lines(stderr)).filter(|l| is_error(l)).take(MATCHED).collect();
        if !matched.is_empty() {
            return matched.join(" | ");
        }
    }
    let err = lines(stderr);
    let from = if err.is_empty() { lines(stdout) } else { err };
    if from.is_empty() {
        return "it printed nothing".to_owned();
    }
    from[from.len().saturating_sub(TAIL)..].join(" | ")
}

#[cfg(test)]
mod tests {
    use super::reason;

    #[test]
    fn declared_lines_win_wherever_they_are() {
        let is_error = |l: &str| l.starts_with("error:");
        assert_eq!(reason("[]\n", "note\nerror: no such path\n", Some(&is_error)), "error: no such path");
    }

    #[test]
    fn otherwise_the_tail_of_standard_error_then_of_standard_output() {
        assert_eq!(reason("[]\n", "a\nb\n", None), "a | b");
        assert_eq!(reason("1\n2\n3\n4\n5\n6\n", "", None), "2 | 3 | 4 | 5 | 6");
        assert_eq!(reason("", "  \n", None), "it printed nothing");
    }
}
