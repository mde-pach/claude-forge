//! A unified diff of two texts, as `forge diff` shows a change (11.23).

use imara_diff::{Algorithm, BasicLineDiffPrinter, Diff, InternedInput, UnifiedDiffConfig};

/// `--- a/<path>`, `+++ b/<path>` and the hunks turning `before` into `after` (`None`: no file).
pub(crate) fn unified(path: &str, before: Option<&str>, after: Option<&str>) -> String {
    let side =
        |text: Option<&str>, prefix: &str| text.map_or_else(|| "/dev/null".to_owned(), |_| format!("{prefix}/{path}"));
    let input = InternedInput::new(before.unwrap_or_default(), after.unwrap_or_default());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let printer = BasicLineDiffPrinter(&input.interner);
    let hunks = diff.unified_diff(&printer, UnifiedDiffConfig::default(), &input);
    format!("--- {}\n+++ {}\n{hunks}", side(before, "a"), side(after, "b"))
}
