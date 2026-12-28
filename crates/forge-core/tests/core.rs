//! The pure cores of forge-core, case by case: `{name}` templates, key paths, globs, versions, the format readers
//! and editors (JSON(C), TOML, YAML, INI) and the line diff. The behaviour suite (crates/forge-tests) checks each
//! through the binary once; these tables check the reading itself.

#![expect(clippy::disallowed_methods, reason = "these tables check the parsers themselves")]

use std::borrow::Cow;

use forge_core::archive::{ArchiveError, extract, is_read};
use forge_core::fs::is_same_place;
use forge_core::glob::{Dialect, Filling, Glob, GlobTemplate, Globs, literal_path};
use forge_core::ini::{self, Ini, IniError};
use forge_core::json_edit::JsonDoc;
use forge_core::keypath::{self, KeyPath, Segments};
use forge_core::lines::Traced;
use forge_core::pattern::{self, Pattern, Replacement};
use forge_core::shell::expand_braces;
use forge_core::template::{Hole, Template, one_of};
use forge_core::version::{DepVersion, PinError, Version, VersionRange, lock_pin};
use forge_core::{duration, failure, file_uri, jsonc, lines, properties, toml_doc, xml, yaml, yaml_edit};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::{Value, json};

fn keys(path: &str) -> Segments {
    Segments::parse(path).expect("a key path")
}

// ----- templates -----

/// A place that takes `{dir}` and `{name}`, and whose own braces are a shell's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "lowercase")]
enum Word {
    Dir,
    Name,
}

impl Hole for Word {
    fn parse(name: &str) -> Result<Word, String> {
        one_of(name)
    }

    fn is_text(before: &str, _: &str) -> bool {
        before.ends_with('$')
    }
}

#[rstest]
#[case::filled("{dir}/{name}", "a/{dir}")]
#[case::own_syntax("${dir} {name}", "${dir} {dir}")]
#[case::go_action("{{dir}} {dir}", "{{dir}} a")]
#[case::other_braces("{} {a b} {dir}", "{} {a b} a")]
fn template_fills_in_one_pass(#[case] text: &str, #[case] want: &str) {
    let t: Template<Word> = Template::parse(text).expect("a template");
    let got = t.fill(|w| Cow::Borrowed(if *w == Word::Dir { "a" } else { "{dir}" }));
    assert_eq!((got.as_str(), t.to_string().as_str()), (want, text));
}

#[test]
fn template_an_unknown_placeholder_is_refused() {
    let e = Template::<Word>::parse("{dir}/{nme}").expect_err("no {nme}");
    assert_eq!(e.to_string(), "{nme} is no placeholder here: only {dir}, {name} can stand here");
}

#[test]
fn template_fill_lines_repeats_the_lines_holding_a_placeholder() {
    let t: Template<Word> = Template::parse("head\n- {name}\ntail").expect("a template");
    assert_eq!(t.fill_lines(&["x", "y"], |_, v| Some(Cow::Borrowed(*v?))), "head\n- x\n- y\ntail");
    // a line all of whose placeholders have a value without an item is given once; an item without one gives no line
    let t: Template<Word> = Template::parse("in {dir}\n{name} in {dir}\n").expect("a template");
    let value = |w: &Word, v: Option<&&'static str>| match w {
        Word::Dir => Some(Cow::Borrowed("d")),
        Word::Name => v.copied().filter(|v| *v != "y").map(Cow::Borrowed),
    };
    assert_eq!(t.fill_lines(&["x", "y"], value), "in d\nx in d\n");
}

#[rstest]
#[case::text_matches_itself("{dir}/*.py", "app/[slug]", "app/[slug]/x.py", true)]
#[case::text_is_no_class("{dir}/*.py", "app/[slug]", "app/s/x.py", false)]
#[case::text_in_alternatives("{{dir},lib}/x", "a,b", "a,b/x", true)]
#[case::text_in_alternatives_is_one("{{dir},lib}/x", "a,b", "a/x", false)]
#[case::empty_is_no_segment("{dir}/**/*.{ts,tsx}", "", "x/y.tsx", true)]
fn glob_template_text_is_literal(#[case] t: &str, #[case] dir: &str, #[case] path: &str, #[case] want: bool) {
    let t: GlobTemplate<Word> = GlobTemplate::parse(t, Dialect::Files).expect("a glob template");
    assert_eq!(t.fill(|_| Filling::Text(Cow::Borrowed(dir))).is_match(path), want, "{t} with {dir}: {path}");
}

#[rstest]
#[case::plain("a,b/c.txt", "a,b/c.txt")]
#[case::class("app/[slug]/x.ts", "app/[[]slug[]]/x.ts")]
#[case::hidden("{.a}/.b*", "[{].a[}]/.b[*]")]
#[case::excluding("!a/[b].txt", "{!}a/[[]b[]].txt")]
fn literal_path_matches_that_path(#[case] path: &str, #[case] written: &str) {
    let entry = literal_path(path);
    assert_eq!(entry, written);
    assert!(Globs::new(&[entry], Dialect::Files).expect("a list of globs").is_match(path), "{written}: {path}");
}

#[test]
fn glob_template_a_glob_keeps_its_wildcards() {
    let t: GlobTemplate<Word> = GlobTemplate::parse("{dir}/**/{name}", Dialect::Files).expect("a glob template");
    let names = Glob::new("test_*.py", Dialect::Files).expect("a glob");
    let glob = t.fill(|w| if *w == Word::Dir { Filling::Text("t".into()) } else { Filling::Glob(&names) });
    assert!(glob.is_match("t/a/test_x.py") && !glob.is_match("t/a/x.py"));
}

#[rstest]
#[case::unknown_placeholder("{root}/*")]
#[case::placeholder_in_a_class("[{dir}]/*")]
#[case::unclosed("{dir}/[a")]
fn glob_template_refusals(#[case] text: &str) {
    assert!(GlobTemplate::<Word>::parse(text, Dialect::Files).is_err(), "{text}");
}

// ----- patterns -----

#[test]
fn pattern_gives_its_groups() {
    let p = Pattern::new(r"(?<file>\w+):(?<line>\d+)?").expect("a pattern");
    assert_eq!(p.fields("a: b:2"), Some(vec![("file", "a")]));
    assert_eq!(p.firsts_or_wholes("a: b:2").map(|m| m.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(p.replace_all("a: b:2", "$file"), "a b");
    let names = |pattern: &str| -> Vec<String> {
        let p = Pattern::new(pattern).expect("a pattern");
        p.firsts_or_wholes("a ab").map(|m| m.as_str().to_owned()).collect()
    };
    assert_eq!((names("ab?"), names("a(b)?")), (vec!["a".into(), "ab".into()], vec!["b".into()]));
}

#[test]
fn pattern_beyond_the_backtracking_limit_matches_nothing() {
    let p = Pattern::new(r"(a+)+\1b$").expect("a pattern");
    let text = "a".repeat(60);
    assert!(!p.is_match(&text));
    assert_eq!(p.replace_all(&text, "x"), text);
}

#[test]
fn pattern_escape_matches_the_text_in_a_class_too() {
    let p = Pattern::new(&format!("^[{}]+$", pattern::escape("a-c"))).expect("a pattern");
    assert!(p.is_match("a-c") && !p.is_match("b"));
}

// ----- shell words -----

#[rstest]
#[case::none("a.b", &["a.b"])]
#[case::a_choice("a.{b,c}", &["a.b", "a.c"])]
#[case::two_choices("{a,b}{1,2}", &["a1", "a2", "b1", "b2"])]
#[case::one_in_another("{a,b{1,2}}", &["a", "b1", "b2"])]
#[case::an_empty_part("a{,b}", &["a", "ab"])]
#[case::a_variable("{$HOME,${HOME}}/", &["$HOME/", "${HOME}/"])]
#[case::no_comma("HEAD@{1}", &["HEAD@{1}"])]
#[case::not_closed("{a,b", &["{a,b"])]
fn shell_braces_expand(#[case] text: &str, #[case] want: &[&str]) {
    assert_eq!(expand_braces(text), want);
}

#[test]
fn shell_braces_past_64_words_stay() {
    let text = "{a,b}".repeat(7);
    assert_eq!(expand_braces(&text), [text]);
}

// ----- key paths -----

fn doc() -> Value {
    json!({
        "tool": {"ruff": {"line-length": 100, "select": ["E", "F"]}, "a.b": 1},
        "items": [{"name": "x", "v": 1}, {"name": "y", "v": 2}],
        "deps": {"requests": "2", "pytest": "8"},
        "packs": [{"a.b": 1, "v": "one"}, {"c]=[d": 2, "v": "two"}],
    })
}

#[rstest]
#[case::name("tool.ruff.line-length", Some(json!(100)))]
#[case::quoted("tool.\"a.b\"", Some(json!(1)))]
#[case::whole(".", Some(doc()))]
#[case::empty("", Some(doc()))]
#[case::missing("tool.black", None)]
#[case::first_alternative_there("tool.black|tool.ruff.select", Some(json!(["E", "F"])))]
#[case::name_on_a_list("items.name", Some(json!("x")))]
#[case::filter_eq("items[name=y].v", Some(json!(2)))]
#[case::filter_on_a_quoted_name("packs[\"a.b\"=1].v", Some(json!("one")))]
#[case::filter_on_a_name_with_its_signs("packs[\"c]=[d\"=2].v", Some(json!("two")))]
#[case::filter_indexes_a_quoted_name("packs[\"a.b\"=*].v", Some(json!(["one"])))]
#[case::star_is_a_list("deps.*", Some(json!(["8", "2"])))]
#[case::set_names_its_keys("deps.{requests}", Some(json!("2")))]
#[case::regex(r#"deps."re:^py""#, Some(json!(["8"])))]
#[case::regex_keeps_its_escapes(r#"deps."re:^p\w+t$""#, Some(json!(["8"])))]
fn keypath_value(#[case] path: &str, #[case] want: Option<Value>) {
    let path = KeyPath::parse(path).expect("a key path");
    let mut got = path.value(&doc());
    // A wildcard's order follows the map's; compare as sets of texts.
    if let (Some(Value::Array(g)), Some(Value::Array(w))) = (&mut got, &want) {
        let mut g: Vec<String> = g.iter().map(keypath::text).collect();
        let mut w: Vec<String> = w.iter().map(keypath::text).collect();
        g.sort();
        w.sort();
        assert_eq!(g, w);
        return;
    }
    assert_eq!(got, want);
}

#[test]
fn keypath_matches_carry_captures_and_keys() {
    let doc = doc();
    let m = KeyPath::parse("items[name=*].v").expect("a key path").matches(&doc);
    let caps: Vec<Vec<String>> = m.iter().map(|m| m.caps.clone()).collect();
    assert_eq!(caps, [vec!["x".to_owned()], vec!["y".to_owned()]]);
    assert_eq!(*m[1].value, json!(2));
}

/// The key a value is found under: the last a wildcard matched, whatever list or name comes after it.
#[rstest]
#[case::star("deps.*", &["requests", "pytest"])]
#[case::a_list_below_it("files.*.messages.*", &["a.py", "a.py", "b.py"])]
#[case::a_regex_s_group(r#"packages."re:^node_modules/(.+)$".version"#, &["left"])]
#[case::the_last_of_two("groups.{main,dev}.*.version", &["x", "y"])]
fn keypath_matches_carry_the_key_a_wildcard_matched(#[case] path: &str, #[case] want: &[&str]) {
    let doc = json!({
        "deps": {"requests": "2", "pytest": "8"},
        "files": {"a.py": {"messages": [1, {"m": 2}]}, "b.py": {"messages": [3]}},
        "packages": {"": {"version": "0"}, "node_modules/left": {"version": "1"}},
        "groups": {"main": {"x": {"version": "1"}}, "dev": {"y": {"version": "2"}}},
    });
    let found = KeyPath::parse(path).expect("a key path").matches(&doc);
    assert_eq!(
        found.iter().map(|m| m.key.as_deref()).collect::<Vec<_>>(),
        want.iter().map(|k| Some(*k)).collect::<Vec<_>>()
    );
}

#[test]
fn keypath_matches_without_a_wildcard_are_under_no_key() {
    let doc = doc();
    let found = KeyPath::parse("items.name|tool.ruff.select.*").expect("a key path").matches(&doc);
    assert!(found.iter().all(|m| m.key.is_none()), "{found:?}");
}

#[rstest]
#[case::wild_star("a.*", (true, true))]
#[case::wild_regex(r#"a."re:x""#, (true, true))]
#[case::wild_inside("*.a", (true, false))]
#[case::named("a.b", (false, false))]
#[case::set_not_wild("a.{b,c}", (false, false))]
fn keypath_wildness(#[case] path: &str, #[case] wild_and_ends_wild: (bool, bool)) {
    let path = KeyPath::parse(path).expect("a key path");
    assert_eq!((path.is_wild(), path.ends_wild()), wild_and_ends_wild);
}

#[rstest]
#[case::string(json!("a"), "a")]
#[case::null(Value::Null, "")]
#[case::whole_float(json!(3.0), "3")]
#[case::fraction(json!(1.5), "1.5")]
#[case::negative(json!(-2), "-2")]
#[case::list(json!([1, "a"]), "[1,\"a\"]")]
fn keypath_text(#[case] v: Value, #[case] want: &str) {
    assert_eq!(keypath::text(&v), want);
}

#[rstest]
#[case::string(json!("a"), Some("a"))]
#[case::whole_float(json!(3.0), Some("3"))]
#[case::bool(json!(true), Some("true"))]
#[case::null(Value::Null, None)]
#[case::list(json!(["a"]), None)]
fn keypath_scalar(#[case] v: Value, #[case] want: Option<&str>) {
    assert_eq!(keypath::scalar(&v).as_deref(), want);
}

#[test]
fn keypath_inherited_takes_a_text_met_on_the_way() {
    let d = json!({"a": {"b": "all"}, "c": {"d": {"e": 1}}});
    assert_eq!(keypath::inherited(&d, keys("a.b.x.y").segments()), Some(json!("all")));
    assert_eq!(keypath::inherited(&d, keys("c.d.e").segments()), Some(json!(1)));
    assert_eq!(keypath::inherited(&d, keys("c.x").segments()), None);
}

#[rstest]
#[case::plain("tool.ruff", Some(&["tool", "ruff"][..]))]
#[case::quoted_dot("tool.\"ruff.lint\"", Some(&["tool", "ruff.lint"][..]))]
#[case::whole(".", Some(&[][..]))]
#[case::empty_segment("a..b", None)]
#[case::star("a.*", None)]
#[case::regex(r#"a."re:x""#, None)]
#[case::a_name_that_starts_like_a_regex(r#"a."re\:x""#, Some(&["a", "re:x"][..]))]
#[case::a_slash("a.@b/c", Some(&["a", "@b/c"][..]))]
#[case::set("a.{b,c}", None)]
#[case::filter("a[k=v]", None)]
#[case::alternative("a|b", None)]
fn segments_parse_one_key(#[case] text: &str, #[case] want: Option<&[&str]>) {
    let got = Segments::parse(text).ok();
    assert_eq!(
        got.as_ref().map(Segments::segments),
        want.map(|w| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).as_deref()
    );
}

proptest! {
    /// A literal key path printed reads back as itself (spec 04 Formats "Key path"), whatever its names hold, and
    /// the key path built from it reaches the same key.
    #[test]
    fn segments_display_reads_back(segs in prop::collection::vec(r#"(re:)?[ a-z.|*"/:\\\[\]{},=~@-]{0,6}"#, 1..4)) {
        let k = Segments::new(segs.clone());
        let text = k.to_string();
        prop_assert_eq!(Segments::parse(&text), Ok(k.clone()), "{}", text);
        prop_assert_eq!(KeyPath::from(&k).literal(), Some(k));
    }
}

#[rstest]
#[case::plain("rules.{code}", Some(&["rules", "{code}"][..]))]
#[case::quoted("rules.\"{plugin}/{name}\".1", Some(&["rules", "{plugin}/{name}", "1"][..]))]
#[case::dot_in_quotes("a.\"b.c\"", Some(&["a", "b.c"][..]))]
#[case::unquoted_slash("rules.{plugin}/{name}", Some(&["rules", "{plugin}/{name}"][..]))]
#[case::regex(r#"rules."re:x""#, None)]
#[case::wildcard("rules.*", None)]
#[case::empty_name("rules..a", None)]
#[case::unclosed("rules.\"a", None)]
fn names_of_a_path_whose_names_are_templates(#[case] path: &str, #[case] want: Option<&[&str]>) {
    let want = want.map(|w| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(keypath::names_of(path).ok(), want);
}

#[rstest]
#[case::equal("[k=a].n", &[1])]
#[case::not_equal_or_absent("[k!=a].n", &[2, 3])]
#[case::two_filters("[k!=a][k!=b].n", &[3])]
#[case::a_path_that_reaches_it("[in.*.s=x].n", &[1])]
#[case::a_path_that_does_not("[in.*.s!=x].n", &[2, 3])]
#[case::an_item_of_a_list("1.n", &[2])]
#[case::any_depth("**.n", &[1, 2, 3, 4])]
fn keypath_filters_and_depth(#[case] path: &str, #[case] want: &[i64]) {
    let doc = json!([{"k": "a", "n": 1, "in": [{"s": "y"}, {"s": "x"}]}, {"k": "b", "n": 2}, {"n": 3, "in": [[{"s": "n", "n": 4}]]}]);
    let found = KeyPath::parse(path).expect("a key path").matches(&doc);
    assert_eq!(found.iter().filter_map(|m| m.value.as_i64()).collect::<Vec<_>>(), want);
    assert!(
        found.iter().all(|m| m.place.segments().iter().try_fold(&doc, |v, k| match v {
            Value::Array(a) => a.get(k.parse::<usize>().ok()?),
            v => v.get(k),
        }) == Some(m.value)),
        "each place is where its value is: {found:?}"
    );
}

#[test]
fn keypath_reads_each_item_of_a_list() {
    let d = json!({"a": [{"b": 1}, {"b": 2}], "c": [1, 2]});
    let at = |p: &str| {
        KeyPath::parse(p).expect("a key path").matches(&d).into_iter().map(|m| m.value.clone()).collect::<Vec<_>>()
    };
    assert_eq!(at("a.b"), [json!(1), json!(2)]);
    assert_eq!(at("c.*"), [json!(1), json!(2)]);
}

// ----- globs -----

#[rstest]
#[case::star_in_segment("*.py", "a.py", true)]
#[case::double_star_zero_dirs("**/*.py", "a.py", true)]
#[case::double_star_dirs("**/*.py", "src/x/a.py", true)]
#[case::question("a?.txt", "ab.txt", true)]
#[case::class("v[0-9].txt", "v7.txt", true)]
#[case::alternatives("*.{js,ts}", "a.ts", true)]
#[case::nested_alternatives("{src/{a,b},lib}/x", "src/b/x", true)]
#[case::literal("README.md", "README.md", true)]
#[case::s03_16_hidden_named(".github/**/*.yml", ".github/workflows/ci.yml", true)]
#[case::negated_class_other("a[!x]b", "ayb", true)]
#[case::hidden_named_then_wildcard(".github/*.yml", ".github/ci.yml", true)]
#[case::star_not_across("*.py", "src/a.py", false)]
#[case::question_not_slash("a?b", "a/b", false)]
#[case::negated_class("v[!0-9].txt", "v7.txt", false)]
#[case::negated_class_not_slash("a[!x]b", "a/b", false)]
#[case::class_not_slash("a[/]b", "a/b", false)]
#[case::s03_15_a_class_is_a_wildcard_so_misses_a_hidden_name("[.a]env", ".env", false)]
#[case::s03_16_hidden_under_double_star("src/**", "src/.cache/a", false)]
#[case::literal_other("README.md", "src/README.md", false)]
#[case::s03_16_hidden_skipped("**/*.yml", ".github/ci.yml", false)]
#[case::s03_16_hidden_star("*", ".env", false)]
fn glob_files_dialect(#[case] glob: &str, #[case] path: &str, #[case] want: bool) {
    assert_eq!(Glob::new(glob, Dialect::Files).expect("a glob").is_match(path), want, "{glob} on {path}");
}

/// Names and this machine's paths (03.39, 03.67, 06.123): a wildcard matches a hidden name too.
#[test]
fn glob_names_dialect_matches_hidden_names() {
    assert!(Glob::new("**/*.yml", Dialect::Names).expect("a glob").is_match(".github/ci.yml"));
    assert!(Glob::new("*.yml", Dialect::Names).expect("a glob").is_match(".gitlab-ci.yml"));
    assert!(!Glob::new("*.yml", Dialect::Files).expect("a glob").is_match(".gitlab-ci.yml"));
}

/// Spec 03 Formats: a glob ending in `/` matches a directory holding the file, at every site, anchored or not.
#[test]
fn glob_ending_in_slash_matches_a_directory_holding_the_file() {
    let g = Glob::new("*.py", Dialect::Files).expect("a glob").anchored("pkg");
    assert!(g.is_match("pkg/a.py") && !g.is_match("a.py") && !g.is_match("pkg/x/a.py"));
    assert_eq!(g.as_str(), "pkg/*.py");
    let dir = Glob::new("build/", Dialect::Files).expect("a glob");
    assert!(dir.is_match("build/out/a.o") && !dir.is_match("src/build.rs") && !dir.is_match("build"));
    assert!(Glob::new("**/gen/", Dialect::Files).expect("a glob").is_match("src/gen/x/a.py"));
    assert!(dir.anchored("pkg").is_match("pkg/build/a.o") && !dir.anchored("pkg").is_match("build/a.o"));
    assert!(Globs::new(&["dist/"], Dialect::Files).expect("globs").is_match("dist/app.js"));
}

/// The one match rule (03 Formats, 04.7): some including entry and no `!` entry, whatever the order.
#[rstest]
#[case::exclusion_after(&["**/*.py", "!tests/**"], "tests/test_a.py", false)]
#[case::exclusion_first(&["!tests/**", "**/*.py"], "tests/test_a.py", false)]
#[case::include_after_exclusion(&["!a/*", "a/b"], "a/b", false)]
#[case::literal_after_exclusion(&["src/**", "!src/gen/**", "src/gen/keep.cfg"], "src/gen/keep.cfg", false)]
#[case::included(&["**/*.py", "!tests/**"], "src/a.py", true)]
#[case::not_included(&["**/*.py", "!tests/**"], "src/a.rs", false)]
#[case::exclusions_only(&["!ci.yml"], "other.yml", false)]
#[case::empty(&[], "a", false)]
fn globs_match_rule_is_order_independent(#[case] list: &[&str], #[case] path: &str, #[case] want: bool) {
    assert_eq!(Globs::new(list, Dialect::Files).expect("globs").is_match(path), want, "{list:?} on {path}");
}

/// One question decides whether a text is a glob: brace sets are glob syntax (03 Formats).
#[rstest]
#[case::star("*.py", true)]
#[case::question("a?", true)]
#[case::class("v[0-9]", true)]
#[case::braces("{.venv,venv}", true)]
#[case::braces_in_path("cfg/{a,b}.yml", true)]
#[case::literal(".venv", false)]
#[case::literal_path("node_modules/.bin/tsc", false)]
fn glob_has_wildcard_is_the_one_pattern_test(#[case] text: &str, #[case] want: bool) {
    assert_eq!(forge_core::glob::has_wildcard(text), want, "{text}");
}

/// A text with a wildcard is a pattern (03 Formats): `[` or `{` left open, or a class written backwards, does not
/// compile; it is never read as the literal name.
#[rstest]
#[case::unclosed_class("a[b")]
#[case::unclosed_brace("a{b")]
#[case::unclosed_inside_alternatives("{a,b[c}")]
#[case::reversed_class("v[z-a].txt")]
fn glob_that_does_not_compile_is_refused(#[case] glob: &str) {
    assert!(Glob::new(glob, Dialect::Files).is_err(), "{glob}");
}

/// Only the pattern is a glob: the directory it is expanded under is a path, whatever it holds (`HOME=/Users/a[1]`).
#[test]
fn glob_expand_reads_its_base_as_a_path() {
    let dir = tempfile::tempdir().expect("a directory");
    let home = dir.path().join("a[1]");
    std::fs::create_dir_all(home.join(".docker/run")).expect("a directory");
    std::fs::write(home.join(".docker/run/docker.sock"), "").expect("a file");
    assert_eq!(forge_core::glob::expand(&home, ".docker/*/docker.sock"), [home.join(".docker/run/docker.sock")]);
}

/// A glob of this machine's paths: each segment a glob of one name, hidden names included, matches in name order.
#[test]
fn glob_expand_matches_segments_in_name_order_hidden_names_included() {
    let dir = tempfile::tempdir().expect("a directory");
    for f in [".bin/b", ".bin/a", "lib/x/tsc", "lib/y/tsc", "lib/z/other"] {
        let path = dir.path().join(f);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(&path, "").expect("a file");
    }
    let names = |pattern: &str| -> Vec<String> {
        forge_core::glob::expand(dir.path(), pattern)
            .iter()
            .map(|p| p.strip_prefix(dir.path()).expect("under").to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(names("*/*"), [".bin/a", ".bin/b", "lib/x", "lib/y", "lib/z"]);
    assert_eq!(names("lib/*/tsc"), ["lib/x/tsc", "lib/y/tsc"]);
    assert_eq!(names("lib/{x,z}/tsc"), ["lib/x/tsc"]);
    assert_eq!(names("./lib/x/tsc"), ["lib/x/tsc"]);
    assert!(names("lib/none").is_empty());
}

// ----- repository paths -----

/// One join: `./` and empty segments dropped, `..` taken, never a trailing `/`; an absolute `rel` or one leaving
/// the repository is no repository path.
#[rstest]
#[case::plain("pkg", "src/a.py", Some("pkg/src/a.py"))]
#[case::empty_rel("pkg", "", Some("pkg"))]
#[case::root_dir("", "uv.lock", Some("uv.lock"))]
#[case::dot_rel("", "./uv.lock", Some("uv.lock"))]
#[case::dot_in_dir("pkg", "./ruff.toml", Some("pkg/ruff.toml"))]
#[case::double_slash("pkg/", "/x", None)]
#[case::absolute("pkg", "/abs/x", None)]
#[case::parent("pkg/a", "../b", Some("pkg/b"))]
#[case::above_the_repository("pkg", "../../x", None)]
#[case::both_empty("", "", Some(""))]
fn relpath_join_is_one_repository_path(#[case] dir: &str, #[case] rel: &str, #[case] want: Option<&str>) {
    assert_eq!(forge_core::relpath::join(dir, rel).as_deref(), want, "({dir:?}, {rel:?})");
}

/// At or under: `""` holds every path, a directory holds itself, a name sharing a prefix is not under it.
#[rstest]
#[case::root_holds_all("", "a/b", true)]
#[case::itself("pkg", "pkg", true)]
#[case::below("pkg", "pkg/a.py", true)]
#[case::prefix_only("pkg", "pkg2/a.py", false)]
#[case::above("pkg/a", "pkg", false)]
fn relpath_under_is_at_or_below(#[case] dir: &str, #[case] path: &str, #[case] want: bool) {
    assert_eq!(forge_core::relpath::under(dir, path), want, "({dir:?}, {path:?})");
    assert_eq!(forge_core::relpath::within(dir, path).is_some(), want);
}

/// The unit holding a path: the deepest directory at or above it; a unit's own directory is that unit.
#[rstest]
#[case::root("a.py", "")]
#[case::member("packages/a/x.py", "packages/a")]
#[case::member_dir_itself("packages/a", "packages/a")]
#[case::below_member("packages/a/src/deep", "packages/a")]
#[case::nested("packages/a/inner/x", "packages/a/inner")]
#[case::sibling_prefix("packages/ab/x", "")]
fn relpath_deepest_is_the_unit_holding_a_path(#[case] path: &str, #[case] want: &str) {
    let units = ["", "packages/a", "packages/a/inner"];
    assert_eq!(forge_core::relpath::deepest(&units, path).copied(), Some(want), "{path}");
}

proptest! {
    /// A path without wildcard characters matches itself as a literal glob and as `**/<name>` of its last segment.
    #[test]
    fn glob_a_plain_path_matches_itself(path in "[a-z]{1,6}(/[a-z]{1,6}){0,3}") {
        prop_assert!(Glob::new(&path, Dialect::Files).expect("a glob").is_match(&path));
        let any_dir = format!("**/{}", path.rsplit('/').next().unwrap_or(&path));
        prop_assert!(Glob::new(&any_dir, Dialect::Files).expect("a glob").is_match(&path));
    }

    /// `*` never crosses a `/`.
    #[test]
    fn glob_star_stays_in_its_segment(a in "[a-z]{1,6}", b in "[a-z]{1,6}") {
        let path = [a, b].join("/");
        prop_assert!(!Glob::new("*", Dialect::Files).expect("a glob").is_match(&path));
    }
}

// ----- versions -----

#[rstest]
#[case::exact("1.2.3", "1.2.3")]
#[case::prerelease("1.2.3-rc.1", "1.2.3-rc.1")]
#[case::build_kept_out_of_order("1.2.3+b5", "1.2.3")]
fn version_parse_reads_exact_semver(#[case] text: &str, #[case] want: &str) {
    assert_eq!(Version::parse(text).expect("a version"), Version::read(want).expect("a version"));
}

#[rstest]
#[case::partial("1.2")]
#[case::v_prefix("v1.2.3")]
#[case::four_parts("0.6.0.post1")]
fn version_parse_refuses_what_is_not_semver(#[case] text: &str) {
    assert!(Version::parse(text).is_err());
}

#[rstest]
#[case::v_prefix("v1.2", "1.2.0")]
#[case::major_only("22", "22.0.0")]
#[case::prerelease_kept("1.2.3-rc.1", "1.2.3-rc.1")]
#[case::partial_prerelease("1.2-beta.2", "1.2.0-beta.2")]
#[case::trailing_dropped("0.6.0.post1", "0.6.0")]
#[case::spaces(" 1.2.3 ", "1.2.3")]
fn version_read_is_lenient(#[case] text: &str, #[case] want: &str) {
    assert_eq!(Version::read(text).map(|v| v.to_string()), Some(want.to_owned()));
}

#[rstest]
#[case::workspace("workspace:*")]
#[case::range("^1.2")]
#[case::url("https://example.com/a.tgz")]
#[case::word("latest")]
fn version_read_needs_a_leading_number(#[case] text: &str) {
    assert_eq!(Version::read(text), None);
}

#[rstest]
#[case::name_first("ruff 0.4.1", "0.4.1")]
#[case::two_numbers("Python 3.12", "3.12.0")]
#[case::word_before_number("tool v2 build 1.10.3-rc.1", "1.10.3-rc.1")]
fn version_first_in_output(#[case] output: &str, #[case] want: &str) {
    assert_eq!(Version::first_in(output).map(|v| v.to_string()), Some(want.to_owned()));
}

#[test]
fn version_first_in_output_needs_a_dot() {
    assert_eq!(Version::first_in("go1 build 7"), None);
}

#[test]
fn version_prerelease_sorts_below_its_release() {
    let v = |s: &str| Version::parse(s).expect("a version");
    assert!(v("2.0.0-rc.1") < v("2.0.0"));
    assert!(v("2.0.0-rc.1") > v("1.9.9"));
    assert!(v("1.10.0") > v("1.9.3"));
    assert_eq!(Version::read("v1.2"), Version::read("1.2.0"));
}

#[rstest]
#[case::caret("^1.2.0", "1.9.0", true)]
#[case::range(">=0.4 <0.6", "0.5.9", true)]
#[case::prerelease_above_the_bound(">=0.9", "1.0.0-rc.1", true)]
#[case::caret_next_major("^1.2.0", "2.0.0", false)]
#[case::prerelease_below_its_release(">=2.0.0", "2.0.0-rc.1", false)]
fn version_range_contains(#[case] range: &str, #[case] version: &str, #[case] want: bool) {
    let version = Version::parse(version).expect("a version");
    assert_eq!(VersionRange::parse(range).expect("a range").contains(&version), want);
}

#[rstest]
#[case::caret("^14.2.1", "14.2.1")]
#[case::any("*", "0.0.0")]
#[case::no_lower_bound("<5", "0.0.0")]
#[case::from_zero(">=0.0.0", "0.0.0")]
#[case::partial(">=11.10", "11.10.0")]
fn version_range_lowest(#[case] range: &str, #[case] want: &str) {
    let lowest = VersionRange::parse(range).expect("a range").lowest();
    assert_eq!(lowest.map(|v| v.to_string()), Some(want.to_owned()));
}

#[rstest]
#[case("1500ms", Some(1500))]
#[case("1.5s", Some(1500))]
#[case("90s", Some(90_000))]
#[case("7 days", Some(604_800_000))]
#[case("PT72H", Some(259_200_000))]
#[case::no_unit("90", None)]
#[case::other_unit("3 moons", None)]
#[case::negative("-1s", None)]
#[case::iso_of_nothing("PT", None)]
#[case::empty("", None)]
fn a_duration_has_its_unit(#[case] text: &str, #[case] ms: Option<u128>) {
    assert_eq!(duration::parse(text).map(|d| d.as_millis()), ms);
}

#[rstest]
#[case(">=1.0.0 !=1.5.0")]
#[case("dev-x as 1.0.x-dev")]
#[case(">=1 garbage || 3")]
fn version_range_refuses_a_word_it_does_not_know(#[case] range: &str) {
    assert!(VersionRange::parse(range).is_err());
}

#[rstest]
#[case(">= 1.2 < 2")]
#[case("1.0 - 2.0 || ^3||4.x")]
#[case("")]
fn version_range_takes_every_way_npm_writes_one(#[case] range: &str) {
    assert!(VersionRange::parse(range).is_ok());
}

#[test]
fn version_range_span() {
    let v = |s: &str| Version::parse(s).expect("a version");
    assert_eq!(VersionRange::span(Some(&v("1.2.0")), Some(&v("2.0.0"))).as_str(), ">=1.2.0 <2.0.0");
    assert_eq!(VersionRange::span(None, Some(&v("2.0.0"))).as_str(), "<2.0.0");
    assert!(VersionRange::span(Some(&v("2.0.0")), None).contains(&v("3.0.0")));
}

#[test]
fn dep_version_unreadable_satisfies_every_range() {
    let range = VersionRange::parse(">=2.0.0").expect("a range");
    assert_eq!(DepVersion::read("workspace:*"), DepVersion::Unreadable);
    assert!(DepVersion::Unreadable.satisfies(&range));
    assert!(!DepVersion::read("2.0.0-rc.1").satisfies(&range));
    assert_eq!(DepVersion::Unreadable.to_string(), "an unreadable version");
}

#[rstest]
#[case::first_key("forge = \"1.2.3\"\nplan = \"x\"\n")]
#[case::quoted_key("\"forge\" = \"1.2.3\"\n")]
#[case::not_first("claude_code_min = \"2.1.295\"\nforge = \"1.2.3\"\n")]
#[case::no_spaces("forge=\"1.2.3\"\n")]
fn lock_pin_reads_the_forge_key_as_toml(#[case] lock: &str) {
    assert_eq!(lock_pin(lock).map(|v| v.to_string()), Ok("1.2.3".to_owned()));
}

#[test]
fn lock_pin_refuses_a_lock_without_an_exact_pin() {
    assert_eq!(lock_pin("plan = \"x\"\n"), Err(PinError::Missing));
    assert!(matches!(lock_pin("forge = \"^1.2\"\n"), Err(PinError::NotExact(_))));
    assert!(matches!(lock_pin("forge = 1\n"), Err(PinError::Toml(_))));
}

// ----- JSON(C) documents edited in place (10.15, 10.16, 10.19) -----

const SETTINGS: &str = "{\n  // the person's\n  \"theme\": \"dark\",\n  \"hooks\": {\"Stop\": [\"a\"]}\n}\n";

#[test]
fn s10_15_append_keeps_comments_and_order() {
    let mut d = JsonDoc::parse(Some(SETTINGS)).expect("an object");
    d.append(&keys("hooks.Stop"), &json!("b")).expect("an array");
    d.append(&keys("hooks.Stop"), &json!("b")).expect("already there");
    assert!(d.text().contains("// the person's"), "{}", d.text());
    assert_eq!(d.get(&keys("hooks.Stop")), Some(json!(["a", "b"])));
    assert!(d.text().find("theme") < d.text().find("hooks"));
}

#[test]
fn s10_15_set_absent_leaves_a_value_there() {
    let mut d = JsonDoc::parse(Some(SETTINGS)).expect("an object");
    d.set_absent(&keys("theme"), &json!("light")).expect("set");
    d.set_absent(&keys("a.b"), &json!(1)).expect("set");
    assert_eq!(d.get(&keys("theme")), Some(json!("dark")));
    assert_eq!(d.get(&keys("a.b")), Some(json!(1)));
}

#[test]
fn s10_19_removal_drops_the_containers_it_empties() {
    let mut d = JsonDoc::parse(Some(SETTINGS)).expect("an object");
    assert!(d.remove_item(&keys("hooks.Stop"), &json!("a")).expect("removed"));
    assert_eq!(d.get(&keys("hooks")), None);
    assert!(!d.remove_value(&keys("theme"), &json!("light")).expect("not that value"));
    assert!(d.remove_value(&keys("theme"), &json!("dark")).expect("removed"));
    assert!(d.is_empty(), "{}", d.text());
}

#[rstest]
#[case::absent(None)]
#[case::blank(Some("  \n"))]
fn json_doc_absent_or_blank_is_an_empty_object(#[case] text: Option<&str>) {
    assert!(JsonDoc::parse(text).expect("an object").is_empty());
}

#[rstest]
#[case::array("[1]")]
#[case::not_json("{")]
fn json_doc_refuses_what_is_not_an_object(#[case] text: &str) {
    assert!(JsonDoc::parse(Some(text)).is_err());
}

#[test]
fn json_doc_collapse_makes_a_one_string_list_that_string() {
    let mut d = JsonDoc::parse(Some("{\"a\": [\"x\"], \"b\": [\"x\", \"y\"]}")).expect("an object");
    assert!(d.collapse(&keys("a")));
    assert!(!d.collapse(&keys("b")));
    assert_eq!(d.get(&keys("a")), Some(json!("x")));
}

proptest! {
    /// Setting a value then reading it gives it back, whatever was there; the result still parses.
    #[test]
    fn json_doc_set_then_get(key in "[a-z]{1,5}", value in any::<i32>()) {
        let mut d = JsonDoc::parse(Some(SETTINGS)).expect("an object");
        d.set(&keys(&format!("hooks.{key}")), &json!(value)).expect("set");
        prop_assert_eq!(d.get(&keys(&format!("hooks.{key}"))), Some(json!(value)));
        prop_assert!(JsonDoc::parse(Some(d.text())).is_ok());
        prop_assert!(d.text().contains("// the person's"));
    }

    /// An append then the removal of the same item gives the text back, byte for byte.
    #[test]
    fn json_doc_append_then_remove_is_the_same_text(item in "[a-z]{1,8}") {
        prop_assume!(item != "a");
        let mut d = JsonDoc::parse(Some(SETTINGS)).expect("an object");
        d.append(&keys("hooks.Stop"), &json!(item)).expect("appended");
        prop_assert!(d.remove_item(&keys("hooks.Stop"), &json!(item)).expect("removed"));
        prop_assert_eq!(d.text(), SETTINGS);
    }
}

// ----- JSONC -----

#[rstest]
#[case::comments_and_commas("// a\n{\"a\": [1, /* b */ 2,],}", Some(json!({"a": [1, 2]})))]
#[case::byte_order_mark("\u{feff}{}", Some(json!({})))]
#[case::byte_order_mark_inside("{\u{feff}}", None)]
#[case::unterminated_comment("{} /* a", None)]
#[case::unterminated_comment_inside("{ /* a }", None)]
fn jsonc_parse(#[case] text: &str, #[case] want: Option<Value>) {
    assert_eq!(jsonc::parse(text).ok(), want);
}

// ----- TOML -----

#[test]
fn toml_parse_reads_as_json() {
    let v = toml_doc::parse("[tool.ruff]\nline-length = 100\nx = 1.5\nwhen = 1979-05-27\n").expect("TOML");
    assert_eq!(v, json!({"tool": {"ruff": {"line-length": 100, "x": 1.5, "when": "1979-05-27"}}}));
}

#[test]
fn toml_parse_refusal_carries_a_span() {
    let e = toml_doc::parse("a = \n").expect_err("not TOML");
    assert!(e.span.is_some(), "{e:?}");
}

#[test]
fn toml_table_mut_creates_implicit_tables_and_keeps_the_rest() {
    let mut d: toml_edit::DocumentMut = "# mine\n[project]\nname = \"a\"\n".parse().expect("TOML");
    let t = toml_doc::table_mut(d.as_table_mut(), &keys("tool.ruff")).expect("a table");
    t.insert("line-length", toml_edit::value(100));
    let text = d.to_string();
    assert!(text.starts_with("# mine\n[project]\nname = \"a\"\n"), "{text}");
    assert!(text.contains("[tool.ruff]\nline-length = 100") && !text.contains("[tool]\n"), "{text}");
    assert!(toml_doc::table_mut(d.as_table_mut(), &keys("project.name.x")).is_none());
}

#[test]
fn toml_inline_table_is_a_table() {
    let mut d: toml_edit::DocumentMut = "project = { name = \"x\" }\n".parse().expect("TOML");
    let project = toml_doc::table_mut(d.as_table_mut(), &keys("project")).expect("a table");
    assert_eq!(project.get("name").and_then(|i| i.as_str()), Some("x"));
    let t = toml_doc::table_mut(d.as_table_mut(), &keys("project.urls")).expect("a table");
    t.insert("home", toml_edit::value("h"));
    let text = d.to_string();
    assert!(toml_doc::parse(&text).is_ok(), "{text}");
    assert_eq!(toml_doc::parse(&text).expect("TOML")["project"]["urls"]["home"], json!("h"), "{text}");
}

#[rstest]
#[case::null(Value::Null, None)]
#[case::number(json!(1), Some("1"))]
#[case::list(json!(["a"]), Some("[\"a\"]"))]
fn toml_value_of(#[case] v: Value, #[case] want: Option<&str>) {
    assert_eq!(toml_doc::value_of(&v).map(|v| v.to_string()), want.map(str::to_owned));
}

// ----- file URIs and failures -----

#[test]
fn file_uri_leads_back_to_a_path_that_is_not_utf_8() {
    let name: &std::ffi::OsStr = std::os::unix::ffi::OsStrExt::from_bytes(b"/no such/\xff #1");
    let path = std::path::Path::new(name);
    assert_eq!(file_uri::uri(path), "file:///no%20such/%FF%20%231");
    assert_eq!(file_uri::path_of(&file_uri::uri(path)), path);
}

#[rstest]
#[case::declared_wherever_it_is("note\nerror: no such path\n", "[]\n", true, "error: no such path")]
#[case::both_tails("a warning\n", "1\n2\n3\n4\n5\nthe reason\n", false, "a warning | 2 | 3 | 4 | 5 | the reason")]
#[case::other_tail("", "1\n2\n3\n4\n5\n6\n", false, "2 | 3 | 4 | 5 | 6")]
#[case::nothing("  \n", "", false, "it printed nothing")]
fn s06_73_the_reason_of_a_failure(
    #[case] errors: &str,
    #[case] other: &str,
    #[case] declared: bool,
    #[case] want: &str,
) {
    let is_error = |l: &str| l.starts_with("error:");
    let declared = declared.then_some(&is_error as &dyn Fn(&str) -> bool);
    assert_eq!(failure::reason(errors, other, declared), want);
}

// ----- YAML -----

#[rstest]
#[case::core_schema("a: yes\nb: true\nc: 0x10\nd: ~\ne: '1'\n", json!({"a": "yes", "b": true, "c": 16, "d": null, "e": "1"}))]
#[case::empty("", Value::Null)]
#[case::infinity("a: .inf\n", json!({"a": null}))]
#[case::floats("[5., .5, -.5, 1.e3, +1.5E-1]", json!([5, 0.5, -0.5, 1000, 0.15]))]
#[case::past_an_integer("[9223372036854775808, 1e400]", json!([2f64.powi(63), null]))]
#[case::not_numbers("[inf, nan, infinity, 1e, ., 1_0]", json!(["inf", "nan", "infinity", "1e", ".", "1_0"]))]
fn yaml_strict_reads_plain_data(#[case] text: &str, #[case] want: Value) {
    assert_eq!(yaml::parse_strict(text).expect("YAML"), want);
}

#[rstest]
#[case::anchor_alias("a: &x 1\nb: *x\n", "anchors")]
#[case::tag("a: !!str 1\n", "tag")]
#[case::two_documents("a: 1\n---\nb: 2\n", "more than one document")]
#[case::duplicate_key("a: 1\na: 2\n", "duplicate key")]
#[case::collection_key("? [a]\n: 1\n", "collection keys")]
#[case::syntax("a: [\n", "line")]
fn yaml_strict_refusals(#[case] text: &str, #[case] says: &str) {
    let e = yaml::parse_strict(text).expect_err("refused");
    assert!(e.to_string().contains(says), "{e}");
}

#[test]
fn yaml_lenient_reads_what_people_write() {
    let docs = yaml::parse_lenient("a: &x 1\nb: *x\nc: !custom 2\nc: 3\n---\nd: 4\n").expect("YAML");
    assert_eq!(docs, [json!({"a": 1, "b": 1, "c": 3}), json!({"d": 4})]);
}

proptest! {
    /// JSON is YAML: any JSON value printed as JSON reads back strictly as itself.
    #[test]
    fn yaml_reads_json_text(v in json_value()) {
        prop_assert_eq!(yaml::parse_strict(&v.to_string()).expect("YAML"), v);
    }
}

fn json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i32>().prop_map(|n| json!(n)),
        "[a-zA-Z0-9 _.-]{0,12}".prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map("[a-z]{1,6}", inner, 0..4).prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

// ----- INI -----

const SETUP_CFG: &str = "[DEFAULT]\nroot = .\n\n# a comment\n[flake8]\nMax-Line-Length = 100\nexclude =\n    build\n    dist\n; another\n[mypy]\nstrict = true\n";

#[test]
fn ini_reads_as_configparser() {
    let ini = Ini::parse(SETUP_CFG).expect("INI");
    assert_eq!(ini.sections().collect::<Vec<_>>(), ["flake8", "mypy"]);
    assert_eq!(ini.get("flake8", "max-line-length").as_deref(), Some("100"));
    assert_eq!(ini.get("flake8", "exclude").as_deref(), Some("\nbuild\ndist"));
    assert_eq!(ini.get("mypy", "root").as_deref(), Some("."));
    assert_eq!(ini.to_json()["mypy"]["strict"], "true");
}

#[rstest]
#[case::key_before_section("a = 1\n", IniError::NoSection { line: 1 })]
#[case::not_a_key("[s]\njust words\n", IniError::NotAKey { line: 2 })]
#[case::duplicate_section("[s]\n[s]\n", IniError::DuplicateSection { section: "s".into(), line: 2 })]
#[case::duplicate_key(
    "[s]\na = 1\nA = 2\n",
    IniError::DuplicateKey { section: "s".into(), key: "a".into(), line: 3 }
)]
fn ini_refusals(#[case] text: &str, #[case] want: IniError) {
    assert_eq!(Ini::parse(text), Err(want));
}

#[rstest]
#[case::into_the_map("a:\n    x: 1 # one\n\nb: 2\n", &["a"], Some("a:\n    x: 1 # one\n    k: v\n\nb: 2\n"))]
#[case::after_its_comments("a:\n  x: 1\n  # more\n# b's\nb: 2\n", &["a"], Some("a:\n  x: 1\n  # more\n  k: v\n# b's\nb: 2\n"))]
#[case::after_a_block_text("a:\n  x: |\n    k: no\n\nb: 2\n", &["a"], Some("a:\n  x: |\n    k: no\n  k: v\n\nb: 2\n"))]
#[case::no_value_yet("a: # ours\nb: 2\n", &["a"], Some("a: # ours\n  k: v\nb: 2\n"))]
#[case::empty_flow("a: {} # ours\r\nb: 2", &["a"], Some("a: # ours\r\n  k: v\r\nb: 2"))]
#[case::keys_missing("a: 1", &["b", "c"], Some("a: 1\nb:\n  c:\n    k: v\n"))]
#[case::keys_missing_deeper("a:\n  x: 1\nz: 1\n", &["a", "c"], Some("a:\n  x: 1\n  c:\n    k: v\nz: 1\n"))]
#[case::nothing_but_comments("# mine\n", &[], Some("# mine\nk: v\n"))]
#[case::accents("é: \"ü\"\na:\n  é: 1\nb: 2\n", &["a"], Some("é: \"ü\"\na:\n  é: 1\n  k: v\nb: 2\n"))]
#[case::a_flow_map("a: {x: 1}\n", &["a"], Some("a: {x: 1, k: v}\n"))]
#[case::inside_a_flow_map("a: {x: 1}\n", &["a", "c"], None)]
#[case::a_scalar("a: 1\n", &["a"], None)]
#[case::two_documents("a: 1\n---\nb: 2\n", &[], None)]
#[case::an_end_marker("a: 1\n...\n", &[], None)]
fn yaml_gets_an_entry_and_keeps_everything_else(#[case] text: &str, #[case] at: &[&str], #[case] want: Option<&str>) {
    let at: Vec<String> = at.iter().map(|k| (*k).to_owned()).collect();
    assert_eq!(yaml_edit::append(text, &at, &["k: v"]).as_deref(), want);
}

#[test]
fn yaml_entries_are_replaced_and_taken_out_in_place() {
    let path = |k: &str| ["a".to_owned(), k.to_owned()];
    let text = "a:\r\n  x: 1 # one\r\n  y: {off: \"no\"} # two\r\n  z: >\r\n    long\r\n    text\r\nb: 2\r\n";
    let replaced = yaml_edit::replace(text, &path("y"), "y: project").expect("a block map");
    assert_eq!(replaced, text.replace("{off: \"no\"}", "project"));
    let quoted =
        "a: {x: 1} # c\nb:\n  c: \"d\" # \"}\n  s: 'it''s' # '\n  q: \"\\\"\" # q\n  e: [\n    1, # ]\n  ] # f\n";
    let at = |k: &str| ["b".to_owned(), k.to_owned()];
    assert_eq!(yaml_edit::replace(quoted, &at("c"), "c: 1"), Some(quoted.replace("\"d\"", "1")));
    assert_eq!(yaml_edit::replace(quoted, &at("s"), "s: 1"), Some(quoted.replace("'it''s'", "1")));
    assert_eq!(yaml_edit::replace(quoted, &at("q"), "q: 1"), Some(quoted.replace("\"\\\"\"", "1")));
    assert_eq!(yaml_edit::replace(quoted, &at("e"), "e: 1"), Some(quoted.replace("[\n    1, # ]\n  ]", "1")));
    let without = yaml_edit::remove(text, &path("z")).expect("a block map");
    assert_eq!(without, text.replace("  z: >\r\n    long\r\n    text\r\n", ""));
    assert_eq!(yaml_edit::remove("a: # ours\n  x: 1\n", &path("x")).as_deref(), Some("a: {} # ours\n"));
    assert_eq!(yaml_edit::remove("a: {x: 1}\n", &path("x")).as_deref(), Some("a: {}\n"));
}

// ----- line diff (08.12) -----

#[test]
fn ini_is_edited_in_its_section_whatever_the_case_of_its_keys() {
    let text = "[bench]\naddopts = -q\n\n[pytest]\nAddopts =\n    -ra\n    -x\n\ntimeout = 5\n";
    let longer = ini::extend(text, "pytest", "addopts", "--strict").expect("INI");
    assert_eq!(longer, "[bench]\naddopts = -q\n\n[pytest]\nAddopts =\n    -ra\n    -x\n    --strict\n\ntimeout = 5\n");
    let added = ini::add_key("[bench]\na = 1\n\n[other]\n", "bench", "b", "2").expect("INI");
    assert_eq!(added, "[bench]\na = 1\nb = 2\n\n[other]\n");
}

#[test]
fn s08_12_removed_lines() {
    assert!(lines::removed("a\nb\n", "a\nb\n").is_empty());
    assert_eq!(lines::removed("a\nb\nc\n", "a\nB\nc\n"), ["b"]);
    assert_eq!(lines::removed("a\nb\nc\nd\n", "a\nd\n"), ["b", "c"]);
    assert!(lines::removed("a\n", "a\nb\n").is_empty(), "only lines added");
}

#[test]
fn s08_12_hunks_name_both_sides() {
    assert_eq!(lines::hunks("a\nb\nc\n", "a\nX\nY\nc\n"), [(1..2, 1..3)]);
}

proptest! {
    /// A text against itself has no hunk; against the empty text, every line is removed.
    #[test]
    fn s08_12_diff_identities(text_lines in prop::collection::vec("[a-c]{0,3}", 0..8)) {
        let text: String = text_lines.iter().map(|l| format!("{l}\n")).collect();
        prop_assert!(lines::hunks(&text, &text).is_empty());
        prop_assert_eq!(lines::removed(&text, ""), text_lines.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

// ----- copies with texts replaced (06 Formats, "Runs": `copies`) -----

#[rstest]
#[case::text(b"a gitleaks:allow b\n".as_slice(), b"a gitleaks:off b\n".as_slice())]
#[case::not_utf8(b"\xc4\xe3 gitleaks:allow \xba\xc3\n".as_slice(), b"\xc4\xe3 gitleaks:off \xba\xc3\n".as_slice())]
#[case::overlapping(b"aaa".as_slice(), b"ba".as_slice())]
fn copy_replacing_replaces_on_bytes(#[case] content: &[u8], #[case] want: &[u8]) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (src, dst) = (dir.path().join("in"), dir.path().join("out/sub/in"));
    std::fs::write(&src, content).expect("write");
    let texts = [("gitleaks:allow", "gitleaks:off"), ("aa", "b")];
    forge_core::fs::copy_replacing(&src, &dst, texts).expect("copied");
    assert_eq!(std::fs::read(&dst).expect("read"), want);
}

// ----- notes (11 Formats `<note>`, 11.10) and text parts (09 Formats, "Responses") -----

#[test]
fn s11_a_note_has_one_json_form_read_back_whole() {
    use forge_core::ids::RuleId;
    use forge_core::output::{NextBy, Note, NoteKind};
    let rule = RuleId::parse("acme/no-todo").expect("a rule id");
    let note = Note::new(NoteKind::MissingTool, "skipped: gg is not installed").about(&rule).next(NextBy::Person, "x");
    let v = serde_json::to_value(&note).expect("a note is JSON");
    assert_eq!(
        v,
        json!({"kind": "missing-tool", "about": "acme/no-todo", "text": "skipped: gg is not installed", "next": {"by": "person", "say": "x"}})
    );
    assert_eq!(serde_json::from_value::<Note>(v).expect("read back"), note);
    let bare = serde_json::to_value(Note::new(NoteKind::Machine, "m")).expect("a note is JSON");
    assert_eq!(bare, json!({"kind": "machine", "about": null, "text": "m"}));
}

#[test]
fn s11_10_a_note_recorded_again_is_once_and_the_newest() {
    use forge_core::output::{Note, NoteKind, record};
    let mut notes = Vec::new();
    for text in ["a", "b", "a"] {
        record(&mut notes, Note::new(NoteKind::Machine, text));
    }
    let texts: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(texts, ["b", "a"]);
}

#[test]
fn s09_parts_are_joined_by_one_blank_line_blank_ones_dropped() {
    use forge_core::text::paragraphs;
    assert_eq!(paragraphs(["a", "  ", "b"]), Some("a\n\nb".to_owned()));
    assert_eq!(paragraphs(["", " \n"]), None);
}

// ----- state files, writes, locks and logs under the state and cache roots (12.44) -----

mod state {
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use forge_core::fs::{self, Lock, LockError, Mode};
    use forge_core::state::{StateError, StateFile};
    use forge_core::world::env::Env;
    use forge_core::world::home::Home;

    /// A home whose roots are under `dir`, its debug log `dir/debug.log`.
    fn home(dir: &Path) -> Home {
        let vars = [("FORGE_HOME", dir.join("cache")), ("FORGE_DEBUG", dir.join("debug.log"))];
        Home::from_env(&Env::from_vars(vars.map(|(k, v)| (k.into(), v.into_os_string())), None)).expect("a home")
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777
    }

    fn file(home: &Home) -> StateFile<BTreeMap<String, u32>> {
        StateFile::new(home, home.state_root().join("a/b/counts.json"))
    }

    #[test]
    fn s12_44_an_absent_state_file_holds_its_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(file(&home(dir.path())).read(), BTreeMap::new());
        assert!(!dir.path().join("debug.log").exists(), "an absent file is not told to the debug log");
    }

    #[test]
    fn s12_44_a_state_file_that_does_not_read_is_absent_and_told_to_the_debug_log() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        fs::write_atomic(f.path(), b"{\"x\": 1", Mode::Private).expect("written");
        assert_eq!(f.read(), BTreeMap::new());
        let log = std::fs::read_to_string(dir.path().join("debug.log")).expect("a debug line");
        let line: serde_json::Value = serde_json::from_str(log.trim()).expect("one JSON line");
        assert_eq!(line["state"], f.path().to_string_lossy().as_ref());
        assert!(line["unreadable"].as_str().is_some_and(|w| !w.is_empty()), "{line}");
        f.update(|m| m.insert("x".to_owned(), 1)).expect("rebuilt");
        assert_eq!(f.read(), BTreeMap::from([("x".to_owned(), 1)]));
    }

    #[test]
    fn s12_44_state_files_and_their_directories_are_private() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        f.write(&BTreeMap::from([("x".to_owned(), 1)])).expect("written");
        assert_eq!(mode(f.path()), 0o600);
        assert_eq!(mode(&Lock::file_of(f.path())), 0o600);
        for d in [home.state_root().join("a"), home.state_root().join("a/b")] {
            assert_eq!(mode(&d), 0o700, "{}", d.display());
        }
        let exe = home.cache_root().join("launch/t/run");
        fs::write_atomic(&exe, b"#!/bin/sh\n", Mode::PrivateExecutable).expect("written");
        assert_eq!(mode(&exe), 0o700);
        let log = home.state_root().join("x/y.log");
        fs::append(&log, &["one".to_owned()]).expect("appended");
        assert_eq!((mode(&log), mode(log.parent().expect("dir"))), (0o600, 0o700));
    }

    #[test]
    fn s12_44_forge_s_own_file_takes_the_place_of_a_link() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        let theirs = dir.path().join("theirs");
        std::fs::write(&theirs, "theirs").expect("a file");
        fs::symlink(f.path(), &theirs).expect("a link");
        f.write(&BTreeMap::from([("x".to_owned(), 1)])).expect("written");
        assert!(!f.path().is_symlink());
        assert_eq!(std::fs::read_to_string(&theirs).expect("the file"), "theirs");
    }

    #[test]
    fn s10_86_a_path_through_a_link_or_a_missing_directory_stays_inside() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("in")).expect("a directory");
        for (link, to) in [("up", ".."), ("near", "in/new.txt"), ("far", "no/../../x")] {
            fs::symlink(&root.join(link), Path::new(to)).expect("a link");
        }
        let inside = |rel: &str| fs::led_to_within(&root.join(rel), &root).is_ok();
        assert_eq!(["a/b", "near", "up/x", "far"].map(inside), [true, true, false, false]);
    }

    #[test]
    fn s12_44_updates_under_the_lock_never_lose_a_change() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        std::thread::scope(|s| {
            for t in 0..8 {
                let home = &home;
                s.spawn(move || {
                    for i in 0..10 {
                        file(home).update(|m| m.insert(format!("{t}-{i}"), i)).expect("updated");
                    }
                });
            }
        });
        assert_eq!(file(&home).read().len(), 80);
    }

    #[test]
    fn s12_44_a_lock_held_past_the_wait_is_locked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home).waiting(Duration::from_millis(100));
        let held = Lock::of(f.path(), Duration::ZERO).expect("taken");
        let began = Instant::now();
        assert!(matches!(Lock::of(f.path(), Duration::ZERO), Err(LockError::Locked { .. })));
        assert!(matches!(f.update(|_| ()), Err(StateError::Lock(LockError::Locked { .. }))));
        assert!(began.elapsed() >= Duration::from_millis(100), "the wait was not waited");
        drop(held);
        f.update(|m| m.insert("x".to_owned(), 1)).expect("free again");
    }

    #[test]
    fn s06_115_an_update_that_changes_nothing_writes_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        f.write(&BTreeMap::from([("x".to_owned(), 1)])).expect("written");
        let inode = |p: &std::path::Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).expect("meta"));
        let before = inode(f.path());
        f.update(|m| m.insert("x".to_owned(), 1)).expect("updated");
        assert_eq!(inode(f.path()), before, "an unchanged value was written again");
        f.update(|m| m.insert("x".to_owned(), 2)).expect("updated");
        assert_ne!(inode(f.path()), before, "a changed value was not written");
    }

    #[test]
    fn s12_44_a_private_directory_that_existed_is_made_private() {
        let dir = tempfile::tempdir().expect("tempdir");
        let open = dir.path().join("open");
        std::fs::create_dir(&open).expect("a directory");
        std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
        fs::private_dir(&open).expect("made private");
        assert_eq!(mode(&open), 0o700);
    }

    #[test]
    fn s12_44_a_removed_state_file_leaves_no_lock_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        f.write(&BTreeMap::from([("x".to_owned(), 1)])).expect("written");
        f.remove();
        assert!(!f.path().exists() && !Lock::file_of(f.path()).exists());
    }

    #[test]
    fn s12_44_take_reads_and_removes_under_the_lock() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = home(dir.path());
        let f = file(&home);
        f.write(&BTreeMap::from([("x".to_owned(), 1)])).expect("written");
        assert_eq!(f.take().expect("taken").len(), 1);
        assert!(!f.path().exists());
        assert_eq!(f.take().expect("taken again").len(), 0);
    }

    #[test]
    fn s12_44_lines_appended_at_once_stay_whole() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log: PathBuf = dir.path().join("logs/one.log");
        std::thread::scope(|s| {
            for t in 0..8 {
                let log = &log;
                s.spawn(move || {
                    for i in 0..50 {
                        let line = format!("{t}-{i}-{}", "x".repeat(2000));
                        fs::append(log, &[line]).expect("appended");
                    }
                });
            }
        });
        let text = std::fs::read_to_string(&log).expect("the log");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 400);
        assert!(lines.iter().all(|l| l.ends_with(&"x".repeat(2000)) && l.split('-').count() == 3), "a line was cut");
    }
}

// ----- .properties -----

#[rstest]
#[case::absent(
    "server.port=80",
    "spring.jpa.open-in-view",
    "false",
    Some("server.port=80\nspring.jpa.open-in-view=false\n")
)]
#[case::there("spring.jpa.open-in-view : true\n", "spring.jpa.open-in-view", "false", None)]
#[case::levels_below("a.b.c=1\n", "a.b", "2", None)]
#[case::escaped("", "a.\"b c\"", "x\\y", Some("a.b\\ c=x\\\\y\n"))]
fn s05_81_a_properties_file_gets_the_entry_it_lacks(
    #[case] text: &str,
    #[case] path: &str,
    #[case] value: &str,
    #[case] written: Option<&str>,
) {
    let with = properties::add(text, &keys(path), value);

    assert_eq!(with.as_deref(), written);
    if let Some(with) = with {
        assert_eq!(keys(path).get(&properties::parse(&with)), Some(&json!(value)));
    }
}

// ----- texts that know their lines -----

#[test]
fn s04_63_a_part_of_a_text_knows_the_line_of_the_file_it_comes_from() {
    let file = Traced::of("a\nbb\r\nccc\n\nd");
    assert_eq!([0, 1, 2, 6, 10, 11].map(|at| file.line_at(at)), [1, 1, 2, 3, 4, 5]);
    let part = file.part(3..11);
    assert_eq!((part.text.as_str(), part.line()), ("b\r\nccc\n\n", 2));
    let inner = part.part(4..6);
    assert_eq!((inner.text.as_str(), inner.line()), ("cc", 3), "a part of a part counts in the file");
    assert_eq!(Traced::of("").part(0..0).line(), 1);
}

#[test]
fn s04_63_a_text_keeps_the_lines_of_what_a_replacement_leaves() {
    let replaced = |pattern: &str, with: &str| {
        let replacement = Replacement::new(Pattern::new(pattern).expect("a pattern"), with.into());
        replacement.expect("a replacement").all(&Traced::of("one\n# two\n# three\nfour five\nsix"))
    };
    let at = |text: &Traced, word: &str| text.line_at(text.text.find(word).expect("the word"));
    let cut = replaced(r"(?m)^#.*\n", "");
    assert_eq!(cut.text, "one\nfour five\nsix");
    assert_eq!(["one", "four", "six"].map(|w| at(&cut, w)), [1, 4, 5]);
    let grown = replaced(r"(four) (five)", "$2\n$1\n");
    assert_eq!(["five", "four", "six"].map(|w| at(&grown, w)), [4, 4, 5], "what stands for a match is on its line");
    assert_eq!(replaced("seven", "x"), Traced::of("one\n# two\n# three\nfour five\nsix").part(0..31));
}

/// `tool-1.0/{README,tool}`, made by `xz -9e` 5.
const TAR_XZ: &[u8] =
    b"\xfd\x37\x7a\x58\x5a\x00\x00\x04\xe6\xd6\xb4\x46\x04\xc0\x9b\x01\x80\x1c\x21\x01\x1c\x00\x00\x00\x00\
    \x00\x00\x00\xd7\xdc\x42\x93\xe0\x0d\xff\x00\x93\x5d\x00\x3a\x1b\xec\xd8\x2d\x0d\x45\x7a\x19\x7b\x9a\
    \xfc\xbe\x1a\x7b\x74\xd2\xa2\xad\xd8\x2a\xbd\x96\x7f\xa5\x35\xfd\x95\x00\x5c\xff\x52\x6a\x21\x25\xd5\
    \xf8\x69\xea\x32\xb5\x3a\x6b\xca\xbf\x13\x88\x28\x18\x42\x54\x0c\x3d\x60\xe1\x71\x81\x27\x31\x5e\xd6\
    \xd6\xb7\xbb\xb4\x3f\x92\x58\xc5\xc5\x5d\x01\xf2\x0d\xab\xbf\x0b\xb7\xfa\xd1\xd6\x6e\x34\xcf\x7a\xe2\
    \xc6\x78\x4f\xd5\x98\x98\xee\xfc\xb5\x4a\x03\x21\x3e\xc4\x6a\x15\x21\xf6\x93\x0f\x83\xf2\x5a\x98\x3f\
    \x19\xab\xdf\x86\x44\x10\x1a\x88\x20\xdc\xc1\xa8\x92\xee\x01\x41\xee\x3c\x75\xc5\x39\xf7\x73\xe4\xf0\
    \xe2\xd5\x3e\xa1\x6e\xd9\x48\xe5\x89\x41\x00\x00\x00\xa2\x06\xa4\x99\xfd\xae\x63\x4b\x00\x01\xb7\x01\
    \x80\x1c\x00\x00\x8f\x32\x9f\x01\xb1\xc4\x67\xfb\x02\x00\x00\x00\x00\x04\x59\x5a";

/// The same, made by `zstd -19` 1.6.
const TAR_ZST: &[u8] =
    b"\x28\xb5\x2f\xfd\x64\x00\x0d\x7d\x04\x00\x22\xc6\x14\x17\x60\x57\x1b\xd7\x5f\xbf\x78\x02\xaf\x2f\x2b\
    \x94\x34\xe2\xea\x1d\x3b\x2e\x0d\x02\x34\x2e\x03\x59\x41\xce\x03\xa0\xab\x51\x51\xd3\x02\x41\x1d\x17\
    \x88\x08\xbc\x29\x1f\xe6\x59\x4f\x64\x5e\x55\x66\x23\x51\x90\x23\x59\xf0\x47\x8b\xc1\xae\x0c\x3b\xb1\
    \x1d\x5f\x9f\xc5\x77\x8d\x65\xdd\xd6\x3c\x66\xb7\xfb\x8f\xed\x84\x0e\x52\x55\x61\x01\x16\x20\x10\x6b\
    \x16\x17\x78\xf1\x59\x05\xf6\x0f\x88\x02\x09\xac\x75\x8c\xda\x32\xb7\xe9\xb2\x19\xcb\x06\x88\x16\xe8\
    \x51\x0f\x58\xd5\x20\x57\x38\xca\xb3\x06\x28\x80\x74\x14\x80\x23\x80\xa5\x13\x48\x4d\x01\x40\xf0\x3a\
    \x37\x71\x24\xb8\x26\xfa\x1b";

#[rstest]
#[case::xz("tool-1.0.tar.xz", TAR_XZ)]
#[case::zstd("tool-1.0.tar.zst", TAR_ZST)]
fn s06_88_b_a_tarball_is_unpacked_whatever_compresses_it(#[case] name: &str, #[case] bytes: &[u8]) {
    let dir = tempfile::tempdir().expect("a directory");
    let asset = dir.path().join(name);
    std::fs::write(&asset, bytes).expect("written");
    extract(&asset, name, &["tool"], dir.path()).expect("unpacked");
    assert_eq!(std::fs::read(dir.path().join("tool")).expect("the executable"), b"#!/bin/sh\necho tool\n");
    std::fs::write(&asset, &bytes[..bytes.len() / 2]).expect("cut short");
    let cut = extract(&asset, name, &["tool"], dir.path());
    assert!(matches!(cut, Err(ArchiveError::Io(_) | ArchiveError::Missing(_))), "{cut:?}");
}

/// `pzstd` writes frames one after the other, each after one that decoders skip.
#[test]
fn s06_88_c_every_frame_of_a_zstd_tarball_is_read() {
    let mut tar = Vec::new();
    let mut whole = ruzstd::decoding::StreamingDecoder::new(TAR_ZST).expect("a frame");
    std::io::Read::read_to_end(&mut whole, &mut tar).expect("the tarball");
    let frame = |part: &[u8]| {
        let skipped: &[u8] = b"\x50\x2a\x4d\x18\x04\0\0\0size";
        [skipped, &ruzstd::encoding::compress_to_vec(part, ruzstd::encoding::CompressionLevel::Fastest)].concat()
    };
    let (first, rest) = tar.split_at(700);
    let dir = tempfile::tempdir().expect("a directory");
    let asset = dir.path().join("tool.tar.zst");
    std::fs::write(&asset, [frame(first), frame(rest)].concat()).expect("written");
    extract(&asset, "tool.tar.zst", &["tool"], dir.path()).expect("unpacked");
    assert_eq!(std::fs::read(dir.path().join("tool")).expect("the executable"), b"#!/bin/sh\necho tool\n");
    // the checksum at the end of the last frame is another content's
    let mut other = [frame(first), frame(rest)].concat();
    let last = other.last_mut().expect("a byte");
    *last = !*last;
    std::fs::write(&asset, other).expect("written");
    let wrong = extract(&asset, "tool.tar.zst", &["tool"], dir.path());
    assert!(matches!(wrong, Err(ArchiveError::Io(_))), "{wrong:?}");
}

/// The parts of a gzipped file are one file, as `gzip -d` reads them; a name that says an archive no part of Forge
/// unpacks is no executable.
#[test]
fn s06_88_d_an_asset_is_read_whole_or_refused() {
    let dir = tempfile::tempdir().expect("a directory");
    let asset = dir.path().join("tool.gz");
    let gz = |part: &[u8]| {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut gz, part).expect("compressed");
        gz.finish().expect("compressed")
    };
    std::fs::write(&asset, [gz(b"#!/bin/sh\n"), gz(b"echo tool\n")].concat()).expect("written");
    extract(&asset, "tool.gz", &["tool"], dir.path()).expect("unpacked");
    assert_eq!(std::fs::read(dir.path().join("tool")).expect("the executable"), b"#!/bin/sh\necho tool\n");
    assert!(!is_read("tool-1.2.tar.bz2") && is_read("tool-1.2") && is_read("tool.txz"));
    let refused = extract(&asset, "tool.7z", &["tool"], dir.path());
    assert!(matches!(refused, Err(ArchiveError::Form(_))), "{refused:?}");
}

/// A tarball ends where its archive does, not where its compressed file does: what is cut or added after it is seen.
#[rstest]
#[case::xz("tool.tar.xz")]
#[case::gzip("tool.tar.gz")]
fn s06_88_e_a_tarball_is_read_to_the_end_of_its_file(#[case] name: &str) {
    let bytes = if name.ends_with("xz") {
        TAR_XZ.to_vec()
    } else {
        let mut tar = lzma_rust2::XzReader::new(TAR_XZ, true);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::copy(&mut tar, &mut gz).expect("compressed");
        gz.finish().expect("compressed")
    };
    let dir = tempfile::tempdir().expect("a directory");
    let asset = dir.path().join(name);
    let unpacked = |bytes: &[u8]| {
        std::fs::write(&asset, bytes).expect("written");
        extract(&asset, name, &["tool"], dir.path())
    };
    unpacked(&bytes).expect("unpacked");
    for wrong in [unpacked(&bytes[..bytes.len() - 8]), unpacked(&[&bytes[..], b"not of it"].concat())] {
        assert!(matches!(wrong, Err(ArchiveError::Io(_))), "{wrong:?}");
    }
}

/// Where a file would be written is its folder and its name, whatever a link there names (06.89).
#[test]
fn s06_89_a_place_is_known_without_following_the_link_at_its_end() {
    let dir = tempfile::tempdir().expect("a directory");
    let at = |path: &str| dir.path().join(path);
    std::fs::create_dir_all(at("lib")).expect("made");
    std::fs::create_dir_all(at("bin")).expect("made");
    std::fs::write(at("lib/x"), "x").expect("written");
    std::fs::write(at("lib/y"), "y").expect("written");
    std::os::unix::fs::symlink("../lib/x", at("bin/x")).expect("linked");
    std::fs::hard_link(at("lib/y"), at("bin/y")).expect("linked");
    std::os::unix::fs::symlink("bin", at("programs")).expect("linked");
    assert!(!is_same_place(&at("lib/x"), &at("bin/x")) && !is_same_place(&at("lib/y"), &at("bin/y")));
    for same in ["bin/x", "./bin/x", "lib/../bin/x", "programs/x"] {
        assert!(is_same_place(&at(same), &at("bin/x")), "{same}");
    }
    assert!(!is_same_place(&at("bin/none"), &at("bin/none")), "nothing is there");
}

#[test]
fn s06_76_h_utf8_is_one_name_of_utf_8() {
    for name in ["UTF-8", "utf8", "UTF8"] {
        let text = format!("<?xml version=\"1.0\" encoding=\"{name}\"?><a b=\"\u{fffd}\"/>");
        assert_eq!(xml::parse(&text), Ok(json!({"a": {"@b": "\u{fffd}"}})));
    }
}

#[test]
fn s06_88_a_gzipped_executable_is_unpacked_under_its_name() {
    let dir = tempfile::tempdir().expect("a directory");
    let asset = dir.path().join("tool-aarch64.gz");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut gz, b"#!/bin/sh\n").expect("compressed");
    std::fs::write(&asset, gz.finish().expect("compressed")).expect("written");
    let kind = "tool-aarch64.gz";
    extract(&asset, kind, &["tool"], dir.path()).expect("unpacked");
    assert_eq!(std::fs::read(dir.path().join("tool")).expect("the executable"), b"#!/bin/sh\n");
    let two = extract(&asset, kind, &["tool", "other"], dir.path());
    assert!(matches!(two, Err(ArchiveError::NotAnArchive(2))), "{two:?}");
}
