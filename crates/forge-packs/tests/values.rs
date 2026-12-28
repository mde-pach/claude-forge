//! The compiled values of pack data, read from their texts.

use forge_core::hash::Sha256Hex;
use forge_core::keypath::Segments;
use forge_core::lines::Traced;
use forge_core::version::Version;
use forge_packs::FileTree;
use forge_packs::model::environment::{ManifestSays, PackageManifest};
use forge_packs::model::guard::Wild;
use forge_packs::model::permission::{FileTool, PathStart, PermissionRule, RuleTool, Spec};
use forge_packs::model::steps::{self, End, Part, Step};
use forge_packs::model::values::DataFormat;

fn read(text: &str) -> PermissionRule {
    let rule = PermissionRule::parse(text).expect("a permission rule");
    assert_eq!(rule.to_string(), text, "a rule is shown as written");
    rule
}

#[test]
fn s04_96_a_permission_rule_is_read_once() {
    assert_eq!((read("Read").tool(), read("Edit()").spec()), (&RuleTool::File(FileTool::Read), &Spec::Any));
    assert_eq!(read("mcp__db__query").tool(), &RuleTool::Named(Wild::new("mcp__db__query")));
    assert_eq!(read("Bash(git push:*)").spec(), &Spec::Prefix(vec!["git".into(), "push".into()]));
    assert_eq!(read("WebFetch(domain:a.org)").spec(), &Spec::Exact("domain:a.org".into()));
    let anchor = |text| match read(text).spec() {
        Spec::Path(anchor, glob) => (*anchor, glob.as_str().to_owned()),
        other => panic!("{text} is no path rule: {other:?}"),
    };
    assert_eq!(anchor("Read(**/.env)"), (PathStart::Anywhere, "**/.env".into()));
    assert_eq!(anchor("Read(/a/*)"), (PathStart::Root, "a/*".into()));
    assert_eq!(anchor("Read(~/.ssh/**)"), (PathStart::Home, ".ssh/**".into()));
    assert_eq!(anchor("Read(//etc/*)"), (PathStart::Absolute, "etc/*".into()));
}

#[test]
fn s04_96_what_is_no_permission_rule_is_refused() {
    for text in ["", "Bash(git", "Two words", "Read(a[b)"] {
        assert!(PermissionRule::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn s06_15_an_installed_manifest_is_another_packages_or_the_packages_at_a_version_or_none() {
    let installed = PackageManifest { file: "package.json".into(), format: DataFormat::Jsonc };
    let says = |text: &str| installed.read(text, "typescript");
    assert_eq!(says(r#"{"name": "app", "version": "1.0.0"}"#), ManifestSays::Other);
    assert_eq!(says("not json"), ManifestSays::Other);
    let version = Version::parse("5.4.0").expect("a version");
    assert_eq!(says(r#"{"name": "typescript", "version": "5.4"}"#), ManifestSays::Version(version));
    assert_eq!(says(r#"{"name": "typescript", "version": "next"}"#), ManifestSays::Unreadable);
    assert_eq!(says(r#"{"name": "typescript"}"#), ManifestSays::Unreadable);
}

#[test]
fn s03_59_properties_are_read_as_java_does_and_dots_join_levels() {
    let text = "# a comment\n! another\na.b = one\na.c: two\na.d three\ne.f=1\\\n  ,2\nurl=http://x:1/a=b\nk\\:1=v\nx=1\nx.y=2\n";

    let read = DataFormat::Properties.parse(text).expect("properties");

    let want = serde_json::json!({
        "a": {"b": "one", "c": "two", "d": "three"},
        "e": {"f": "1,2"},
        "url": "http://x:1/a=b",
        "k:1": "v",
        "x": {"": "1", "y": "2"},
    });
    assert_eq!(read, want);
    let line = |path: &[&str]| DataFormat::Properties.line_of(text, &Segments::new(path.iter().copied()));
    assert_eq!(
        (line(&["a", "c"]), line(&["x", ""]), line(&["x", "y"]), line(&["a"])),
        (Some(4), Some(10), Some(11), None)
    );
}

#[test]
fn s03_59_c_xml_is_read_as_a_tree() {
    let text = "<?xml version=\"1.0\"?>\n<!DOCTYPE Project>\n<Project xmlns=\"urn:x\" Sdk=\"Web\">\n  <ItemGroup>\n    <PackageReference Include=\"A\" Version=\"1.2\" />\n    <!-- none -->\n    <PackageReference Include=\"B\">\n      <Version> 3 </Version>\n    </PackageReference>\n  </ItemGroup>\n</Project>\n";

    let read = DataFormat::Xml.parse(text).expect("XML");

    let packages = serde_json::json!([
        {"@Include": "A", "@Version": "1.2"}, {"@Include": "B", "Version": [{"#text": "3"}]}
    ]);
    assert_eq!(read, serde_json::json!({"Project": {"@Sdk": "Web", "ItemGroup": [{"PackageReference": packages}]}}));
    let line = |path: &[&str]| DataFormat::Xml.line_of(text, &Segments::new(path.iter().copied()));
    assert_eq!(line(&["Project"]), Some(3));
    assert_eq!(line(&["Project", "ItemGroup", "0", "PackageReference", "0", "@Version"]), Some(5));
    assert_eq!(line(&["Project", "ItemGroup", "0", "PackageReference", "1", "Version", "0", "#text"]), Some(8));
    assert_eq!(line(&["Project", "PropertyGroup"]), None);
    let why = DataFormat::Xml.parse("<a>\n<b></a>").expect_err("a tag is not closed");
    assert!(why.contains("2:"), "{why}");
}

/// serde_json's own name for a raw value is a key like another, and a text nested too deep is refused.
#[test]
fn s03_59_d_a_nested_key_of_the_json_library_is_a_key_like_another() {
    let nested = |levels: usize| {
        let open = r#"{"$serde_json::private::RawValue":"#;
        format!("{}\"1,2\"{}", open.repeat(levels), "}".repeat(levels))
    };
    for format in [DataFormat::Json, DataFormat::Jsonc] {
        let read = format.parse(&nested(2)).expect("JSON");

        let key = "$serde_json::private::RawValue";
        assert_eq!(read, serde_json::json!({key: {key: "1,2"}}));
        assert!(format.parse(&nested(100_000)).is_err());
    }
}

#[test]
fn s03_59_b_dotted_yaml_joins_levels_however_they_are_written() {
    let text = "spring:\n  jpa.show-sql: true\n  jpa:\n    hibernate.ddl-auto: update\nspring.main.lazy: 1\n";

    let read = DataFormat::DottedYaml.parse(text).expect("YAML");

    let jpa = serde_json::json!({"show-sql": true, "hibernate": {"ddl-auto": "update"}});
    assert_eq!(read, serde_json::json!({"spring": {"jpa": jpa, "main": {"lazy": 1}}}));
    let line = |path: &[&str]| DataFormat::DottedYaml.line_of(text, &Segments::new(path.iter().copied()));
    assert_eq!(line(&["spring", "jpa", "hibernate", "ddl-auto"]), Some(4));
    assert_eq!(line(&["spring", "main", "lazy"]), Some(5));
}

#[test]
fn the_bundled_digest_covers_every_bundled_file() {
    let files = FileTree::bundled().digest();
    assert_eq!(FileTree::BUNDLED_DIGEST, Sha256Hex::of_bytes(files.as_bytes()).as_str());
}

fn step(written: serde_json::Value) -> Step {
    serde_json::from_value(written).expect("a step")
}

fn part(written: serde_json::Value) -> Part {
    serde_json::from_value(written).expect("a part")
}

#[test]
fn s04_57_a_part_of_a_text_ends_through_until_or_balance() {
    let lines = ["a (", "b", ") c", "a", "", "a (c)", "d"];
    let ranges = |written| part(written).ranges(&lines);
    assert_eq!(ranges(serde_json::json!({"from": "^a", "through": "c"})), [0..3, 3..6]);
    assert_eq!(ranges(serde_json::json!({"from": "^a", "until": "^(a|$)"})), [0..3, 3..4, 5..7]);
    assert_eq!(ranges(serde_json::json!({"from": "^a", "balance": "()"})), [0..3, 3..4, 5..6]);
    let open = ranges(serde_json::json!({"from": "^b", "through": "z"}));
    assert_eq!(open.first(), Some(&(1..7)), "else at the text's end");
    let one_line = Part { end: End::Line, ..part(serde_json::json!({"from": "^a", "until": "x"})) };
    assert_eq!(one_line.ranges(&lines), [0..1, 3..4, 5..6]);
}

#[test]
fn s04_63_steps_keep_the_line_each_value_comes_from() {
    let text = Traced::of("x = 1\nclass A:\n  # B\n  t = 'C'\n\nclass D:\n  t = 'E'\nend\n");
    let class = Step::Part(part(serde_json::json!({"from": "^class", "until": r"^[^ \t#]"})));
    let read = |steps: &[Step]| -> Vec<Option<(String, u32)>> {
        steps::run(steps, text.clone()).into_iter().map(|v| v.map(|v| (v.text.clone(), v.line()))).collect()
    };
    let found = |text: &str, line| Some((text.to_owned(), line));
    let word = step(serde_json::json!({"capture": "'(.)'"}));
    assert_eq!(read(&[class.clone(), word.clone()]), [found("C", 4), found("E", 7)]);
    let uncommented = step(serde_json::json!({"replace": [r"(?m)^\s*#.*\n", ""]}));
    assert_eq!(read(&[class.clone(), uncommented, word.clone()]), [found("C", 4), found("E", 7)]);
    let kept = step(serde_json::json!({"keep": "D"}));
    assert_eq!(read(&[class, kept, word]), [None, found("E", 7)], "what `keep` refuses stays known");
}
