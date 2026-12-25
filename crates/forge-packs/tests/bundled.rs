//! What two bundled files both say, in the forms each needs.

use std::collections::BTreeSet;

use forge_packs::ids::RoleName;
use forge_test_packs::{Load, registry};

/// The guard's lists of lock files are the role's: a policy names files outside the repository too, and names in a
/// script's text, which a role does not.
#[test]
fn the_lock_policies_name_the_lock_files() {
    let catalog = Load::new().catalog_with(&registry()).unwrap_or_else(|e| panic!("{e:#?}"));
    let role = RoleName::parse("lockfiles").ok().and_then(|n| catalog.role(&n)).expect("the role");
    let locks: BTreeSet<String> = role.files.entries().iter().map(|e| e.glob.to_string()).collect();

    let read = |name: &str| {
        let path = format!("{}/../../packs/safety/policies/{name}.yaml", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).expect("the policy");
        forge_core::yaml::parse_strict(&text).expect("YAML")
    };
    let by_hand = read("lockfile-hand-edit");
    let by_hand: BTreeSet<String> = by_hand["deny"]["edit"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| g.as_str().map(str::to_owned))
        .collect();
    assert_eq!(by_hand, locks);

    let by_bash = read("lockfile-bash-write");
    let names = by_bash["let"]["lock"].as_str().expect("the names").replace("bun\\.lockb?", "bun\\.lock|bun\\.lockb");
    let by_bash: BTreeSet<String> = names.split('|').map(|n| format!("**/{}", n.replace('\\', ""))).collect();
    assert_eq!(by_bash, locks);
}
