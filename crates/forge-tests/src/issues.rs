//! The load issues of a test's packs (02.51–02.61) and what a test asserts of them, however the packs are loaded: by
//! `forge pack validate --json` ([`crate::Project`]), or in the test's process (`forge_test_packs::Load`).

use serde_json::Value;

/// Something whose packs load or are refused.
pub trait LoadIssues {
    /// The load issues, of which there must be one, as `forge pack validate --json` prints them (02.61).
    #[track_caller]
    fn load_errors(&self) -> Vec<Value>;

    /// Asserts the packs load.
    #[track_caller]
    fn assert_loads(&self) -> &Self;

    /// Asserts a load issue in a file whose path ends with `file`, whose message contains `message`.
    #[track_caller]
    fn assert_refused(&self, file: &str, message: &str) -> &Self {
        let in_file = |i: &Value| i["file"].as_str().is_some_and(|f| f.ends_with(file)) && says(i, message);
        issue(self.load_errors(), in_file, || format!("in {file} saying {message:?}"));
        self
    }

    /// Asserts a load issue in a file whose path contains `file`, at a JSON pointer starting with `pointer` (02.52,
    /// 02.61); returns it.
    #[track_caller]
    fn assert_refused_at(&self, file: &str, pointer: &str) -> Value {
        let starts = |i: &Value| i["pointer"].as_str().is_some_and(|p| p.starts_with(pointer));
        let at = |i: &Value| i["file"].as_str().is_some_and(|f| f.contains(file)) && starts(i);
        issue(self.load_errors(), at, || format!("in {file} at {pointer}"))
    }

    /// Asserts a load issue whose message contains `text`; returns it.
    #[track_caller]
    fn assert_refused_saying(&self, text: &str) -> Value {
        issue(self.load_errors(), |i| says(i, text), || format!("saying {text:?}"))
    }
}

fn says(issue: &Value, text: &str) -> bool {
    issue["message"].as_str().is_some_and(|m| m.contains(text))
}

/// The issue among `issues` that `is` holds for; `which` describes it.
#[track_caller]
fn issue(issues: Vec<Value>, is: impl Fn(&Value) -> bool, which: impl Fn() -> String) -> Value {
    let found = issues.iter().find(|i| is(i)).cloned();
    found.unwrap_or_else(|| panic!("no load issue {}: {issues:#?}", which()))
}
