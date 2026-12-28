//! What two bundled files both say, in the forms each needs.

use std::collections::BTreeSet;

use forge_packs::ids::RoleName;
use forge_test_packs::{Load, registry};

/// The names of locks a policy looks for in a script's text, which a role cannot say, are the role's.
#[test]
fn the_lock_policy_of_scripts_names_the_lock_files() {
    let catalog = Load::new().catalog_with(&registry()).unwrap_or_else(|e| panic!("{e:#?}"));
    let role = RoleName::parse("lockfiles").ok().and_then(|n| catalog.role(&n)).expect("the role");
    let locks: BTreeSet<String> = role.files.entries().iter().map(|e| e.glob.to_string()).collect();

    let path = format!("{}/../../packs/safety/policies/lockfile-bash-write.yaml", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("the policy");
    let by_bash = forge_core::yaml::parse_strict(&text).expect("YAML");
    let names = by_bash["let"]["lock"].as_str().expect("the names").replace("bun\\.lockb?", "bun\\.lock|bun\\.lockb");
    let names = names.replace("[^./]+", "*");
    let by_bash: BTreeSet<String> = names.split('|').map(|n| format!("**/{}", n.replace('\\', ""))).collect();
    assert_eq!(by_bash, locks);
}
