//! The `.mcp.json` entry of an MCP server (10.32). A project cannot declare one, and no bundled one sets a variable, so
//! this is of a bundled tool given some.

use forge_services::mcp;
use forge_test_packs::Load;
use forge_tests::json;

#[test]
fn s10_32_b_an_entry_sets_the_tools_variables_but_not_its_home() {
    let catalog = Load::new().catalog().unwrap_or_else(|issues| panic!("{issues}"));
    let mut serena = catalog.tools().find(|t| t.id.as_str() == "serena").cloned().expect("serena");
    let without = mcp::entry(&serena, &catalog);
    assert_eq!(without.get("env"), None, "{without}");

    serena.env = [("READ_ONLY".to_owned(), Some("1".to_owned())), ("TAKEN_AWAY".to_owned(), None)].into();
    let entry = mcp::entry(&serena, &catalog);

    assert_eq!(entry["env"], json!({"READ_ONLY": "1"}), "{entry}");
    assert_eq!(entry["args"], without["args"], "{entry}");
}
