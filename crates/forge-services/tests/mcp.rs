//! The `.mcp.json` entry of an MCP server (10.32). A project cannot declare one, and the bundled one sets its home only, so
//! this is of a bundled tool given more.

use forge_core::template::Template;
use forge_packs::model::support::EnvHole;
use forge_services::mcp;
use forge_test_packs::Load;
use serde_json::json;

#[test]
fn s10_32_b_an_entry_sets_the_tools_variables_but_none_naming_its_home() {
    let catalog = Load::new().catalog().unwrap_or_else(|issues| panic!("{issues}"));
    let mut serena = catalog.tools().find(|t| t.id.as_str() == "serena").cloned().expect("serena");
    let without = mcp::entry(&serena, &catalog);
    assert!(serena.env.contains_key("SERENA_HOME"), "{:?}", serena.env);
    assert_eq!(without.get("env"), None, "{without}");

    let value = |text: &str| Some(Template::<EnvHole>::parse(text).expect("a value"));
    let more =
        [("READ_ONLY", value("1")), ("TOKEN", value("${GG_TOKEN}")), ("LOGS", value("{home}/logs")), ("GONE", None)];
    serena.env.extend(more.map(|(name, value)| (name.to_owned(), value)));
    let entry = mcp::entry(&serena, &catalog);

    // a secret is written as the variable of each machine
    assert_eq!(entry["env"], json!({"READ_ONLY": "1", "TOKEN": "${GG_TOKEN}"}), "{entry}");
    assert_eq!(entry["args"], without["args"], "{entry}");
}
