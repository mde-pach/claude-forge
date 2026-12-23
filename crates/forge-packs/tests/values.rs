//! The compiled values of pack data, read from their texts.

use forge_core::hash::Sha256Hex;
use forge_packs::FileTree;
use forge_packs::model::permission::{Anchor, FileTool, PermissionRule, RuleTool, Spec};

fn read(text: &str) -> PermissionRule {
    let rule = PermissionRule::parse(text).expect("a permission rule");
    assert_eq!(rule.to_string(), text, "a rule is shown as written");
    rule
}

#[test]
fn s04_96_a_permission_rule_is_read_once() {
    assert_eq!((read("Read").tool(), read("Edit()").spec()), (&RuleTool::File(FileTool::Read), &Spec::Any));
    assert_eq!(read("mcp__db__query").tool(), &RuleTool::Named("mcp__db__query".into()));
    assert_eq!(read("Bash(git push:*)").spec(), &Spec::Prefix(vec!["git".into(), "push".into()]));
    assert_eq!(read("WebFetch(domain:a.org)").spec(), &Spec::Exact("domain:a.org".into()));
    let anchor = |text| match read(text).spec() {
        Spec::Path(anchor, glob) => (*anchor, glob.as_str().to_owned()),
        other => panic!("{text} is no path rule: {other:?}"),
    };
    assert_eq!(anchor("Read(**/.env)"), (Anchor::Anywhere, "**/.env".into()));
    assert_eq!(anchor("Read(/a/*)"), (Anchor::Root, "a/*".into()));
    assert_eq!(anchor("Read(~/.ssh/**)"), (Anchor::Home, ".ssh/**".into()));
    assert_eq!(anchor("Read(//etc/*)"), (Anchor::Absolute, "etc/*".into()));
}

#[test]
fn s04_96_what_is_no_permission_rule_is_refused() {
    for text in ["", "Bash(git", "Two words", "Read(a[b)"] {
        assert!(PermissionRule::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn the_bundled_digest_covers_every_bundled_file() {
    let files = FileTree::bundled().digest();
    assert_eq!(FileTree::BUNDLED_DIGEST, Sha256Hex::of_bytes(files.as_bytes()).as_str());
}
