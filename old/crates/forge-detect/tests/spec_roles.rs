//! §15.4 File roles: Forge's defaults, the tool's declarative config, forge.yaml, and roles in
//! rules. Hermetic: temporary repositories, no tools run.

use std::path::Path;

use forge_detect::roles::{RoleInputs, Roles, apply_roles, expand_globs, resolve_roles};
use forge_packs::model::{RoleChange, Rule, Target};
use forge_packs::roles::{builtin, roles_of_rule};
use indexmap::IndexMap;
use serde_json::json;

/// The roles of a repository holding `files` (path, content).
fn roles_of(files: &[(&str, &str)], config: Option<&IndexMap<String, RoleChange>>) -> Roles {
    let t = tempfile::tempdir().unwrap();
    let mut list = Vec::new();
    for (p, text) in files {
        let path = t.path().join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        list.push((*p).to_string());
    }
    resolve_roles(
        builtin(),
        Some(&RoleInputs {
            repo: t.path(),
            files: &list,
        }),
        config,
    )
    .unwrap()
}

fn globs(roles: &Roles, name: &str) -> Vec<String> {
    roles[name].globs()
}

fn sources(roles: &Roles, name: &str) -> Vec<String> {
    roles[name]
        .patterns
        .iter()
        .map(|p| p.source.clone())
        .collect()
}

#[test]
fn pytest_testpaths_and_python_files_replace_the_defaults() {
    let r = roles_of(
        &[(
            "pyproject.toml",
            "[tool.pytest.ini_options]\ntestpaths = [\"tests\", \"integration\"]\npython_files = [\"check_*.py\"]\n",
        )],
        None,
    );
    assert_eq!(
        globs(&r, "python-tests"),
        [
            "tests/**/check_*.py",
            "integration/**/check_*.py",
            "**/conftest.py"
        ]
    );
    assert_eq!(sources(&r, "python-tests")[0], "pyproject.toml");
    // pytest.ini wins over pyproject.toml; testpaths alone keeps pytest's file names
    let r = roles_of(
        &[
            ("pytest.ini", "[pytest]\ntestpaths = t\n"),
            (
                "pyproject.toml",
                "[tool.pytest.ini_options]\ntestpaths = [\"x\"]\n",
            ),
        ],
        None,
    );
    assert_eq!(
        globs(&r, "python-tests"),
        ["t/**/test_*.py", "t/**/*_test.py", "**/conftest.py"]
    );
}

#[test]
fn alembic_config_moves_the_migrations_and_a_package_resource_is_a_note() {
    let r = roles_of(
        &[(
            "alembic.ini",
            "[alembic]\nscript_location = db\nversion_locations = db/a db/b\n",
        )],
        None,
    );
    assert_eq!(globs(&r, "alembic-migrations"), ["db/a/**", "db/b/**"]);
    let r = roles_of(
        &[(
            "alembic.ini",
            "[alembic]\nscript_location = app:migrations\n",
        )],
        None,
    );
    assert_eq!(
        globs(&r, "alembic-migrations"),
        ["alembic/versions/**", "migrations/versions/**"],
        "a package resource leaves Forge's defaults"
    );
    assert!(
        r["alembic-migrations"].notes[0].contains("is not a path in the repository"),
        "{:?}",
        r["alembic-migrations"].notes
    );
    let r = roles_of(
        &[(
            "pyproject.toml",
            "[tool.alembic]\nscript_location = \"migrations\"\n",
        )],
        None,
    );
    assert_eq!(globs(&r, "alembic-migrations"), ["migrations/versions/**"]);
    // configparser's %(here)s is the ini file's directory (the role's `here`); another
    // interpolation is not a path
    let r = roles_of(
        &[("alembic.ini", "[alembic]\nscript_location = %(here)s/db\n")],
        None,
    );
    assert_eq!(globs(&r, "alembic-migrations"), ["db/versions/**"]);
    let r = roles_of(
        &[(
            "alembic.ini",
            "[alembic]\nscript_location = db\nversion_locations = %(here)s/a %(here)s\\b\n",
        )],
        None,
    );
    assert_eq!(globs(&r, "alembic-migrations"), ["a/**", "b/**"]);
    for bad in ["%(root)s/db", "db/%(x)s"] {
        let r = roles_of(
            &[(
                "alembic.ini",
                &format!("[alembic]\nscript_location = {bad}\n"),
            )],
            None,
        );
        assert_eq!(
            globs(&r, "alembic-migrations"),
            ["alembic/versions/**", "migrations/versions/**"],
            "{bad}"
        );
    }
}

#[test]
fn prisma_generator_outputs_and_package_json_schema() {
    let r = roles_of(
        &[(
            "prisma/schema.prisma",
            "generator client {\n  provider = \"prisma-client\"\n  output = \"../src/generated/prisma\"\n}\n",
        )],
        None,
    );
    assert_eq!(globs(&r, "generated-clients"), ["src/generated/prisma/**"]);
    assert_eq!(
        globs(&r, "prisma-migrations"),
        ["prisma/migrations/**"],
        "the default schema place keeps the default migrations"
    );
    let r = roles_of(
        &[
            (
                "package.json",
                r#"{"prisma": {"schema": "db/schema.prisma"}}"#,
            ),
            (
                "db/schema.prisma",
                "datasource db {\n  provider = \"postgresql\"\n}\n",
            ),
        ],
        None,
    );
    assert_eq!(globs(&r, "prisma-migrations"), ["db/migrations/**"]);
    assert!(globs(&r, "generated-clients").is_empty());
}

#[test]
fn angular_django_and_adr_configs() {
    let r = roles_of(
        &[(
            "angular.json",
            r#"{"projects": {"a": {"architect": {"build": {"options": {"tsConfig": "apps/a/tsconfig.app.json"}}}}, "b": {"targets": {"build": {"options": {"tsConfig": "apps/b/tsconfig.json"}}}}}}"#,
        )],
        None,
    );
    assert_eq!(
        globs(&r, "angular-tsconfig"),
        ["apps/a/tsconfig.app.json", "apps/b/tsconfig.json"]
    );
    assert_eq!(
        globs(&roles_of(&[], None), "angular-tsconfig"),
        ["**/tsconfig.app.json"]
    );
    let r = roles_of(
        &[
            (
                "pytest.ini",
                "[pytest]\nDJANGO_SETTINGS_MODULE = conf.settings\n",
            ),
            (".adr-dir", "architecture/decisions\n"),
        ],
        None,
    );
    assert_eq!(
        globs(&r, "django-settings"),
        ["conf/settings.py", "conf/settings/*.py"]
    );
    assert_eq!(globs(&r, "adr"), ["architecture/decisions/**"]);
}

#[test]
fn sql_migrations_per_tool() {
    let d = roles_of(&[], None);
    assert_eq!(
        globs(&d, "sql-migrations"),
        [
            "db/migration/**/*.sql",
            "supabase/migrations/*.sql",
            "db/migrations/*.sql"
        ]
    );
    let r = roles_of(
        &[
            (
                "flyway.conf",
                "flyway.locations=filesystem:sql/versioned,classpath:db/migration\n",
            ),
            ("sqitch.plan", "%project=x\n"),
            ("sqitch.conf", "[core]\n\ttop_dir = migrations\n"),
            (
                "atlas.hcl",
                "env \"dev\" {\n  migration {\n    dir = \"file://schema/migrations\"\n  }\n}\n",
            ),
        ],
        None,
    );
    let g = globs(&r, "sql-migrations");
    assert_eq!(
        g,
        [
            "sql/versioned/**/*.sql",
            "supabase/migrations/*.sql",
            "db/migrations/*.sql",
            "migrations/deploy/**/*.sql",
            "schema/migrations/*.sql"
        ]
    );
    assert!(
        r["sql-migrations"]
            .notes
            .iter()
            .any(|n| n.contains("classpath:db/migration")),
        "a classpath location is reported: {:?}",
        r["sql-migrations"].notes
    );
    // Atlas without a dir: its default
    let r = roles_of(&[("atlas.hcl", "env \"dev\" {}\n")], None);
    assert!(globs(&r, "sql-migrations").contains(&"migrations/*.sql".to_string()));
}

#[test]
fn esm_modules_follow_package_json_type() {
    let r = roles_of(
        &[
            ("package.json", r#"{"type": "module"}"#),
            ("legacy/package.json", r#"{"name": "legacy"}"#),
            ("node_modules/x/package.json", r#"{"type": "module"}"#),
        ],
        None,
    );
    assert_eq!(
        globs(&r, "esm-modules"),
        [
            "**/*.mts",
            "**/*.mjs",
            "**/*.{ts,tsx,js,jsx}",
            "!legacy/**/*.{ts,tsx,js,jsx}"
        ]
    );
}

#[test]
fn a_code_config_is_never_evaluated() {
    let r = roles_of(
        &[(
            "vitest.config.ts",
            "export default { test: { include: ['spec/**/*.ts'] } }\n",
        )],
        None,
    );
    assert_eq!(
        globs(&r, "ts-tests"),
        globs(&roles_of(&[], None), "ts-tests"),
        "@ts-tests stays at Forge's defaults"
    );
    assert_eq!(sources(&r, "ts-tests")[0], "forge default");
}

#[test]
fn forge_yaml_adds_or_sets() {
    let mut cfg = IndexMap::new();
    cfg.insert(
        "python-tests".to_string(),
        RoleChange {
            add: Some(vec!["integration/**/check_*.py".into()]),
            set: None,
        },
    );
    cfg.insert(
        "alembic-migrations".to_string(),
        RoleChange {
            add: None,
            set: Some(vec!["db/revisions/**".into()]),
        },
    );
    let r = roles_of(
        &[("alembic.ini", "[alembic]\nscript_location = db\n")],
        Some(&cfg),
    );
    let py = globs(&r, "python-tests");
    assert_eq!(py.last().unwrap(), "integration/**/check_*.py");
    assert_eq!(py[0], "**/test_*.py", "add keeps the defaults");
    assert_eq!(
        globs(&r, "alembic-migrations"),
        ["db/revisions/**"],
        "set replaces the tool's config too"
    );
    assert_eq!(sources(&r, "alembic-migrations"), ["forge.yaml"]);
}

#[test]
fn a_role_holds_the_roles_part_of_it_and_forge_yaml_changes_either() {
    let change = |add: Option<&str>, set: Option<&str>| RoleChange {
        add: add.map(|a| vec![a.to_string()]),
        set: set.map(|s| vec![s.to_string()]),
    };
    // a part's own change reaches the role it is part of
    let mut cfg = IndexMap::new();
    cfg.insert("python-venv".to_string(), change(None, Some("**/.env/**")));
    cfg.insert(
        "installed-dependencies".to_string(),
        change(Some("**/bower_components/**"), None),
    );
    let r = roles_of(&[], Some(&cfg));
    assert_eq!(
        globs(&r, "installed-dependencies"),
        ["**/node_modules/**", "**/.env/**", "**/bower_components/**"]
    );
    assert_eq!(
        sources(&r, "installed-dependencies"),
        ["forge default", "forge.yaml", "forge.yaml"]
    );
    // `set` on the role replaces its parts too
    let mut cfg = IndexMap::new();
    cfg.insert(
        "installed-dependencies".to_string(),
        change(None, Some("deps/**")),
    );
    let r = roles_of(&[], Some(&cfg));
    assert_eq!(globs(&r, "installed-dependencies"), ["deps/**"]);
    assert_eq!(globs(&r, "node-modules"), ["**/node_modules/**"]);
}

#[test]
fn unknown_roles_and_cycles_are_rejected() {
    let mut cfg = IndexMap::new();
    cfg.insert(
        "tests".to_string(),
        RoleChange {
            add: Some(vec!["x/**".into()]),
            set: None,
        },
    );
    let e = resolve_roles(builtin(), None, Some(&cfg)).unwrap_err();
    assert!(e.0.contains("unknown file role \"tests\""), "{e}");
    let mut cfg = IndexMap::new();
    cfg.insert(
        "env-template".to_string(),
        RoleChange {
            add: Some(vec!["@env-files".into()]),
            set: None,
        },
    );
    let e = resolve_roles(builtin(), None, Some(&cfg)).unwrap_err();
    assert!(e.0.contains("cycle"), "{e}");
    let mut cfg = IndexMap::new();
    cfg.insert(
        "docs".to_string(),
        RoleChange {
            add: Some(vec!["@nope".into()]),
            set: None,
        },
    );
    assert!(resolve_roles(builtin(), None, Some(&cfg)).is_err());
}

#[test]
fn a_role_includes_another_with_its_exclusions() {
    let r = resolve_roles(builtin(), None, None).unwrap();
    assert_eq!(
        globs(&r, "env-files"),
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
    // !@role excludes its files; a role with exclusions cannot be negated
    let (g, _) = expand_globs(&["**/*.py".into(), "!@python-tests".into()], &r).unwrap();
    assert_eq!(
        g,
        [
            "**/*.py",
            "!**/test_*.py",
            "!**/*_test.py",
            "!**/conftest.py"
        ]
    );
    assert!(expand_globs(&["!@env-files".into()], &r).is_err());
}

fn rule(v: serde_json::Value) -> Rule {
    serde_json::from_value(v).unwrap()
}

#[test]
fn roles_in_rules_become_their_patterns() {
    let r = resolve_roles(builtin(), None, None).unwrap();
    let ru = rule(json!({
        "id": "x/y",
        "description": "d",
        "scope": {"language": "python", "files": ["**/*.py", "!@alembic-migrations"]},
        "enforce": [{"target": "check", "stage": "lint", "run": "true", "when_changed": ["@compose"]}],
    }));
    let (out, empty) = apply_roles(&ru, &r).unwrap();
    assert!(empty.is_empty());
    assert_eq!(
        out.scope.files.unwrap(),
        ["**/*.py", "!alembic/versions/**", "!migrations/versions/**"]
    );
    let Target::Check(c) = &out.enforce[0] else {
        panic!()
    };
    assert_eq!(c.when_changed.as_ref().unwrap()[0], "**/compose*.yaml");
}

#[test]
fn a_rule_on_a_role_without_patterns_is_reported_empty() {
    let r = resolve_roles(builtin(), None, None).unwrap();
    let ru = rule(json!({
        "id": "x/y",
        "description": "d",
        "scope": {"language": "typescript", "files": ["@typeorm-datasource"]},
        "enforce": [{"target": "check", "stage": "migration", "run": "true"}],
    }));
    let (out, empty) = apply_roles(&ru, &r).unwrap();
    assert_eq!(empty, ["typeorm-datasource"]);
    assert!(
        out.scope.files.unwrap().is_empty(),
        "it never runs on other files"
    );
}

#[test]
fn a_quoted_at_word_in_a_check_command_is_text() {
    let ru = rule(json!({
        "id": "x/y",
        "description": "d",
        "scope": {"language": "any"},
        "enforce": [{"target": "check", "stage": "lint", "run": "grep -q '@apply' x.css && forge_role @dockerfile Dockerfile"}],
    }));
    assert_eq!(roles_of_rule(&ru), ["dockerfile"]);
}

#[test]
fn a_where_module_naming_a_role_is_its_files_modules() {
    let mut cfg = IndexMap::new();
    cfg.insert(
        "wrangler-types".to_string(),
        RoleChange {
            add: None,
            set: Some(vec!["src/worker-configuration.d.ts".into()]),
        },
    );
    let r = resolve_roles(builtin(), None, Some(&cfg)).unwrap();
    let ru = rule(json!({
        "id": "x/y",
        "description": "d",
        "scope": {"language": "typescript"},
        "enforce": [{"target": "ast-grep", "mode": "forbid", "rule": {"pattern": "$E.x"},
                     "where": {"E": {"type": {"module": "@wrangler-types", "name": "Env"}}}}],
    }));
    let (out, _) = apply_roles(&ru, &r).unwrap();
    let Target::AstGrep(a) = &out.enforce[0] else {
        panic!()
    };
    let w = serde_json::to_value(a.where_.as_ref().unwrap()).unwrap();
    assert_eq!(
        w["E"]["type"]["module"],
        json!(["src/worker-configuration"]),
        "TypeScript: the path without its extension"
    );
    // a role of globs cannot be a where module
    let ru = rule(json!({
        "id": "x/y",
        "description": "d",
        "scope": {"language": "python"},
        "enforce": [{"target": "ast-grep", "mode": "forbid", "rule": {"pattern": "$E.x"},
                     "where": {"E": {"type": {"module": "@python-tests"}}}}],
    }));
    let e = apply_roles(&ru, &resolve_roles(builtin(), None, None).unwrap()).unwrap_err();
    assert!(e.0.contains("must be files, not globs"), "{e}");
}

#[test]
fn a_rule_naming_an_unknown_role_is_rejected_when_loaded() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join(".forge/rules");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("no-x.yaml"),
        "id: local/no-x\ndescription: No x.\nscope: {language: python, files: [\"@nope\"]}\nenforce:\n  - target: grep\n    mode: forbid\n    pattern: \"x\"\nexamples:\n  match: [\"x\"]\n  no_match: [\"y\"]\n",
    )
    .unwrap();
    let cache = t.path().join("cache");
    let e = forge_packs::load(
        Some(t.path()),
        forge_packs::Options {
            cache_dir: Some(Path::new(&cache)),
        },
    )
    .unwrap_err();
    assert!(e.to_string().contains("unknown file role @nope"), "{e}");
}

// ---- the config vocabulary, on roles of the test's own

/// One role from its YAML, alone.
fn role_defs(yaml: &str) -> forge_packs::RoleDefs {
    let v = forge_packs::yaml::parse_strict(yaml).unwrap().value;
    forge_packs::schema::validate(forge_packs::schema::Kind::Role, &v).unwrap();
    let r: forge_packs::Role = serde_json::from_value(v).unwrap();
    [(r.name.clone(), r)].into_iter().collect()
}

/// The role `t` of `yaml` in a repository holding `files`: its patterns (with their sources)
/// and notes.
fn t_role(yaml: &str, files: &[(&str, &str)]) -> (Vec<(String, String)>, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut list = Vec::new();
    for (p, text) in files {
        let path = tmp.path().join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        list.push((*p).to_string());
    }
    let r = resolve_roles(
        &role_defs(yaml),
        Some(&RoleInputs {
            repo: tmp.path(),
            files: &list,
        }),
        None,
    )
    .unwrap();
    let t = &r["t"];
    (
        t.globs()
            .into_iter()
            .zip(t.patterns.iter().map(|p| p.source.clone()))
            .collect(),
        t.notes.clone(),
    )
}

fn pats(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn config_keys_lists_paths_and_when() {
    let yaml = r#"
name: t
description: d
default: ["d/**"]
config:
  - from: [{file: c.json, json: apps}]
    values:
      files: {key: "*.a|b.f", list: true, path: repo, nonempty: true}
    when: [files]
    patterns: ["{files}"]
"#;
    let (p, _) = t_role(
        yaml,
        &[(
            "c.json",
            r#"{"apps": {"x": {"a": {"f": "./x.json"}, "b": {"f": "no"}}, "y": {"b": {"f": "y/../z.json"}}, "z": {"b": {"f": "."}}, "w": {"b": {"f": "../out"}}}}"#,
        )],
    );
    assert_eq!(p, pats(&[("x.json", "c.json"), ("z.json", "c.json")]));
    // nothing usable: the part does not apply, the default stays
    let (p, _) = t_role(
        yaml,
        &[("c.json", r#"{"apps": {"w": {"b": {"f": "/abs"}}}}"#)],
    );
    assert_eq!(p, pats(&[("d/**", "forge default")]));
}

#[test]
fn config_split_fail_and_raw_note() {
    let yaml = r#"
name: t
description: d
default: ["d/**"]
config:
  - from: [{file: c.ini, ini: s}, {file: c.toml, toml: s}]
    values:
      dirs:
        key: dirs
        list: true
        split: {by: sep, default: space, map: {space: whitespace, colon: ":"}, other: ",", in: [c.ini]}
        path: repo
        invalid: fail
        note: "{source}: dirs {raw} is not a path"
    patterns: ["{dirs}/**"]
"#;
    let ini = |body: &str| t_role(yaml, &[("c.ini", &format!("[s]\n{body}"))]);
    assert_eq!(
        ini("dirs = a b\n").0,
        pats(&[("a/**", "c.ini"), ("b/**", "c.ini")])
    );
    assert_eq!(ini("dirs = a:b\nsep = colon\n").0.len(), 2);
    assert_eq!(ini("dirs = a,b\nsep = other\n").0.len(), 2);
    let (p, n) = ini("dirs = a /abs\n");
    assert_eq!(
        p,
        pats(&[("d/**", "forge default")]),
        "one invalid item: the part fails"
    );
    assert_eq!(n, [r#"c.ini: dirs "a /abs" is not a path"#]);
    // `in`: a TOML string splits on whitespace whatever `sep` says
    let (p, _) = t_role(
        yaml,
        &[("c.toml", "[s]\ndirs = \"x/a:b c\"\nsep = \"colon\"\n")],
    );
    assert_eq!(p, pats(&[("x/a:b/**", "c.toml"), ("c/**", "c.toml")]));
}

#[test]
fn config_regex_sources_prefixes_drop_notes_and_otherwise() {
    let yaml = r#"
name: t
description: d
default: ["d/**"]
config:
  - from: [{file: a.conf, regex: '(?m)^loc\s*=\s*(.+)$'}]
    values:
      dirs:
        list: true
        split: {sep: ","}
        skip_empty: true
        strip_prefix: "fs:"
        path: repo
        note: "{source}: {value} is not a directory"
    when: [dirs]
    patterns: ["{dirs}/*.sql"]
    otherwise: ["o/*.sql"]
  - patterns: ["s/*.sql"]
"#;
    let (p, n) = t_role(yaml, &[("a.conf", "loc = fs:x , ,cp:y\n")]);
    assert_eq!(
        p,
        pats(&[("x/*.sql", "a.conf"), ("s/*.sql", "forge default")])
    );
    assert_eq!(n, [r#"a.conf: "cp:y" is not a directory"#]);
    let (p, _) = t_role(yaml, &[("a.conf", "nothing here\n")]);
    assert_eq!(
        p,
        pats(&[("o/*.sql", "forge default"), ("s/*.sql", "forge default")]),
        "the regex does not match: otherwise; a static part always applies"
    );
}

#[test]
fn config_matches_module_paths_unless_and_merged_tables() {
    let yaml = r#"
name: t
description: d
default: ["d/**"]
config:
  - from:
      - {file: p.ini, ini: tool, even_empty: true}
      - {file: p.toml, toml: [tool.opts, tool]}
    values:
      skip: {key: skip}
      m: {key: M, matches: '^[a-z.]+$', invalid: fail, module_path: true}
    unless: [skip]
    patterns: ["{m}.py"]
"#;
    let (p, n) = t_role(
        yaml,
        &[("p.toml", "[tool]\nM = \"a.b\"\n[tool.opts]\nM = \"x.y\"\n")],
    );
    assert_eq!(p, pats(&[("a/b.py", "p.toml")]), "later tables win");
    assert!(n.is_empty());
    assert_eq!(
        t_role(yaml, &[("p.toml", "[tool]\nM = \"A.b\"\n")]).0,
        pats(&[("d/**", "forge default")])
    );
    assert_eq!(
        t_role(yaml, &[("p.toml", "[tool]\nM = \"a\"\nskip = \"\"\n")]).0,
        pats(&[("d/**", "forge default")]),
        "unless: the key is there"
    );
    // an even_empty source wins as soon as its file exists
    assert_eq!(
        t_role(
            yaml,
            &[("p.ini", "[other]\n"), ("p.toml", "[tool]\nM = \"a\"\n")]
        )
        .0,
        pats(&[("d/**", "forge default")])
    );
}

#[test]
fn config_value_sources_defaults_dirnames_and_kinds() {
    let yaml = r#"
name: t
description: d
default: ["d/**"]
config:
  - from: [{file: m.json, json: s, is: string}, {exists: plan}]
    values:
      dir: {path: repo, dirname_if: '\.x$', invalid: fail}
      top: {from: {file: c.ini, ini: core}, key: top, path: repo, default: "t"}
    patterns: ["{top}/{dir}/m/**"]
"#;
    assert_eq!(
        t_role(yaml, &[("m.json", r#"{"s": "db/a.x"}"#)]).0,
        pats(&[("t/db/m/**", "m.json")])
    );
    assert_eq!(
        t_role(
            yaml,
            &[
                ("m.json", r#"{"s": 3}"#),
                ("plan", ""),
                ("c.ini", "[core]\ntop = .\n")
            ]
        )
        .0,
        pats(&[("plan/m/**", "plan")]),
        "not a string: the next source; an empty segment collapses"
    );
}

#[test]
fn config_each_file_with_nested_regexes() {
    let yaml = r#"
name: t
description: d
default: []
config:
  - from: [{exists: s}]
    values:
      dir: {path: repo}
    each:
      files: ["{dir}/**/*.p"]
      matches: '/[a-z]+\.p$'
      values:
        out: {regex: ['(?m)^block \{([^}]*)\}', 'out = (\S+)'], list: true, path: file}
      when: [out]
      patterns: ["{out}/**"]
"#;
    let (p, _) = t_role(
        yaml,
        &[
            (
                "s/a.p",
                "block {\n out = ../g1\n out = ignored\n}\nblock {\n out = g2\n}\n",
            ),
            ("s/sub/b.p", "block {\n out = ../../../x\n}\n"),
            ("s/C.p", "block {\n out = g3\n}\n"),
        ],
    );
    assert_eq!(p, pats(&[("g1/**", "s/a.p"), ("s/g2/**", "s/a.p")]));
}

#[test]
fn config_nearest_manifest() {
    let yaml = r#"
name: t
description: d
default: ["**/*.m"]
config:
  - nearest: {file: man.json, skip: [vendor], json: kind, equals: on}
    patterns: ["**/*.m", "{dir}/**/*.s"]
"#;
    let (p, _) = t_role(
        yaml,
        &[
            ("a/man.json", r#"{"kind": "on"}"#),
            ("a/b/man.json", r#"{"kind": "off"}"#),
            ("c/man.json", "{}"),
            ("vendor/v/man.json", r#"{"kind": "on"}"#),
        ],
    );
    assert_eq!(
        p,
        pats(&[
            ("**/*.m", "man.json"),
            ("a/**/*.s", "man.json"),
            ("!a/b/**/*.s", "man.json")
        ])
    );
    assert_eq!(
        t_role(yaml, &[("c/man.json", "{}")]).0,
        pats(&[("**/*.m", "forge default")])
    );
}
