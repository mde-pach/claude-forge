//! Every permission target's examples (`Tool(path)`) are matched the way Claude Code reads the
//! rule (`forge_packs::permission`): each `match` example by one of the rule's file-tool
//! targets, no `no_match` example by any. A target the hook decides (`via: hook`) is decided by
//! this same matcher, so its examples are what the agent gets refused.

use std::path::Path;

use forge_packs::model::{Example, Target};
use forge_packs::permission::{Call, FileRule, example_call};

#[test]
fn permission_targets_pass_their_examples() {
    let set = forge_packs::load_builtin(forge_packs::Options::default()).unwrap();
    let root = Path::new("/repo");
    let home = Path::new("/home/u");
    let mut failures = Vec::new();
    let mut checked = 0;
    for rule in set.packs.values().flat_map(|p| p.rules.iter()) {
        let file_rules: Vec<FileRule> = rule
            .enforce
            .iter()
            .filter_map(|t| match t {
                Target::Permission(p) => FileRule::parse(&p.rule),
                _ => None,
            })
            .collect();
        if file_rules.is_empty() {
            continue;
        }
        let Some(ex) = &rule.examples else { continue };
        for (want, list) in [(true, &ex.match_), (false, &ex.no_match)] {
            for e in list.iter().flatten() {
                let Example::Code(s) = e else { continue };
                let Some((tool, path)) = example_call(s) else {
                    failures.push(format!("{}: {s:?} is not Tool(path)", rule.id));
                    continue;
                };
                let path = match path.strip_prefix("~/") {
                    Some(rest) => home.join(rest).to_string_lossy().into_owned(),
                    None => path,
                };
                let call = Call {
                    tool: &tool,
                    path: &path,
                };
                let got = file_rules.iter().any(|r| r.matches(call, root, Some(home)));
                checked += 1;
                if got != want {
                    failures.push(format!(
                        "{}: {s:?} {}",
                        rule.id,
                        if want { "not matched" } else { "matched" }
                    ));
                }
            }
        }
    }
    assert!(checked > 50, "{checked}");
    assert!(failures.is_empty(), "{failures:#?}");
}
