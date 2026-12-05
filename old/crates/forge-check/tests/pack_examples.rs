//! The packs' ast-grep and grep examples as golden tests, through `forge_check::examples` (what
//! `forge test` runs): every `match` example must match and every `no_match` example must not.
//! A rule with a `where` (types engine) only proves its `match` examples here.

use forge_check::examples;
use forge_check::scope::Roles;
use forge_core::examples::{ExampleResult, ExampleVerdict};
use forge_packs::model::Rule;

fn rules() -> Vec<Rule> {
    let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs load");
    set.packs.values().flat_map(|p| p.rules.clone()).collect()
}

/// The rules that ran, the examples that ran, and the failures.
fn tally(results: impl Iterator<Item = Vec<ExampleResult>>) -> (usize, usize, Vec<String>) {
    let (mut rules_n, mut examples, mut failures) = (0, 0, Vec::new());
    for rs in results {
        if rs.is_empty() {
            continue;
        }
        rules_n += 1;
        for r in rs {
            match &r.verdict {
                ExampleVerdict::Pass => examples += 1,
                ExampleVerdict::Fail { why } => {
                    examples += 1;
                    failures.push(format!("{}: {why}", r.label()));
                }
                ExampleVerdict::Skip { .. } => {}
            }
        }
    }
    (rules_n, examples, failures)
}

#[test]
fn ast_grep_examples() {
    let roles = Roles::defaults();
    let all = rules();
    let (rules_n, examples, failures) = tally(all.iter().map(|r| examples::ast_grep(r, &roles)));
    eprintln!("ast-grep: {rules_n} rules, {examples} examples");
    assert!(rules_n > 250, "{rules_n} ast-grep rules");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn grep_examples() {
    let roles = Roles::defaults();
    let all = rules();
    let (rules_n, examples, failures) = tally(all.iter().map(|r| examples::grep(r, &roles)));
    eprintln!("grep: {rules_n} rules, {examples} examples");
    assert!(rules_n > 40);
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Every built-in tool target's snippet reaches Forge's file of the tool's settings (§11.1): the
/// merge skips a snippet it cannot parse, so a broken one would leave its rule unenforced without
/// a word. A ruff snippet selects the code its rule expects.
#[test]
fn tool_snippets_reach_forges_files() {
    use forge_packs::adapter::ConfigFormat;
    use forge_packs::model::Target;
    let mut checked = 0;
    for rule in rules() {
        for t in &rule.enforce {
            let Target::Tool(t) = t else { continue };
            let a = forge_check::adapters::Adapter::builtin(&t.tool).unwrap();
            let fc = a
                .forge_config
                .as_ref()
                .unwrap_or_else(|| panic!("{}: {} has no forge_config", rule.id, t.tool));
            match fc.format {
                ConfigFormat::Toml => {
                    let table = fc.table.as_deref().unwrap();
                    let text =
                        forge_check::tool_settings::toml_file(table, None, [t.snippet.as_str()])
                            .unwrap_or_else(|| {
                                panic!("{}: its snippet gives no settings: {}", rule.id, t.snippet)
                            });
                    if t.tool == "ruff" {
                        let config: toml::Table = text.parse().unwrap();
                        let codes: Vec<&str> = ["select", "extend-select"]
                            .iter()
                            .filter_map(|k| config.get("lint")?.get(k)?.as_array())
                            .flatten()
                            .filter_map(|v| v.as_str())
                            .collect();
                        assert!(
                            codes.iter().any(|c| t.expects.starts_with(c)),
                            "{}: its snippet does not select {} (got {codes:?}): {}",
                            rule.id,
                            t.expects,
                            t.snippet
                        );
                    }
                }
                ConfigFormat::Json | ConfigFormat::EslintFlat => {
                    let o = forge_check::tool_settings::json_object(None, [t.snippet.as_str()]);
                    assert!(
                        !o.is_empty(),
                        "{}: its snippet is not JSON members: {}",
                        rule.id,
                        t.snippet
                    );
                }
            }
            checked += 1;
        }
    }
    assert!(checked > 150, "{checked} tool targets");
}
