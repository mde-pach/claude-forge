//! Builtin data (§6.4): `<pack>/builtins/<name>.yaml`, merged by top-level key, a project's
//! `.forge/builtins/<name>.yaml` replacing keys.

use forge_packs::builtin_data;

#[test]
fn every_builtin_data_file_parses_and_no_key_is_two_packs() {
    let names = builtin_data::builtin_names();
    assert!(!names.is_empty());
    for n in names {
        let m = builtin_data::builtin(&n).unwrap_or_else(|e| panic!("{e}"));
        assert!(!m.is_empty(), "{n}: empty");
    }
}

#[test]
fn a_projects_builtin_data_replaces_keys() {
    let name = builtin_data::builtin_names()
        .into_iter()
        .next()
        .expect("some builtin data");
    let builtin = builtin_data::builtin(&name).unwrap();
    let key = builtin.keys().next().unwrap().clone();
    let dir = tempfile::tempdir().unwrap();
    let local = dir.path().join(builtin_data::LOCAL_DIR);
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(
        local.join(format!("{name}.yaml")),
        format!("{key}: replaced\nadded-here: [1]\n"),
    )
    .unwrap();
    let m = builtin_data::of(&name, Some(dir.path())).unwrap();
    assert_eq!(m[&key], "replaced");
    assert_eq!(m["added-here"], serde_json::json!([1]));
    assert_eq!(m.len(), builtin.len() + 1);
    std::fs::write(local.join(format!("{name}.yaml")), "- not a map\n").unwrap();
    assert!(builtin_data::of(&name, Some(dir.path())).is_err());
}
