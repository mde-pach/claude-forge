//! Snapshots of Forge's outputs, with what changes between runs redacted.
//!
//! Use [`snap!`](crate::snap) and [`snap_json!`](crate::snap_json) with the project:
//!
//! ```ignore
//! let run = p.forge(["diff"]);
//! forge_tests::snap!(p, run.stdout);
//! forge_tests::snap_json!(p, run.json());
//! ```
//!
//! Redactions, in order: the sandbox's paths (`[project]`, `[home]`, `[state]`, `[cache]`, `[sandbox]`), the
//! workspace (`[workspace]`), any other test sandbox (`[sandbox]`), session ids (`[session]`), hex hashes of 16 or
//! more digits (`[hash]`), versions (`[version]`), durations (`[duration]`) and `timings_ms` objects.

use crate::paths;
use crate::project::Project;

/// Filters every snapshot of the project goes through: (regex, replacement), applied in order.
pub fn filters(project: &Project) -> Vec<(String, String)> {
    let literal = |path: &std::path::Path, to: &str| {
        (regex::escape(&path.display().to_string()), to.to_string())
    };
    vec![
        literal(project.root(), "[project]"),
        literal(&project.home(), "[home]"),
        literal(&project.state_root(), "[state]"),
        literal(&project.cache_root(), "[cache]"),
        literal(&paths::shared_cache(), "[cache]"),
        literal(project.sandbox(), "[sandbox]"),
        literal(&paths::workspace_root(), "[workspace]"),
        (
            r"(/private)?/tmp/ft\.[A-Za-z0-9_]+".into(),
            "[sandbox]".into(),
        ),
        (r"test-session-\d+".into(), "[session]".into()),
        (
            r#""timings_ms":\s*\{[^}]*\}"#.into(),
            r#""timings_ms": "[timings]""#.into(),
        ),
        (r"\b[0-9a-f]{16,64}\b".into(), "[hash]".into()),
        (
            r"\b\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?\b".into(),
            "[version]".into(),
        ),
        (r"\b\d+(\.\d+)? ?(ms|s)\b".into(), "[duration]".into()),
    ]
}

/// insta settings with [`filters`], snapshots kept beside the test module without the expression in their header.
pub fn settings(project: &Project) -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    for (from, to) in filters(project) {
        settings.add_filter(&from, to);
    }
    settings
}

/// `insta::assert_snapshot!` under the project's redactions: `snap!(p, text)` or `snap!(p, "name", text)`.
#[macro_export]
macro_rules! snap {
    ($project:expr, $($arg:tt)+) => {
        $project.snapshot_settings().bind(|| { $crate::insta::assert_snapshot!($($arg)+); })
    };
}

/// `insta::assert_json_snapshot!` under the project's redactions: `snap_json!(p, value)`.
#[macro_export]
macro_rules! snap_json {
    ($project:expr, $($arg:tt)+) => {
        $project.snapshot_settings().bind(|| { $crate::insta::assert_json_snapshot!($($arg)+); })
    };
}
