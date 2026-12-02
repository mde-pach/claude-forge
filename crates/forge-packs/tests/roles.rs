//! §15.4 File roles as pack data: `<pack>/roles/<name>.yaml`, `.forge/roles/<name>.yaml`, the
//! built-in roles.

use std::path::Path;

use forge_packs::loader::{self, Place};
use forge_packs::roles::{builtin, default_patterns};
use forge_packs::tree::Disk;
use forge_packs::{ErrorKind, LoadError, Options, Origin, PackSource};

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn tree(files: &[(&str, &str)]) -> Result<forge_packs::Loaded, LoadError> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let disk = Disk(dir.path().to_path_buf());
    loader::load_packs(&Place {
        tree: &disk,
        prefix: "",
        shown: "",
        source: PackSource::Local,
    })
}

fn load(files: &[(&str, &str)]) -> Result<forge_packs::PackSet, LoadError> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    forge_packs::load(Some(dir.path()), Options::default())
}

const PACK_A: &str = "id: a\ndescription: A.\nlevel: project\n";
const PACK_B: &str = "id: b\ndescription: B.\nlevel: project\n";
const ROLE_X: &str = "name: x-files\ndescription: x files\ndefault: [\"x/**\"]\n";
const RULE_ON_X: &str = "id: local/no-x\ndescription: No x.\nscope: {language: any, files: [\"@x-files\"]}\nenforce:\n  - target: grep\n    mode: forbid\n    pattern: \"xx\"\n";

#[test]
fn the_built_in_roles_are_pack_data() {
    let roles = builtin();
    assert_eq!(roles.len(), 64);
    let placed = |name: &str| roles[name].pack.clone();
    assert_eq!(placed("python-tests"), "python/pytest");
    assert_eq!(placed("alembic-migrations"), "python/sqlalchemy/alembic");
    assert_eq!(placed("env-files"), "code");
    assert_eq!(placed("wrangler-types"), "typescript/cloudflare-workers");
    for (name, r) in roles {
        assert_eq!(&r.name, name);
        assert_eq!(r.file, format!("{}/roles/{name}.yaml", r.pack));
        assert!(!r.description.is_empty(), "{name}");
    }
    assert_eq!(
        default_patterns(roles, "env-files"),
        [
            "**/.env",
            "**/.env.*",
            "!**/.env.example",
            "!**/.env.sample",
            "!**/.env.template",
            "!**/.env.dist",
            "!**/.env.*.example",
            "!**/.env.*.sample",
            "!**/.env.*.template",
            "!**/.env.*.dist"
        ]
    );
    // every pack's roles are known, active or not: the pack set carries them all
    let set = forge_packs::load_builtin(Options::default()).unwrap();
    assert_eq!(&set.roles, roles);
}

#[test]
fn a_pack_role_is_named_by_its_file_and_names_are_global() {
    let loaded = tree(&[
        ("a/pack.yaml", PACK_A),
        ("a/roles/x-files.yaml", ROLE_X),
        ("a/roles/notes.txt", "not a role"),
    ])
    .unwrap();
    assert_eq!(loaded.roles.len(), 1);
    assert_eq!(loaded.roles[0].pack, "a");
    assert_eq!(loaded.roles[0].origin, Origin::Pack);
    assert_eq!(
        loaded.packs.len(),
        1,
        "roles/ is reserved, not a child pack"
    );

    let e = tree(&[("a/pack.yaml", PACK_A), ("a/roles/y-files.yaml", ROLE_X)]).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
    assert!(e.to_string().contains("name must be \"y-files\""), "{e}");

    // the same name in two packs
    let e = tree(&[
        ("a/pack.yaml", PACK_A),
        ("a/roles/x-files.yaml", ROLE_X),
        ("b/pack.yaml", PACK_B),
        ("b/roles/x-files.yaml", ROLE_X),
    ])
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
    assert_eq!(
        e.to_string(),
        "b/roles/x-files.yaml: role \"x-files\" is also defined in a/roles/x-files.yaml; role names are global"
    );
    // ... or a local pack's and a built-in pack's
    let e = load(&[
        (".forge/packs/a/pack.yaml", PACK_A),
        (
            ".forge/packs/a/roles/compose.yaml",
            "name: compose\ndescription: c\ndefault: []\n",
        ),
    ])
    .unwrap_err();
    assert!(
        e.to_string().contains(
            ".forge/packs/a/roles/compose.yaml: role \"compose\" is also defined in packs/docker/compose/roles/compose.yaml"
        ),
        "{e}"
    );
}

#[test]
fn role_files_are_validated() {
    let bad = |role: &str| {
        tree(&[("a/pack.yaml", PACK_A), ("a/roles/x-files.yaml", role)])
            .unwrap_err()
            .to_string()
    };
    assert!(bad("name: x-files\ndefault: []\n").contains("invalid role"));
    assert!(
        bad("name: x-files\ndescription: d\ndefault: [\"@nope\"]\n")
            .contains("role x-files: default names unknown file role @nope")
    );
    assert!(
        bad("name: x-files\ndescription: d\ndefault: []\npart_of: [nope]\n")
            .contains("role x-files: part_of names unknown file role nope")
    );
    assert!(
        bad("name: x-files\ndescription: d\ndefault: []\nconfig:\n  - from: [{file: a.ini}]\n    patterns: [x]\n")
            .contains("give one of ini, toml, json, yaml, text, regex")
    );
    assert!(
        bad("name: x-files\ndescription: d\ndefault: []\nconfig:\n  - from: [{file: a, text: true}]\n    values: {v: {matches: \"(\"}}\n    patterns: [\"{v}\"]\n")
            .contains("is not a regular expression")
    );
    assert!(
        bad("name: x-files\ndescription: d\ndefault: []\nconfig:\n  - from: [{file: a, text: true}]\n    when: [v]\n    patterns: [x]\n")
            .contains("v is not a value of its part")
    );
    assert!(
        bad("name: x-files\ndescription: d\ndefault: []\nconfig:\n  - from: [{file: a, text: true}]\n    bogus: 1\n    patterns: [x]\n")
            .contains("invalid role")
    );
}

#[test]
fn a_local_role_adds_a_role_or_replaces_a_packs() {
    let set = load(&[
        (".forge/roles/x-files.yaml", ROLE_X),
        (
            ".forge/roles/compose.yaml",
            "name: compose\ndescription: our compose files\ndefault: [\"deploy/*.yml\"]\n",
        ),
    ])
    .unwrap();
    assert_eq!(set.roles["x-files"].origin, Origin::Local);
    assert_eq!(set.roles["x-files"].file, ".forge/roles/x-files.yaml");
    assert_eq!(set.roles["compose"].pack, "");
    assert_eq!(
        default_patterns(&set.roles, "compose"),
        ["deploy/*.yml"],
        "the local role replaces docker/compose's"
    );
    assert_eq!(set.roles.len(), builtin().len() + 1);
}

#[test]
fn a_local_rule_may_name_a_local_role() {
    let set = load(&[
        (".forge/roles/x-files.yaml", ROLE_X),
        (".forge/rules/no-x.yaml", RULE_ON_X),
    ])
    .unwrap();
    assert_eq!(set.local_rules.len(), 1);
    // without the role, the rule does not load
    let e = load(&[(".forge/rules/no-x.yaml", RULE_ON_X)]).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Rule);
    assert_eq!(
        e.to_string(),
        ".forge/rules/no-x.yaml: invalid rule: unknown file role @x-files (§15.4)"
    );
    // a local pack's rule may name a role of another local pack
    let set = load(&[
        (".forge/packs/a/pack.yaml", PACK_A),
        (".forge/packs/a/roles/x-files.yaml", ROLE_X),
        (".forge/packs/b/pack.yaml", PACK_B),
        (
            ".forge/packs/b/rules/no-x.yaml",
            &RULE_ON_X.replace("local/no-x", "b/no-x"),
        ),
    ])
    .unwrap();
    assert_eq!(set.roles["x-files"].pack, "a");
    assert_eq!(
        set.roles["x-files"].file,
        ".forge/packs/a/roles/x-files.yaml"
    );
}

#[test]
fn a_role_part_of_another_adds_its_patterns_to_it() {
    // several packs contribute to one role: the code pack's own, then each part's, by name
    let roles = builtin();
    assert_eq!(roles["node-modules"].pack, "typescript");
    assert_eq!(
        roles["node-modules"].part_of,
        ["installed-dependencies", "vendored"]
    );
    assert_eq!(
        default_patterns(roles, "installed-dependencies"),
        ["**/node_modules/**", "**/.venv/**"]
    );
    assert_eq!(
        default_patterns(roles, "packaging-files")
            .iter()
            .filter(|p| *p == "pyproject.toml" || *p == "package.json")
            .count(),
        2
    );
    // a local role joins a pack's role; a local pack's role may be part of a built-in one
    let set = load(&[
        (
            ".forge/roles/our-deps.yaml",
            "name: our-deps\ndescription: d\ndefault: [\"third/**\"]\npart_of: [installed-dependencies]\n",
        ),
        (".forge/packs/a/pack.yaml", PACK_A),
        (
            ".forge/packs/a/roles/x-files.yaml",
            "name: x-files\ndescription: x\ndefault: [\"x/**\"]\npart_of: [our-deps]\n",
        ),
    ])
    .unwrap();
    assert_eq!(
        default_patterns(&set.roles, "installed-dependencies"),
        ["**/node_modules/**", "third/**", "x/**", "**/.venv/**"]
    );
}
