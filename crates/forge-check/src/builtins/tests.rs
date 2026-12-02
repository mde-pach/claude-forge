//! Test integrity (§10.5) and the tests related to a change.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use forge_core::NoteKind;

use super::{Invocation, Registry};
use crate::astgrep::{AstMatch, compile_yaml, file_language, scan_configs};

pub(super) fn register(r: &mut Registry) {
    r.register_raw("test_edits", test_edits);
    r.register_raw("related_py_tests", related_py_tests);
}

/// A pack's data file of ast-grep rules that cut its language's test files into blocks: ids
/// `forge-test` (a test), `forge-test-scope` (what groups tests: a class, a `describe` call) and
/// `forge-test-support` (test support code: fixtures, helpers, mocks), each naming a block by
/// what it captures as `$NAME`.
pub const TEST_BLOCKS_FILE: &str = "test-blocks.yaml";

/// The built-in packs' test blocks (`test-blocks.yaml`: pytest's, Vitest's and Playwright's).
static BLOCKS: LazyLock<Vec<RuleConfig<SupportLang>>> = LazyLock::new(|| {
    forge_packs::builtin_data_files(TEST_BLOCKS_FILE)
        .into_iter()
        .flat_map(|(file, text)| {
            compile_yaml(&String::from_utf8_lossy(text))
                .unwrap_or_else(|e| panic!("packs/{file}: the test block rules compile: {e}"))
        })
        .collect()
});

/// A test or a piece of test support code, keyed by file and key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub key: String,
    /// Its whole text without whitespace, semicolons and trailing commas, `'` read as `"`.
    pub print: String,
}

fn fingerprint(text: &str) -> String {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    t.replace(';', "")
        .replace('\'', "\"")
        .replace(",)", ")")
        .replace(",]", "]")
        .replace(",}", "}")
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && (s.starts_with(['"', '\'', '`'])) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// The tests and test support code of one file (`forge_test_blocks`).
pub fn blocks(path: &str, source: &str) -> Vec<Block> {
    let Some(lang) = file_language(path) else {
        return Vec::new();
    };
    let rules: Vec<&RuleConfig<SupportLang>> =
        BLOCKS.iter().filter(|r| r.language == lang).collect();
    if rules.is_empty() {
        return Vec::new();
    }
    let ms: Vec<AstMatch> = scan_configs(&rules, lang, path, source);
    // a block's name is what its rule captured as `$NAME`
    let name_of = |m: &AstMatch| -> Option<String> { m.vars.get("NAME").map(|(n, _)| unquote(n)) };
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    let mut numbered = |key: String| -> String {
        let n = seen.entry(key.clone()).or_default();
        *n += 1;
        if *n > 1 { format!("{key} #{n}") } else { key }
    };
    for m in ms.iter().filter(|m| m.rule == "forge-test-support") {
        let name = name_of(m).unwrap_or_else(|| m.text.chars().take(40).collect());
        let key = numbered(format!("support:{name}"));
        out.push(Block {
            key,
            print: fingerprint(&m.text),
        });
    }
    let scopes: Vec<&AstMatch> = ms.iter().filter(|m| m.rule == "forge-test-scope").collect();
    for m in ms.iter().filter(|m| m.rule == "forge-test") {
        let mut around: Vec<&&AstMatch> = scopes
            .iter()
            .filter(|s| s.byte_start <= m.byte_start && m.byte_end <= s.byte_end)
            .collect();
        around.sort_by_key(|s| s.byte_start);
        let mut key = String::new();
        for s in around {
            key.push_str(&name_of(s).unwrap_or_default());
            key.push_str(" > ");
        }
        key.push_str(&name_of(m).unwrap_or_default());
        let key = numbered(key);
        out.push(Block {
            key,
            print: fingerprint(&m.text),
        });
    }
    out
}

fn read(p: &Path) -> Option<String> {
    std::fs::read(p)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// `forge_test_edits`: Stop only. Each test of the check's files that existed at the start of
/// the turn must keep its text (formatting aside) and still be present, unless an Edit or Write
/// changing it was approved during the turn (`<snapshot>/tests-approved`: `<path><TAB><key>`
/// lines). Test support code changed or removed is advice, reported once per turn.
fn test_edits(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    if !inv.turn() {
        return 0;
    }
    let snap = inv.snapshot.clone().unwrap_or_default();
    let approved: BTreeSet<String> = read(&snap.join("tests-approved"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let mut tests = Vec::new();
    let mut support = Vec::new();
    for f in &inv.files {
        let Some(base) = inv.base_copy(f) else {
            continue;
        };
        let then = blocks(f, &read(&base).unwrap_or_default());
        let now = blocks(f, &read(&inv.root().join(f)).unwrap_or_default());
        let now_map: BTreeMap<&str, &str> = now
            .iter()
            .map(|b| (b.key.as_str(), b.print.as_str()))
            .collect();
        for b in &then {
            let how = match now_map.get(b.key.as_str()) {
                None => "removed",
                Some(p) if *p != b.print => "changed",
                _ => continue,
            };
            if let Some(name) = b.key.strip_prefix("support:") {
                support.push(format!("{f}: test support `{name}` was {how}"));
            } else if !approved.contains(&format!("{f}\t{}", b.key)) {
                tests.push(format!("{f}: test \"{}\" was {how}", b.key));
            }
        }
    }
    tests.sort();
    support.sort();
    let mut rc = 0;
    if !tests.is_empty() {
        for t in &tests {
            let _ = writeln!(out, "{t}");
        }
        let _ = writeln!(
            out,
            "These tests existed before this turn and were changed without approval. Restore them. If the task requires the change (it changes the behaviour they assert), make it with Edit or Write, which asks for approval."
        );
        rc = 1;
    }
    if !support.is_empty() {
        let seen_file = snap.join("reported");
        let seen = read(&seen_file).unwrap_or_default();
        let rule = inv.rule();
        let new: Vec<&String> = support
            .iter()
            .filter(|l| !seen.lines().any(|s| *s == format!("{rule}\t{l}")))
            .collect();
        if !new.is_empty() {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&seen_file)
            {
                for l in &new {
                    let _ = writeln!(f, "{rule}\t{l}");
                }
            }
            for l in &new {
                let _ = writeln!(out, "{l}");
            }
            let _ = writeln!(
                out,
                "Test doubles, fixtures and helpers encode the interface the code's callers rely on. Keep that interface in production (e.g. a property alias for a moved attribute) unless the task removes it; if it does, carry on: this is reported once."
            );
            if rc == 0 {
                inv.mark_advised();
            }
            rc = 1;
        }
    }
    if tests.is_empty()
        && support.is_empty()
        && inv.files.iter().any(|f| file_language(f).is_none())
    {
        inv.note(
            NoteKind::NotEnforced,
            "test files of a language ast-grep does not parse are not compared",
        );
    }
    rc
}

/// `forge_related_py_tests <files>`: the changed test files, and `tests/**/test_<module>.py` for
/// each changed module; at Stop also the test files edited during the turn
/// (`<snapshot>/touched`), even when the edit was reverted. Sorted, one per line.
fn related_py_tests(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    let root = inv.cwd.clone();
    let is_test =
        |b: &str| (b.starts_with("test_") || b.ends_with("_test.py")) && b.ends_with(".py");
    let mut found = BTreeSet::new();
    if inv.turn()
        && let Some(t) = inv.snapshot.as_ref().and_then(|s| read(&s.join("touched")))
    {
        for f in t.lines() {
            let base = f.rsplit('/').next().unwrap_or(f);
            if is_test(base) && root.join(f).is_file() {
                found.insert(f.to_string());
            }
        }
    }
    fn walk(dir: &Path, rel: &str, want: &str, out: &mut BTreeSet<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let r = format!("{rel}/{name}");
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), &r, want, out);
            } else if name == want {
                out.insert(r);
            }
        }
    }
    for f in &inv.args {
        if !f.ends_with(".py") {
            continue;
        }
        let base = f.rsplit('/').next().unwrap_or(f);
        if is_test(base) {
            if root.join(f).is_file() {
                found.insert(f.clone());
            }
        } else if base != "__init__.py" && base != "conftest.py" && root.join("tests").is_dir() {
            walk(
                &root.join("tests"),
                "tests",
                &format!("test_{base}"),
                &mut found,
            );
        }
    }
    for f in found {
        let _ = writeln!(out, "{f}");
    }
    0
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn python_and_vitest_blocks() {
        let py = "import pytest\n\nclass TestA:\n    def test_x(self):\n        assert f(1) == 2\n\n@pytest.fixture\ndef db():\n    return 1\n\ndef test_y():\n    assert True\n";
        let b = blocks("tests/test_a.py", py);
        let keys: Vec<&str> = b.iter().map(|b| b.key.as_str()).collect();
        assert!(keys.contains(&"TestA > test_x"), "{keys:?}");
        assert!(keys.contains(&"test_y"));
        assert!(keys.contains(&"support:db"), "{keys:?}");
        let py = "import pytest\n\n@pytest.mark.slow\ndef test_z():\n    pass\n\nclass Factory:\n    pass\n\ndef helper():\n    return 1\n";
        let keys: Vec<String> = blocks("tests/test_b.py", py)
            .into_iter()
            .map(|b| b.key)
            .collect();
        assert_eq!(keys, ["support:Factory", "support:helper", "test_z"]);
        // support code is named by its declaration (its first variable), a mock by its module
        let ts = "import { vi } from \"vitest\";\nvi.mock(\"./db\", () => ({ q: vi.fn() }));\nexport const make = () => 1, other = 2;\nconst { a, b } = setup();\n";
        let keys: Vec<String> = blocks("a.test.ts", ts).into_iter().map(|b| b.key).collect();
        assert_eq!(
            keys,
            [
                "support:./db",
                "support:make",
                "support:const { a, b } = setup();"
            ]
        );
        let ts = "describe('math', () => {\n  it('adds', () => { expect(1 + 1).toBe(2); });\n  it('adds', () => {});\n});\n";
        let b = blocks("a.test.ts", ts);
        let keys: Vec<&str> = b.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(keys, ["math > adds", "math > adds #2"]);
        // formatting is not a change
        let ts2 = "describe(\"math\", () => {\n  it(\"adds\", () => {\n    expect(1 + 1).toBe(2)\n  })\n  it('adds', () => {});\n});\n";
        assert_eq!(
            blocks("a.test.ts", ts2)[0].print,
            blocks("a.test.ts", ts)[0].print
        );
    }
}
