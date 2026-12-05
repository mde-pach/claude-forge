//! The loader's rules on small trees: strict YAML, layout, local packs and rules, the cache.

use std::path::Path;

use forge_packs::loader::{self, Place};
use forge_packs::tree::Disk;
use forge_packs::{CacheOutcome, ErrorKind, Level, LoadError, Options, Origin, PackSource};

/// The files of a tree: path, text.
type Files<'a> = &'a [(&'a str, &'a str)];

const PACK: &str =
    "id: acme\ndescription: Acme's conventions.\nlevel: project\ndetect: {always: true}\n";
const RULE: &str = "id: acme/no-todo\ndescription: No TODO comments.\nscope: {language: any, files: [\"src/**\"]}\nenforce:\n  - target: grep\n    mode: forbid\n    pattern: TODO\n";

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// Loads `files` as a pack tree.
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

fn error(files: &[(&str, &str)]) -> LoadError {
    tree(files).expect_err("the tree must not load")
}

#[test]
fn loads_a_pack_tree() {
    let child = "id: acme/web\ndescription: Acme's web apps.\nlevel: project\n";
    let loaded = tree(&[
        ("acme/pack.yaml", PACK),
        ("acme/rules/no-todo.yaml", RULE),
        ("acme/rules/notes.txt", "not a rule"),
        ("acme/init/ruff.toml", "line-length = 100\n"),
        ("acme/web/pack.yaml", child),
        ("acme/empty/.keep", ""),
    ]);
    // a directory holding only a dotfile is not empty: as in TypeScript, it is a stray directory
    let err = loaded.expect_err("acme/empty is not a pack");
    assert_eq!(err.kind, ErrorKind::Layout);
    assert!(
        err.to_string()
            .contains("acme/empty: not a pack (no pack.yaml)"),
        "{err}"
    );

    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (
                "acme/pack.yaml",
                &format!(
                    "{PACK}context:\n  - id: tests-first\n    text: |\n      ctx\n    when: {{facts: {{python.pm: uv}}, packs: [acme/web]}}\n"
                ),
            ),
            ("acme/rules/no-todo.yaml", RULE),
            ("acme/init/x", ""),
            ("acme/web/pack.yaml", child),
        ],
    );
    std::fs::create_dir_all(dir.path().join("acme/empty")).unwrap();
    let disk = Disk(dir.path().to_path_buf());
    let loaded = loader::load_packs(&Place {
        tree: &disk,
        prefix: "p/",
        shown: "",
        source: PackSource::Local,
    })
    .unwrap();
    let ids: Vec<&String> = loaded.packs.keys().collect();
    assert_eq!(ids, ["acme", "acme/web"]);
    let acme = &loaded.packs["acme"];
    assert_eq!(acme.children, ["acme/web"]);
    assert_eq!(acme.context.len(), 1);
    assert_eq!(acme.context[0].id.as_deref(), Some("tests-first"));
    assert_eq!(acme.context[0].text, "ctx\n");
    assert_eq!(acme.context[0].when.as_ref().unwrap().packs, ["acme/web"]);
    assert_eq!(acme.dir, "p/acme");
    assert_eq!(acme.init_dir.as_deref(), Some("p/acme/init"));
    assert_eq!(acme.rules.len(), 1);
    assert_eq!(acme.rules[0].file, "p/acme/rules/no-todo.yaml");
    assert_eq!(acme.rules[0].pack, "acme");
    assert_eq!(acme.rules[0].hash.len(), 64);
    assert_eq!(loaded.packs["acme/web"].parent.as_deref(), Some("acme"));
}

#[test]
fn context_is_pack_yaml_only() {
    let err = error(&[("acme/pack.yaml", PACK), ("acme/context.md", "ctx\n")]);
    assert_eq!(err.kind, ErrorKind::Layout);
    assert!(err.to_string().contains("context:"), "{err}");
    let err = error(&[(
        "acme/pack.yaml",
        &format!("{PACK}context: [{{id: a, text: x}}, {{id: a, text: y}}]\n"),
    )]);
    assert!(err.to_string().contains("another text"), "{err}");
    // a local pack's facts are the repository's: the built-in ecosystem data's, and its local
    // packs' (§5.4)
    let local = |files: &[(&str, &str)]| {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join(".forge/packs"), files);
        forge_packs::load(Some(dir.path()), forge_packs::Options::default())
    };
    for (ctx, want) in [
        (
            "[{text: x, when: {facts: {python.pm: conda}}}]",
            "has no value \"conda\"",
        ),
        (
            "[{text: x, when: {facts: {os: linux}}}]",
            "unknown fact \"os\"",
        ),
    ] {
        let err = local(&[("acme/pack.yaml", &format!("{PACK}context: {ctx}\n"))]).unwrap_err();
        assert!(err.to_string().contains(want), "{ctx}: {err}");
    }
    let os = "facts:\n  os.family: {description: The OS family a project targets., otherwise: any}\nsignals:\n  os.family:\n    - {rank: 10, value: linux, any: [{file: Containerfile}]}\n  python.pm:\n    - {rank: 75, value: conda, any: [{file: environment.yml}]}\n";
    let set = local(&[
        (
            "acme/pack.yaml",
            &format!("{PACK}context: [{{text: x, when: {{facts: {{os.family: linux, python.pm: conda}}}}}}]\n"),
        ),
        ("acme/ecosystem.yaml", os),
    ])
    .unwrap();
    assert!(set.packs.contains_key("acme"));
}

#[test]
fn strict_yaml() {
    for (text, want) in [
        (
            "id: acme\nid: acme\ndescription: x\nlevel: project\n",
            "Map keys must be unique",
        ),
        (
            "id: acme\ndescription: &d x\nlevel: project\n",
            "anchors are not allowed",
        ),
        (
            "id: acme\ndescription: !!str x\nlevel: project\n",
            "tag !!str is not allowed",
        ),
        (
            "id: acme\ndescription: x\nlevel: project\n---\nid: other\n",
            "multiple documents",
        ),
        ("id: acme\ndescription: [x\nlevel: project\n", "line"),
    ] {
        let err = error(&[("acme/pack.yaml", text)]);
        assert_eq!(err.kind, ErrorKind::Yaml, "{text:?}: {err}");
        assert!(err.message.contains(want), "{text:?}: {err}");
        assert_eq!(err.file, "acme/pack.yaml");
    }
    let alias = "id: acme/no-todo\ndescription: &d No TODO.\nreview: *d\nscope: {language: any}\nenforce: [{target: grep, mode: forbid, pattern: TODO}]\n";
    let err = error(&[("acme/pack.yaml", PACK), ("acme/rules/no-todo.yaml", alias)]);
    assert!(err.message.contains("aliases are not allowed"), "{err}");
}

#[test]
fn schema_and_layout() {
    let cases: &[(Files, ErrorKind, &str)] = &[
        (
            &[("acme/pack.yaml", "id: acme\ndescription: x\n")],
            ErrorKind::Schema,
            "invalid pack",
        ),
        (
            &[(
                "acme/pack.yaml",
                "id: acme\ndescription: x\nlevel: project\nextra: 1\n",
            )],
            ErrorKind::Schema,
            "invalid pack",
        ),
        (
            &[(
                "acme/pack.yaml",
                "id: acme\ndescription: x\nlevel: user\ndetect: {always: true}\n",
            )],
            ErrorKind::Schema,
            "invalid pack",
        ),
        (
            &[(
                "acme/pack.yaml",
                "id: other\ndescription: x\nlevel: project\n",
            )],
            ErrorKind::Layout,
            "must equal its path in the pack tree, \"acme\"",
        ),
        (
            &[("acme/pack.yaml", PACK), ("acme/rules/other.yaml", RULE)],
            ErrorKind::Layout,
            "id must be \"acme/other\"",
        ),
        (
            &[
                ("acme/pack.yaml", PACK),
                (
                    "acme/web/pack.yaml",
                    "id: acme/web\ndescription: x\nlevel: user\n",
                ),
            ],
            ErrorKind::Layout,
            "level user differs from parent acme (project)",
        ),
        (
            &[("acme/pack.yaml", PACK), ("acme/stray/notes.md", "x")],
            ErrorKind::Layout,
            "not a pack (no pack.yaml)",
        ),
        (
            &[("acme/notes.md", "x")],
            ErrorKind::Layout,
            "not a pack (no pack.yaml)",
        ),
        (
            &[(
                "acme/pack.yaml",
                "id: acme\ndescription: x\nlevel: project\ndetect: {content_any: [{files: [a], pattern: \"(\"}]}\n",
            )],
            ErrorKind::Schema,
            "is not a regular expression",
        ),
        (
            &[
                ("acme/pack.yaml", PACK),
                (
                    "acme/rules/no-todo.yaml",
                    &RULE.replace("pattern: TODO", "pattern: 12"),
                ),
            ],
            ErrorKind::Schema,
            "invalid rule",
        ),
        (
            &[
                ("acme/pack.yaml", PACK),
                (
                    "acme/rules/no-todo.yaml",
                    &format!("{RULE}  - target: grep\n    mode: advise\n    pattern: FIXME\n"),
                ),
            ],
            ErrorKind::Rule,
            "2 grep targets; a rule has at most one",
        ),
    ];
    for (files, kind, want) in cases {
        let err = error(files);
        assert_eq!(err.kind, *kind, "{err}");
        assert!(err.message.contains(want), "want {want:?}: {err}");
    }
}

#[test]
fn reserved_directories_are_not_packs() {
    // rules/ and init/ hold no pack.yaml and are never child packs
    let loaded = tree(&[
        ("acme/pack.yaml", PACK),
        ("acme/rules/no-todo.yaml", RULE),
        ("acme/init/rules/x.txt", ""),
    ])
    .unwrap();
    assert_eq!(loaded.packs.len(), 1);
    // a pack.yaml inside them is not read as a child either
    let loaded = tree(&[
        ("acme/pack.yaml", PACK),
        ("acme/init/pack.yaml", "not: a pack"),
    ])
    .unwrap();
    assert_eq!(loaded.packs.len(), 1);
}

#[test]
fn a_guard_check_takes_its_own_decision() {
    let guard = |check: &str, decision: &str| {
        let rule = format!(
            "id: acme/guard\ndescription: Guarded.\nscope: {{language: any}}\nenforce:\n  - target: guard\n    decision: {decision}\n    check: {check}\n"
        );
        tree(&[("acme/pack.yaml", PACK), ("acme/rules/guard.yaml", &rule)])
    };
    for (check, right, wrong) in [
        ("package-add", "ask", "deny"),
        ("ephemeral-exec", "ask", "deny"),
        ("package-manager\n    fact: python.pm", "deny", "ask"),
    ] {
        guard(check, right).unwrap_or_else(|e| panic!("{check} {right}: {e}"));
        let err = guard(check, wrong).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Rule);
        let name = check.lines().next().unwrap_or(check);
        assert!(
            err.message.contains(&format!(
                "the {name} check's decision is {right}, not {wrong}"
            )),
            "{err}"
        );
    }
    // package-manager names the fact naming the manager, and only it does
    let err = guard("package-manager", "deny").unwrap_err();
    assert!(err.message.contains("names its fact"), "{err}");
    let err = guard("package-add\n    fact: js.pm", "ask").unwrap_err();
    assert!(err.message.contains("names its fact"), "{err}");
    // the fact is a declared one (the repository's)
    let rule = "id: acme/pm\ndescription: Guarded.\nscope: {language: any}\nenforce:\n  - target: guard\n    decision: deny\n    check: package-manager\n    fact: python.pms\n";
    let r = repo(&[(".forge/rules/pm.yaml", rule)]);
    let err = forge_packs::load(Some(r.path()), Options::default()).unwrap_err();
    assert!(err.message.contains("unknown fact \"python.pms\""), "{err}");
}

#[test]
fn behaviour_rules_load_and_what_they_refuse() {
    let rule = |body: &str| {
        let rule = format!("id: acme/runs\ndescription: Runs.\nscope: {{language: any}}\n{body}");
        tree(&[("acme/pack.yaml", PACK), ("acme/rules/runs.yaml", &rule)])
    };
    let history = "history:\n  count:\n    - {kind: search, limit: 3, calls: [{tool: Grep}, {command: {name: rg}}]}\n  gap: 60\n";
    rule(&format!(
        "{history}enforce:\n  - {{target: guard, decision: deny, once: {{quiet: 120}}}}\n  - {{target: permission, decision: deny, rule: Grep, via: hook, once: true}}\n"
    ))
    .unwrap();
    // once without history, on a guard command
    rule("enforce:\n  - {target: guard, decision: deny, command: {name: rg}, once: true}\n")
        .unwrap();
    for (body, why) in [
        (
            format!("{history}enforce:\n  - {{target: grep, mode: forbid, pattern: x}}\n"),
            "its targets are guard targets and permission targets with via: hook",
        ),
        (
            "enforce:\n  - {target: guard, decision: ask, command: {name: rg}, once: true}\n".into(),
            "once is for a deny the hook decides",
        ),
        (
            "enforce:\n  - {target: permission, decision: deny, rule: Read, once: true}\n".into(),
            "once is for a deny the hook decides",
        ),
        (
            "enforce:\n  - {target: guard, decision: deny, command: {name: rg}, once: false}\n".into(),
            "invalid rule",
        ),
        (
            "enforce:\n  - {target: permission, decision: deny, rule: Grep, via: hook}\n".into(),
            "Grep and Glob with history",
        ),
        (
            format!("{history}enforce:\n  - {{target: guard, decision: deny, check: package-add}}\n"),
            "a guard check is judged by the guard",
        ),
        (
            "history:\n  count:\n    - {kind: a, calls: [{tool: Grep}]}\nenforce:\n  - {target: guard, decision: deny}\n".into(),
            "needs a limit or a total",
        ),
        (
            "history:\n  count:\n    - {kind: a, limit: 1, calls: [{tool: Grep, command: {name: rg}}]}\nenforce:\n  - {target: guard, decision: deny}\n".into(),
            "a tool or a command, one of them",
        ),
        (
            "history:\n  count:\n    - {kind: a, limit: 1, calls: [{tool: Bash}]}\nenforce:\n  - {target: guard, decision: deny}\n".into(),
            "a Bash call in history is a command",
        ),
        (
            "history:\n  count:\n    - {kind: a, limit: 1, calls: [{tool: Grep}]}\n    - {kind: a, limit: 2, calls: [{tool: Glob}]}\nenforce:\n  - {target: guard, decision: deny}\n".into(),
            "counted twice",
        ),
        (
            "history:\n  count:\n    - {kind: a, limit: 1, calls: [{tool: Read, files: [\"@no-such-role\"]}]}\nenforce:\n  - {target: guard, decision: deny}\n".into(),
            "unknown file role @no-such-role",
        ),
    ] {
        let err = rule(&body).unwrap_err();
        assert!(err.message.contains(why), "{body}: {err}");
    }
}

#[test]
fn target_kind_checks() {
    let check = |run: &str| {
        let rule = format!(
            "id: acme/lint\ndescription: Lint.\nscope: {{language: python}}\nenforce:\n  - target: check\n    stage: lint\n    run: {run}\n"
        );
        tree(&[("acme/pack.yaml", PACK), ("acme/rules/lint.yaml", &rule)])
    };
    let err = check("ruff check {files}").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Rule);
    assert!(
        err.message
            .contains("run ruff as \"forge_do ruff <operation>\""),
        "{err}"
    );
    // every dashed project tool has an adapter today, whose check comes first
    let err = check("vue-tsc --noEmit").unwrap_err();
    assert!(
        err.message
            .contains("run vue-tsc as \"forge_do vue-tsc <operation>\""),
        "{err}"
    );
    let err = check("bun install").unwrap_err();
    assert!(
        err.message
            .contains("run bun as \"forge_do bun <operation>\""),
        "{err}"
    );
    let ast = "id: acme/dep\ndescription: Deprecated.\nscope: {language: python}\nenforce:\n  - target: ast-grep\n    mode: forbid\n    rule: {pattern: $X}\n    where: {X: {deprecated: true}}\n";
    let err = tree(&[("acme/pack.yaml", PACK), ("acme/rules/dep.yaml", ast)]).unwrap_err();
    assert!(
        err.message
            .contains("where deprecated is not answered for python by its types engine (ty)"),
        "{err}"
    );
    let err = check("forge_role @no-such-role \"$f\"").unwrap_err();
    assert!(
        err.message.contains("unknown file role @no-such-role"),
        "{err}"
    );
    check("forge_do ruff lint {files}").unwrap();
    check("echo 'ruff check is run by the adapter'").unwrap();
    check("forge_role @python-tests \"$f\"").unwrap();
}

/// A repository with local packs and rules.
fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    dir
}

#[test]
fn local_packs_and_rules() {
    let local_rule = "id: git/no-conflict-markers\ndescription: Our own conflict-marker rule.\nscope: {language: any, files: [\"src/**\"]}\nenforce: [{target: grep, mode: forbid, pattern: \"^<<<<<<< \"}]\n";
    let orphan = "id: nowhere/rule\ndescription: A rule of no pack.\nscope: {language: any}\nenforce: [{target: permission, decision: deny, rule: \"Bash(rm -rf /)\"}]\n";
    let inactive = "id: docker/local\ndescription: A rule of an inactive pack.\nscope: {language: any}\nenforce: [{target: permission, decision: deny, rule: \"Bash(docker system prune)\"}]\n";
    let r = repo(&[
        (
            ".forge/packs/acme/pack.yaml",
            &PACK.replace("detect: {always: true}\n", "requires: [git]\n"),
        ),
        (".forge/packs/acme/rules/no-todo.yaml", RULE),
        (".forge/rules/conflicts.yaml", local_rule),
        (".forge/rules/orphan.yaml", orphan),
        (".forge/rules/inactive.yaml", inactive),
        (".forge/rules/README.md", "not a rule"),
    ]);
    let set = forge_packs::load(Some(r.path()), Options::default()).unwrap();
    let acme = &set.packs["acme"];
    assert_eq!(acme.source, PackSource::Local);
    assert_eq!(acme.dir, ".forge/packs/acme");
    assert_eq!(acme.rules[0].file, ".forge/packs/acme/rules/no-todo.yaml");
    assert_eq!(acme.rules[0].origin, Origin::Pack);
    // built-in packs first, local ones after
    assert_eq!(set.packs.keys().last().map(String::as_str), Some("acme"));
    let files: Vec<&str> = set.local_rules.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(
        files,
        [
            ".forge/rules/conflicts.yaml",
            ".forge/rules/inactive.yaml",
            ".forge/rules/orphan.yaml"
        ]
    );
    assert!(set.local_rules.iter().all(|r| r.origin == Origin::Local));

    let (rules, warnings) = set.select_rules(&["git", "acme"], Level::Project);
    let conflict = rules
        .iter()
        .find(|r| r.id == "git/no-conflict-markers")
        .unwrap();
    assert_eq!(
        conflict.origin,
        Origin::Local,
        "a local rule replaces the pack rule with its id"
    );
    assert!(
        rules.iter().any(|r| r.id == "nowhere/rule"),
        "a rule of no known pack is kept"
    );
    assert!(rules.iter().any(|r| r.id == "acme/no-todo"));
    assert!(!rules.iter().any(|r| r.id == "docker/local"));
    assert_eq!(
        warnings,
        [
            ".forge/rules/inactive.yaml: pack \"docker\" is not active here; rule docker/local is ignored"
        ]
    );
    let mut sorted: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    sorted.sort();
    assert_eq!(
        rules.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        sorted
    );
    // at user level, local rules do not apply
    let (rules, _) = set.select_rules(&["git"], Level::User);
    assert!(rules.iter().all(|r| r.origin == Origin::Pack));

    // the dump of a repository shows where local packs come from
    let bundle = set.bundle(None);
    let last = bundle.as_array().unwrap().last().unwrap();
    assert_eq!(last["source"], "local");
    assert!(
        set.bundle(Some(PackSource::Builtin))
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p.get("source").is_none())
    );
}

#[test]
fn local_pack_errors() {
    let r = repo(&[(
        ".forge/packs/git/pack.yaml",
        "id: git\ndescription: Ours.\nlevel: project\n",
    )]);
    let err = forge_packs::load(Some(r.path()), Options::default()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Layout);
    assert_eq!(err.file, ".forge/packs/git/pack.yaml");
    assert!(err.message.contains("is a built-in pack's"), "{err}");

    let r = repo(&[(
        ".forge/packs/acme/pack.yaml",
        &PACK.replace("detect: {always: true}\n", "requires: [nope]\n"),
    )]);
    let err = forge_packs::load(Some(r.path()), Options::default()).unwrap_err();
    assert!(
        err.message
            .contains("pack acme: requires unknown pack nope"),
        "{err}"
    );

    let r = repo(&[(".forge/rules/bad.yaml", "id: acme/x\nid: acme/y\n")]);
    let err = forge_packs::load(Some(r.path()), Options::default()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Yaml);
    assert_eq!(err.file, ".forge/rules/bad.yaml");
}

#[test]
fn project_config() {
    let r = repo(&[]);
    assert_eq!(forge_packs::load_project_config(r.path()).unwrap(), None);
    write(
        r.path(),
        &[(
            "forge.yaml",
            "forge: \"0.5\"\npacks: {add: [docker]}\nenforce: {git/large-files: {off: we vendor}}\n",
        )],
    );
    let config = forge_packs::load_project_config(r.path()).unwrap().unwrap();
    assert_eq!(config.forge, "0.5");
    assert_eq!(
        config.decided("git/large-files"),
        forge_packs::model::Decided::Off("we vendor".into())
    );
    // 0.5 unquoted is a number: the schema wants a string
    write(r.path(), &[("forge.yaml", "forge: 0.5\n")]);
    assert_eq!(
        forge_packs::load_project_config(r.path()).unwrap_err().kind,
        ErrorKind::Schema
    );
    write(
        r.path(),
        &[("forge.yaml", "forge: \"0.5\"\nforge: \"0.6\"\n")],
    );
    assert_eq!(
        forge_packs::load_project_config(r.path()).unwrap_err().kind,
        ErrorKind::Yaml
    );
    // an empty file says nothing; so does a key left empty (its entries removed)
    write(r.path(), &[("forge.yaml", "")]);
    assert_eq!(forge_packs::load_project_config(r.path()).unwrap(), None);
    write(r.path(), &[("forge.yaml", "# nothing yet\n")]);
    assert_eq!(forge_packs::load_project_config(r.path()).unwrap(), None);
    write(
        r.path(),
        &[("forge.yaml", "forge: \"0.6\"\naccept:\nenforce:\n")],
    );
    let config = forge_packs::load_project_config(r.path()).unwrap().unwrap();
    assert!(config.accept.is_none() && config.enforce.is_none());
}

#[test]
fn cache_hit_miss_stale_corrupt() {
    let r = repo(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (".forge/packs/acme/rules/no-todo.yaml", RULE),
    ]);
    let cache = tempfile::tempdir().unwrap();
    let opts = Options {
        cache_dir: Some(cache.path()),
    };
    let load = || forge_packs::load(Some(r.path()), opts).unwrap();

    let first = load();
    assert_eq!(first.cache.local, Some(CacheOutcome::Miss));
    let second = load();
    assert_eq!(
        (second.cache.builtin, second.cache.local),
        (CacheOutcome::Hit, Some(CacheOutcome::Hit))
    );
    assert_eq!(second.packs, first.packs);

    // another input: stale, reparsed
    write(
        r.path(),
        &[(
            ".forge/packs/acme/rules/no-todo.yaml",
            &RULE.replace("No TODO comments.", "No TODO comments, ever."),
        )],
    );
    let third = load();
    assert_eq!(third.cache.local, Some(CacheOutcome::Stale));
    assert_eq!(
        third.packs["acme"].rules[0].description,
        "No TODO comments, ever."
    );
    assert_eq!(load().cache.local, Some(CacheOutcome::Hit));

    // a file added to .forge/rules changes the key too
    write(
        r.path(),
        &[(
            ".forge/rules/x.yaml",
            &RULE.replace("acme/no-todo", "acme/x"),
        )],
    );
    let fourth = load();
    assert_eq!(fourth.cache.local, Some(CacheOutcome::Stale));
    assert_eq!(fourth.local_rules.len(), 1);

    // a corrupt entry is reparsed and rewritten
    for garbage in [&b"not msgpack"[..], &[]] {
        std::fs::write(cache.path().join("local-packs.msgpack"), garbage).unwrap();
        let fifth = load();
        assert_eq!(fifth.cache.local, Some(CacheOutcome::Corrupt));
        assert_eq!(fifth.packs, fourth.packs);
        assert_eq!(load().cache.local, Some(CacheOutcome::Hit));
    }
    // a truncated one too
    let bytes = std::fs::read(cache.path().join("builtin-packs.msgpack")).unwrap();
    std::fs::write(
        cache.path().join("builtin-packs.msgpack"),
        &bytes[..bytes.len() / 2],
    )
    .unwrap();
    assert_eq!(load().cache.builtin, CacheOutcome::Corrupt);
    assert_eq!(load().cache.builtin, CacheOutcome::Hit);

    // a load error is never cached
    write(r.path(), &[(".forge/rules/x.yaml", "id: [\n")]);
    assert!(forge_packs::load(Some(r.path()), opts).is_err());
    assert!(forge_packs::load(Some(r.path()), opts).is_err());
}

#[test]
fn lints_on_a_local_pack() {
    let cut = "id: acme/no-todo\ndescription: No TODO comments (# TODO, # FIXME) in code.\nscope: {language: any}\nenforce: [{target: grep, mode: forbid, pattern: TODO}]\n";
    let docs = "id: acme/docs\ndescription: \"Run forge apply after editing .forge/rules; see FORGE_DEBUG.\"\nscope: {language: any, files: [\"@docs\"]}\nenforce: [{target: grep, mode: forbid, pattern: TODO}]\n";
    let r = repo(&[
        (
            ".forge/packs/acme/pack.yaml",
            &format!(
                "{PACK}context:\n  - text: Accepted findings go in forge.yaml (accept:) # or ask\n  - text: kube-linter rejects it; this is not checked by Forge.\n"
            ),
        ),
        (".forge/packs/acme/rules/no-todo.yaml", cut),
        (".forge/packs/acme/rules/docs.yaml", docs),
    ]);
    let set = forge_packs::load(Some(r.path()), Options::default()).unwrap();
    let local: Vec<String> = set
        .findings
        .iter()
        .filter(|f| f.file.starts_with(".forge/"))
        .map(ToString::to_string)
        .collect();
    insta::assert_snapshot!(local.join("\n"));
}

/// File targets (§6.3): what loading refuses beyond the schema, and the check a rule's file
/// targets run as.
#[test]
fn file_targets_and_what_loading_refuses() {
    let rule = |targets: &str| {
        format!(
            "id: acme/files\ndescription: Files.\nscope: {{language: any}}\nenforce:\n{targets}"
        )
    };
    let load = |targets: &str| {
        tree(&[
            ("acme/pack.yaml", PACK),
            ("acme/rules/files.yaml", &rule(targets)),
        ])
    };
    let refused = |targets: &str, why: &str| {
        let err = load(targets).unwrap_err();
        assert!(err.message.contains(why), "{why}: {err}");
    };
    refused(
        "  - {target: pair, changed: {files: [a]}, says: x}\n",
        "a pair has needs or a companion",
    );
    refused(
        "  - {target: pair, needs: [{files: [\"{dir}/b\"]}], says: x}\n",
        "{dir} needs a group",
    );
    refused(
        "  - {target: pair, needs: [{files: [b], deleted: true}], says: x}\n",
        "deleted is for changed",
    );
    refused(
        "  - {target: pair, needs: [{files: [\"b/*\"], key: version}], says: x}\n",
        "a set with key names one file",
    );
    refused(
        "  - {target: immutable, files: [a], compare: {blocks: [{from: x}]}, says: x}\n",
        "give one of through, until or balance",
    );
    refused(
        "  - {target: forbidden, files: [a], content: {pattern: \"(\"}, says: x}\n",
        "is not a regular expression",
    );
    // related: a source with a pattern or a block; templates, or files with same; {module}
    // with package; established with mention
    refused(
        "  - {target: related, files: [a], names: {first: [{has: x}]}, related: {templates: [b]}, says: x}\n",
        "a source has a pattern, or a block",
    );
    refused(
        "  - {target: related, files: [a], names: {first: [{pattern: x}]}, related: {templates: [b], same: c}, says: x}\n",
        "templates, or files with same",
    );
    refused(
        "  - {target: related, files: [a], names: {first: [{pattern: x}]}, related: {templates: [\"{module}.pyi\"]}, says: x}\n",
        "{module} needs package",
    );
    refused(
        "  - {target: related, files: [a], names: {first: [{pattern: x}]}, related: {templates: [b]}, established: true, says: x}\n",
        "established goes with mention",
    );
    refused(
        "  - {target: forbidden, files: [a], marker: [m], directories: true, says: x}\n",
        "give one",
    );
    refused(
        "  - {target: forbidden, files: [\"@nope\"], says: x}\n",
        "unknown file role @nope",
    );
    refused(
        "  - {target: immutable, files: [a], says: x}\n  - {target: immutable, files: [b], says: y, advise: true}\n",
        "all advise, or none",
    );
    refused(
        "  - {target: immutable, files: [a], says: x}\n  - {target: forbidden, files: [b], says: y}\n",
        "do not go with",
    );
    refused(
        "  - {target: immutable, files: [a], says: x, wat: 1}\n",
        "wat",
    );
    let set = load(
        "  - {target: immutable, files: [\"migrations/**\"], stage: migration, base: branch, says: \"was {what}\"}\n  - {target: immutable, files: [old/x], stage: migration, base: branch, says: y}\n",
    )
    .unwrap();
    let r = &set.packs["acme"].rules[0];
    let checks = forge_packs::model::synthesized_checks(r);
    assert_eq!(checks.len(), 1);
    let (i, c) = &checks[0];
    assert_eq!(*i, 0);
    assert_eq!(c.run, "forge_files");
    assert_eq!(c.stage, forge_packs::model::Stage::Migration);
    assert_eq!(
        c.when_changed.as_deref(),
        Some(&["migrations/**".to_owned(), "old/x".to_owned()][..])
    );
}

/// §6.4: a check command calls the engine's builtins and the extensions of the packs active
/// wherever its rule's pack is (its own, an ancestor, a pack required); only built-in packs
/// declare extensions.
#[test]
fn extensions_a_rule_may_call() {
    let check = |id: &str, run: &str| {
        format!(
            "id: {id}\ndescription: A check.\nscope: {{language: any}}\nenforce: [{{target: check, stage: lint, run: \"{run}\"}}]\n"
        )
    };
    let load =
        |files: &[(&str, &str)]| forge_packs::load(Some(repo(files).path()), Options::default());
    // machinery, and an extension of a pack the local pack requires
    let rule = check("acme/helm", "forge_role_files @dockerfile; forge_helm");
    let pack = PACK.replace("detect: {always: true}\n", "requires: [kubernetes/helm]\n");
    assert!(
        load(&[
            (".forge/packs/acme/pack.yaml", &pack),
            (".forge/packs/acme/rules/helm.yaml", &rule),
        ])
        .is_ok()
    );
    // a local rule in a built-in pack's namespace calls that pack's extensions (an ancestor's too)
    let rule = check("kubernetes/helm/mine", "forge_helm && forge_kube_manifests");
    assert!(load(&[(".forge/rules/mine.yaml", &rule)]).is_ok());
    // not required
    let rule = check("acme/helm", "forge_helm");
    let err = load(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (".forge/packs/acme/rules/helm.yaml", &rule),
    ])
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Rule);
    assert!(
        err.message.contains(
            "forge_helm is an extension of pack kubernetes/helm, which local pack acme does not require"
        ),
        "{err}"
    );
    // outside any pack: any pack's extensions (planning leaves it out where that pack is not
    // active, crates/forge-render/tests: `a_rule_outside_a_pack_calls_active_extensions`)
    let rule = check("nowhere/x", "forge_tflint && forge_helm");
    assert!(load(&[(".forge/rules/x.yaml", &rule)]).is_ok());
    // still a declared one
    let rule = check("nowhere/x", "forge_nonesuch");
    let err = load(&[(".forge/rules/x.yaml", &rule)]).unwrap_err();
    assert!(err.message.contains("forge_nonesuch is neither"), "{err}");
    // neither machinery nor declared
    let rule = check("acme/x", "forge_helper python x.py");
    let err = load(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (".forge/packs/acme/rules/x.yaml", &rule),
    ])
    .unwrap_err();
    assert!(
        err.message.contains(
            "forge_helper is neither one of the engine's builtins nor an extension a built-in pack declares"
        ),
        "{err}"
    );
    // a local pack declares none
    let pack = format!(
        "{PACK}extensions:\n  - {{name: ours, description: Ours., rules: [acme/no-todo]}}\n"
    );
    let err = load(&[(".forge/packs/acme/pack.yaml", &pack)]).unwrap_err();
    assert!(
        err.message
            .contains("extensions are declared by built-in packs only"),
        "{err}"
    );
}

/// §6.1: a rule's language is one the built-in packs declare (`languages/<name>.yaml`, indexed
/// at build time), or `any`; a local pack declares none.
#[test]
fn languages_are_built_in_pack_data() {
    let names: Vec<&str> = forge_packs::language::builtin()
        .iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["python", "tsx", "typescript", "yaml"]);
    let rule = |lang: &str| RULE.replace("language: any", &format!("language: {lang}"));
    for ok in ["python", "typescript", "tsx", "yaml", "any"] {
        tree(&[
            ("acme/pack.yaml", PACK),
            ("acme/rules/no-todo.yaml", &rule(ok)),
        ])
        .unwrap();
    }
    let err = error(&[
        ("acme/pack.yaml", PACK),
        ("acme/rules/no-todo.yaml", &rule("cobol")),
    ]);
    assert!(
        err.message
            .contains("scope.language cobol is not a language the packs declare (python, tsx, typescript, yaml, any)"),
        "{err}"
    );
    let err = error(&[
        ("acme/pack.yaml", PACK),
        (
            "acme/languages/cobol.yaml",
            "name: cobol\ndescription: COBOL\nfiles: [\"*.cbl\"]\nexample: cbl\n",
        ),
    ]);
    assert!(
        err.message.contains("a local pack declares no languages"),
        "{err}"
    );
}

/// §5.3: the ecosystems a rule or pack names are the ids the ecosystem data declares.
#[test]
fn ecosystems_are_declared() {
    let rule =
        format!("{RULE}when: {{deps: [{{ecosystem: cargo, name: serde, version: \">=1\"}}]}}\n");
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join(".forge/packs"),
        &[("acme/pack.yaml", PACK), ("acme/rules/no-todo.yaml", &rule)],
    );
    let err = forge_packs::load(Some(dir.path()), forge_packs::Options::default()).unwrap_err();
    assert!(
        err.to_string()
            .contains("ecosystem cargo is not one the ecosystem data declares (pypi, npm)"),
        "{err}"
    );
    // a local pack's ecosystem.yaml may declare it
    write(
        &dir.path().join(".forge/packs"),
        &[(
            "acme/ecosystem.yaml",
            "ecosystems:\n  cargo: {description: Rust crates}\n",
        )],
    );
    forge_packs::load(Some(dir.path()), forge_packs::Options::default()).unwrap();
    let names = forge_packs::ecosystem::builtin();
    assert_eq!(names.names("pypi"), Some("pep503"));
    assert_eq!(names.names("npm"), Some("scoped"));
    assert_eq!(names.manager_fact("npm"), Some("js.pm"));
}

/// forge.yaml's sections are the packs' (§5.1): the built-in ones validate as they did, a local
/// pack's against its shape, and a pack cannot take forge.yaml's own key or, locally, a built-in
/// pack's section.
#[test]
fn forge_yaml_sections_are_the_packs() {
    let load = |forge_yaml: &str, extra: &[(&str, &str)]| {
        let mut files = vec![("forge.yaml", forge_yaml)];
        files.extend_from_slice(extra);
        let r = repo(&files);
        forge_packs::load_project_config(r.path())
    };
    let c = load(
        "forge: \"0.6\"\npython:\n  untyped-packages: source\ndocker:\n  compose:\n    not-dependencies: [mock]\n",
        &[],
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        c.setting("python").unwrap()["untyped-packages"],
        serde_json::json!("source")
    );
    assert_eq!(
        c.setting("docker").unwrap()["compose"]["not-dependencies"],
        serde_json::json!(["mock"])
    );
    for bad in [
        "forge: \"0.6\"\npython:\n  untyped-packages: maybe\n",
        "forge: \"0.6\"\npython:\n  other: 1\n",
        "forge: \"0.6\"\ndocker:\n  compose:\n    not-dependencies: [\"\"]\n",
        "forge: \"0.6\"\nnope: 1\n",
    ] {
        let e = load(bad, &[]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Schema, "{bad}: {e:?}");
    }
    // a local pack's section
    let acme = (
        ".forge/packs/acme/pack.yaml",
        "id: acme\ndescription: Ours.\nlevel: project\nsettings:\n  acme:\n    properties:\n      level: {type: integer}\n",
    );
    let c = load("forge: \"0.6\"\nacme:\n  level: 3\n", &[acme])
        .unwrap()
        .unwrap();
    assert_eq!(c.setting("acme").unwrap()["level"], 3);
    for bad in [
        "forge: \"0.6\"\nacme:\n  level: high\n",
        "forge: \"0.6\"\nacme:\n  other: 1\n",
    ] {
        let e = load(bad, &[acme]).unwrap_err();
        assert!(e.message.contains("/acme"), "{bad}: {e:?}");
    }
    // a local pack cannot declare a built-in pack's section, nor forge.yaml's own keys
    let e = error(&[(
        "acme/pack.yaml",
        "id: acme\ndescription: Ours.\nlevel: project\nsettings:\n  python:\n    properties: {x: {type: string}}\n",
    )]);
    assert!(e.message.contains("python pack's section"), "{e:?}");
    let e = error(&[(
        "acme/pack.yaml",
        "id: acme\ndescription: Ours.\nlevel: project\nsettings:\n  files: {type: string}\n",
    )]);
    assert!(e.message.contains("own keys"), "{e:?}");
}
