//! `test-edits` (04.72) and the test blocks it compares (03.63): tests in files of roles marked `tests` that existed
//! when the turn opened keep their text, formatting aside, unless the session approved their edit (09.51); changed
//! test support code is advice. [`TestBlocks::edits`] is also what the hooks' test-edit ask reads (09.50).

use std::collections::{BTreeMap, BTreeSet};

use ast_grep_config::RuleConfig;
use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::SupportLang;
use forge_packs::Catalog;
use forge_packs::model::support::RoleMarker;
use forge_sdk::action::{ActionRequest, ActionResponse, Area, Attribution, Note, NoteKind, Severity, Trigger};
use serde_json::{Map, Value};

use super::{Engine, Moments, at_file, failed, nowhere};
use crate::exec::astgrep::{compile, grammar};

/// The `test-blocks` engine data's name (03.56).
const TEST_BLOCKS: &str = "test-blocks";

/// The ids of a `test-blocks` rule (03 Formats).
const TEST: &str = "forge-test";
const SCOPE: &str = "forge-test-scope";
const SUPPORT: &str = "forge-test-support";

/// The metavariable naming a block.
const NAME: &str = "NAME";

/// The test edits the session approved this turn (09.51): by repository-relative path, the tests' keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovedTests(BTreeSet<(String, String)>);

impl ApprovedTests {
    /// None approved.
    pub fn new() -> ApprovedTests {
        ApprovedTests::default()
    }

    /// Approves the edit of the test `key` of `path` (repository-relative).
    pub fn approve(&mut self, path: &str, key: &str) {
        self.0.insert((path.to_owned(), key.to_owned()));
    }

    /// Whether the edit of the test `key` of `path` was approved.
    pub fn holds(&self, path: &str, key: &str) -> bool {
        self.0.contains(&(path.to_owned(), key.to_owned()))
    }
}

/// What became of a test or support block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TestEditKind {
    /// Its text changed beyond formatting.
    Changed,
    /// It is gone.
    Removed,
}

impl TestEditKind {
    fn as_str(self) -> &'static str {
        match self {
            TestEditKind::Changed => "changed",
            TestEditKind::Removed => "removed",
        }
    }
}

/// One edited block of a test file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TestEdit {
    /// The block's key: a test's scopes and name (`TestCart > test_empty`, numbered when repeated), or the support
    /// code's name.
    pub key: String,
    /// Whether it is test support code (fakes, fixtures, helpers) rather than a test.
    pub support: bool,
    /// What became of it.
    pub kind: TestEditKind,
}

/// A block of a test file: its key and its text without formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    key: String,
    support: bool,
    print: String,
}

/// The test blocks of each language that has some (the `test-blocks` data, compiled for the languages' grammars).
pub struct TestBlocks<'a> {
    catalog: &'a Catalog,
    rules: BTreeMap<String, (SupportLang, Vec<RuleConfig<SupportLang>>)>,
}

impl std::fmt::Debug for TestBlocks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestBlocks").field("languages", &self.rules.keys().collect::<Vec<_>>()).finish()
    }
}

/// A block's text without whitespace, semicolons and trailing commas, `'` read as `"`: formatting is no change.
fn fingerprint(text: &str) -> String {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    t.replace(';', "").replace('\'', "\"").replace(",)", ")").replace(",]", "]").replace(",}", "}")
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with(['"', '\'', '`']) { s[1..s.len() - 1].to_owned() } else { s.to_owned() }
}

/// One match of a block rule.
struct Hit {
    rule: String,
    start: usize,
    end: usize,
    text: String,
    name: Option<String>,
}

impl<'a> TestBlocks<'a> {
    /// The blocks the `test-blocks` data `entries` (language → rule objects) give, for the catalog's languages;
    /// `Err`: a rule that does not compile.
    pub fn new(
        catalog: &'a Catalog,
        entries: &BTreeMap<String, Vec<Map<String, Value>>>,
    ) -> Result<TestBlocks<'a>, String> {
        let mut rules = BTreeMap::new();
        for (language, objects) in entries {
            let Some(lang) = catalog
                .ecosystems()
                .languages
                .iter()
                .find(|(id, _)| id.as_str() == language)
                .and_then(|(_, l)| l.grammar.as_deref())
                .and_then(grammar)
            else {
                continue;
            };
            let mut compiled = Vec::new();
            for o in objects {
                let id = o.get("id").and_then(Value::as_str).unwrap_or_default();
                let mut object = o.clone();
                object.remove("id");
                compiled.push(compile(id, lang, &object).map_err(|e| format!("{TEST_BLOCKS}.{language}: {id}: {e}"))?);
            }
            rules.insert(language.clone(), (lang, compiled));
        }
        Ok(TestBlocks { catalog, rules })
    }

    /// The blocks of the catalog's `test-blocks` data.
    pub fn of_catalog(catalog: &'a Catalog) -> Result<TestBlocks<'a>, String> {
        let entries = catalog
            .all_data()
            .find(|d| d.name.as_str() == TEST_BLOCKS)
            .map(|d| {
                d.entries
                    .iter()
                    .map(|(k, v)| (k.clone(), serde_json::from_value(v.clone()).unwrap_or_default()))
                    .collect()
            })
            .unwrap_or_default();
        TestBlocks::new(catalog, &entries)
    }

    /// The rules of the first language whose files take `path`'s name and that has test blocks.
    fn language(&self, path: &str) -> Option<&(SupportLang, Vec<RuleConfig<SupportLang>>)> {
        let name = path.rsplit('/').next().unwrap_or(path);
        self.catalog
            .ecosystems()
            .languages
            .iter()
            .filter(|(_, l)| l.files.is_match(name))
            .find_map(|(id, _)| self.rules.get(id.as_str()))
    }

    /// Whether `path` is of a language with test blocks.
    pub fn knows(&self, path: &str) -> bool {
        self.language(path).is_some()
    }

    fn blocks(&self, path: &str, source: &str) -> Vec<Block> {
        let Some((lang, rules)) = self.language(path) else {
            return Vec::new();
        };
        let root = lang.ast_grep(source);
        let mut hits = Vec::new();
        for r in rules {
            for m in root.root().find_all(&r.matcher) {
                let range = m.range();
                hits.push(Hit {
                    rule: r.id.clone(),
                    start: range.start,
                    end: range.end,
                    text: m.text().into_owned(),
                    name: m.get_env().get_match(NAME).map(|n| unquote(&n.text())),
                });
            }
        }
        hits.sort_by_key(|h| (h.start, h.end));
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut numbered = |key: String| {
            let n = seen.entry(key.clone()).or_default();
            *n += 1;
            if *n > 1 { format!("{key} #{n}") } else { key }
        };
        let mut out = Vec::new();
        let mut supported: BTreeSet<(usize, usize)> = BTreeSet::new();
        for h in hits.iter().filter(|h| h.rule == SUPPORT) {
            if !supported.insert((h.start, h.end)) {
                continue;
            }
            let name = h.name.clone().unwrap_or_else(|| h.text.chars().take(40).collect());
            out.push(Block { key: numbered(name), support: true, print: fingerprint(&h.text) });
        }
        let scopes: Vec<&Hit> = hits.iter().filter(|h| h.rule == SCOPE).collect();
        let mut tested: BTreeSet<(usize, usize)> = BTreeSet::new();
        for h in hits.iter().filter(|h| h.rule == TEST) {
            if !tested.insert((h.start, h.end)) {
                continue;
            }
            let mut key = String::new();
            for s in
                scopes.iter().filter(|s| s.start <= h.start && h.end <= s.end && (s.start, s.end) != (h.start, h.end))
            {
                key.push_str(s.name.as_deref().unwrap_or_default());
                key.push_str(" > ");
            }
            key.push_str(h.name.as_deref().unwrap_or_default());
            out.push(Block { key: numbered(key), support: false, print: fingerprint(&h.text) });
        }
        out
    }

    /// The blocks of `before` (the file `path` when the turn opened) that `now` (its text now; `None`: deleted)
    /// changes or removes; new blocks are no edit.
    pub fn edits(&self, path: &str, before: &str, now: Option<&str>) -> Vec<TestEdit> {
        let now: Vec<Block> = now.map(|t| self.blocks(path, t)).unwrap_or_default();
        let mut out: Vec<TestEdit> = self
            .blocks(path, before)
            .into_iter()
            .filter_map(|b| {
                let kind = match now.iter().find(|n| n.key == b.key && n.support == b.support) {
                    None => TestEditKind::Removed,
                    Some(n) if n.print != b.print => TestEditKind::Changed,
                    Some(_) => return None,
                };
                Some(TestEdit { key: b.key, support: b.support, kind })
            })
            .collect();
        out.sort();
        out
    }
}

/// Whether this run judges test edits: runs of the agent's turn in the repository, whose base is the turn's start
/// (after an edit, the ask said it first, 09.50).
fn judges(trigger: Trigger) -> bool {
    matches!(trigger, Trigger::AfterEdit { area: Area::Repo } | Trigger::TurnEnd)
}

/// `test-edits` (04.72).
pub(super) fn test_edits(engine: &Engine<'_>, request: &ActionRequest) -> ActionResponse {
    let m = Moments::of(request);
    let Some(change) = m.change() else {
        return ActionResponse::ran(Vec::new(), Attribution::SelfAttributed);
    };
    if !judges(request.trigger) {
        return ActionResponse::ran(Vec::new(), Attribution::SelfAttributed);
    }
    let entries: BTreeMap<String, Vec<Map<String, Value>>> = match request.data.get(TEST_BLOCKS) {
        Ok(e) => e,
        Err(e) => return failed(format!("{}: test-edits: {e}", request.rule.id)),
    };
    let blocks = match TestBlocks::new(engine.catalog, &entries) {
        Ok(b) => b,
        Err(e) => return failed(format!("{}: test-edits: {e}", request.rule.id)),
    };
    let tests_roles: Vec<&forge_packs::model::support::Role> =
        engine.catalog.roles().filter(|r| r.markers.contains(&RoleMarker::Tests)).collect();
    let in_tests_role = |path: &str| {
        tests_roles.iter().any(|r| {
            request.roles.get(r.name.as_str()).is_some_and(|fs| fs.iter().any(|f| f == path)) || r.files.is_match(path)
        })
    };
    let repo_path = |p: &str| {
        if request.unit.is_empty() { p.to_owned() } else { format!("{}/{p}", request.unit) }
    };
    let severity = request.rule.severity;
    let mut tests = Vec::new();
    let mut support = Vec::new();
    let mut unparsed = false;
    for f in change.changed.iter().filter(|f| in_tests_role(f)) {
        let Some(before) = m.base(f) else { continue };
        if !blocks.knows(f) {
            unparsed = true;
            continue;
        }
        let now = m.now(f);
        for e in blocks.edits(f, &before, now.as_deref()) {
            let how = e.kind.as_str();
            if e.support {
                support.push(at_file(f, format!("test support `{}` was {how}", e.key), Severity::Advice));
            } else if !engine.approved.holds(&repo_path(f), &e.key) {
                tests.push(at_file(f, format!("test \"{}\" was {how}", e.key), severity));
            }
        }
    }
    let mut candidates = Vec::new();
    if !tests.is_empty() {
        candidates.extend(tests);
        candidates.push(nowhere(
            "These tests existed before this turn and were changed without approval. Restore them. If the task requires the change (it changes the behaviour they assert), make it with Edit or Write, which asks for approval.".to_owned(),
            severity,
        ));
    }
    if !support.is_empty() {
        candidates.extend(support);
        candidates.push(nowhere(
            "Test doubles, fixtures and helpers encode the interface the code's callers rely on. Keep that interface in production (e.g. a property alias for a moved attribute) unless the task removes it; if it does, carry on: this is reported once.".to_owned(),
            Severity::Advice,
        ));
    }
    let response = ActionResponse::ran(candidates, Attribution::SelfAttributed);
    if unparsed {
        response.with_note(Note {
            kind: NoteKind::NotEnforced,
            text: "test files of a language with no test blocks are not compared".to_owned(),
        })
    } else {
        response
    }
}
