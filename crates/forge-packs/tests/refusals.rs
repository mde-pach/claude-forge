//! Load refusals (spec 02–06), each a set of pack files loaded from a repository beside the bundled packs, with the code
//! this Forge is built with: what `forge pack validate` reports, without a process or a sandbox per case. Each
//! module is the behaviour-suite file (crates/forge-tests/tests/forge) the cases came from; that suite keeps what
//! needs a command: the message as printed, the exit code, the commands a load issue stops, the positive halves.

use std::cell::RefCell;
use std::sync::LazyLock;

use forge_check::AstGrammars;
use forge_packs::{BundledChecks, Catalog, FileTree, Inputs, IssueLevel};
use forge_sdk::action::{ActionRequest, ActionResponse};
use forge_sdk::{Built, Ports, Registry, kind};
use forge_tests::Pack;
use forge_tests::yaml::Doc;
use serde_json::{Value, json};

/// The code compiled into this Forge, composed as the binary composes it (crates/forge-cli/src/code.rs).
static REGISTRY: LazyLock<Registry> = LazyLock::new(registry);

fn registry() -> Registry {
    let mut registry = Registry::new();
    forge_ecosystems::register(&mut registry);
    forge_extensions::register(&mut registry);
    forge_check::register(&mut registry);
    registry.builtins(forge_guard::builtins());
    registry
}

/// The files of a repository's `.forge/`, with the harness's `Project` vocabulary for packs and load issues.
#[derive(Default)]
pub(crate) struct Load {
    files: RefCell<Vec<(String, Vec<u8>)>>,
}

impl Load {
    pub(crate) fn new() -> Self {
        Load::default()
    }

    /// Adds `pack` below `.forge/packs/`.
    pub(crate) fn pack(&self, pack: &Pack) -> &Self {
        let files = pack.files().into_iter().map(|(rel, text)| (format!("packs/{rel}"), text.into_bytes()));
        self.files.borrow_mut().extend(files);
        self
    }

    /// Project items: the item files of `items` (a pack's layout, no `pack.yaml`) below `.forge/`.
    fn items(&self, items: Pack) -> &Self {
        let files = items.files().into_iter().skip(1).map(|(path, text)| (path[1..].to_owned(), text.into_bytes()));
        self.files.borrow_mut().extend(files);
        self
    }

    /// A project rule, `.forge/rules/<rel>.yaml`.
    pub(crate) fn rule(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").rule(rel, doc))
    }

    /// Whether the load failed, and its load issues as `forge pack validate --json` prints them.
    #[expect(clippy::disallowed_methods, reason = "the refusal fixtures are checked against the loader itself")]
    fn issues(&self) -> (bool, Vec<Value>) {
        let repo = tempfile::tempdir().expect("a temporary directory");
        for (rel, bytes) in self.files.borrow().iter() {
            let path = repo.path().join(".forge").join(rel);
            std::fs::create_dir_all(path.parent().expect("a file below .forge/")).expect("its directory");
            std::fs::write(path, bytes).expect("the file");
        }
        let inputs = Inputs {
            bundled: FileTree::bundled(),
            project: FileTree::project(repo.path()).expect("the repository reads"),
            bundled_checks: BundledChecks::Trusted,
        };
        let inventory = Built { registry: &REGISTRY, grammars: &AstGrammars };
        let (failed, issues) = match Catalog::load(&inputs, &inventory) {
            Ok(c) => (false, c.warnings().iter().cloned().collect::<Vec<_>>()),
            Err(issues) => (true, issues.into_vec()),
        };
        let json = issues
            .iter()
            .filter(|i| i.level == IssueLevel::Error)
            .map(|i| json!({"file": i.file, "pointer": i.pointer, "message": i.message}))
            .collect();
        (failed, json)
    }

    /// The load issues, of which there must be one.
    #[track_caller]
    pub(crate) fn load_errors(&self) -> Vec<Value> {
        let (failed, issues) = self.issues();
        assert!(failed && !issues.is_empty(), "the packs load");
        issues
    }

    /// Asserts the packs load.
    #[track_caller]
    pub(crate) fn assert_loads(&self) -> &Self {
        let (failed, issues) = self.issues();
        assert!(!failed, "{issues:#?}");
        self
    }

    /// Asserts a load issue in a file whose path ends with `file`, whose message contains `message`.
    #[track_caller]
    pub(crate) fn assert_refused(&self, file: &str, message: &str) -> &Self {
        let issues = self.load_errors();
        assert!(
            issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(file))
                && i["message"].as_str().is_some_and(|m| m.contains(message))),
            "no load issue in {file} saying {message:?}: {issues:#?}"
        );
        self
    }

    /// Asserts a load issue in a file whose path contains `file`, at a JSON pointer starting with `pointer`; returns
    /// it.
    #[track_caller]
    pub(crate) fn assert_refused_at(&self, file: &str, pointer: &str) -> Value {
        let issues = self.load_errors();
        issues
            .iter()
            .find(|i| {
                i["file"].as_str().is_some_and(|f| f.contains(file))
                    && i["pointer"].as_str().is_some_and(|ptr| ptr.starts_with(pointer))
            })
            .cloned()
            .unwrap_or_else(|| panic!("no load issue in {file} at {pointer}: {issues:#?}"))
    }

    /// Asserts a load issue whose message contains `text`; returns it.
    #[track_caller]
    pub(crate) fn assert_refused_saying(&self, text: &str) -> Value {
        let issues = self.load_errors();
        issues
            .iter()
            .find(|i| i["message"].as_str().is_some_and(|m| m.contains(text)))
            .cloned()
            .unwrap_or_else(|| panic!("no load issue saying {text:?}: {issues:#?}"))
    }
}

/// 02.47: what is wrong with the code compiled into Forge stops the load, whichever pack a repository loads.
#[test]
#[expect(clippy::disallowed_methods, reason = "the loader is given a registry of the test's own")]
fn s02_47_a_registry_that_disagrees_with_the_packs_is_refused() {
    let mut registry = registry();
    let check = |_: &ActionRequest, _: &Ports<'_>| ActionResponse::skipped("a test");
    registry.add::<kind::Check>("condor", check).data::<Vec<String>>("docker");
    registry.add::<kind::Check>("nobody", check);
    let inputs =
        Inputs { bundled: FileTree::bundled(), project: FileTree::empty(), bundled_checks: BundledChecks::Trusted };
    let loaded = Catalog::load(&inputs, &Built { registry: &registry, grammars: &AstGrammars });
    let said: Vec<String> = loaded.err().into_iter().flat_map(|i| i.into_vec()).map(|i| i.message).collect();
    for issue in [
        "the check code condor is registered twice (02.47)",
        "the data docker is given two different schemas (02.47)",
        "the check code condor reads the data docker, which its code entry does not declare (02.47)",
        "the check extension nobody is compiled into Forge but no bundled pack declares it (02.47)",
    ] {
        assert!(said.iter().any(|m| m == issue), "{issue}: {said:#?}");
    }
}

/// From crates/forge-tests/tests/forge/s02_packs/activation.rs.
mod s02_packs_activation {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    #[test]
    fn s02_4_roles_tools_and_command_models_are_defined_once_per_kind() {
        let p = Project::new();
        let role = json!({"description": "Shared files.", "files": ["shared/**"]});
        p.pack(&Pack::new("one").role("shared", role.clone()));
        p.pack(&Pack::new("two").role("shared", role));
        p.assert_refused_at("roles/shared.yaml", "");

        // a role, a tool and a command model may share a stem
        let q = Project::new();
        q.pack(
            &Pack::new("acme")
                .role("thing", json!({"description": "Thing files.", "files": ["thing/**"]}))
                .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
                .command("thing", json!({"options": {"value": ["-c"]}})),
        );
        q.assert_loads();
    }
    #[test]
    fn s02_5_a_rule_and_a_policy_share_one_namespace() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("guard", marker_rule()).policy("guard", no_rm_policy()));
        p.assert_refused_saying("acme/guard");
    }
    #[test]
    fn s02_7_a_project_pack_cannot_take_a_bundled_packs_id() {
        let p = Project::new();
        p.pack(&Pack::new("gitlab-ci"));
        p.assert_refused_at(".forge/packs/gitlab-ci/pack.yaml", "");
    }
    #[test]
    fn s02_69_a_pack_id_cannot_equal_an_item_id() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("uv", marker_rule()).child(Pack::new("uv")));
        p.assert_refused_saying("acme/uv");
    }
    #[test]
    fn s02_15_mirrored_nestings_are_refused() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .child(Pack::new("flask").child(Pack::new("sqlalchemy")))
                .child(Pack::new("sqlalchemy").child(Pack::new("flask"))),
        );
        let issue = p.assert_refused_saying("sqlalchemy");
        let message = issue["message"].as_str().unwrap_or_default();
        assert!(message.contains("flask"), "{issue:#}");
    }
    #[test]
    fn s02_6_ids_and_stems_are_lower_kebab_case() {
        let p = Project::new();
        p.pack(&marked("Acme"));
        p.assert_refused_at("Acme", "");

        let q = Project::new();
        q.pack(&Pack::new("acme").rule("No_Mark", marker_rule()));
        q.assert_refused_at("No_Mark.yaml", "");
    }
    #[test]
    fn s02_16_a_packs_atom_naming_the_pack_itself_or_its_subtree_is_refused() {
        let itself = Project::new();
        itself.pack(&Pack::new("one").when(json!({"packs": ["one"]})));
        itself.assert_refused_at(".forge/packs/one/pack.yaml", "/when");

        let subtree = Project::new();
        subtree.pack(&Pack::new("one").when(json!({"packs": ["one/sub"]})).child(Pack::new("sub")));
        subtree.assert_refused_at(".forge/packs/one/pack.yaml", "/when");
    }
}

/// From crates/forge-tests/tests/forge/s02_packs/items.rs.
mod s02_packs_items {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// A rule whose `run` enforcement calls the bundled `check` extension `docker-nonroot` (declared by `docker`).
    fn nonroot_rule() -> Value {
        json!({
            "description": "Images run as a non-root user.",
            "scope": {"files": ["**/Dockerfile"]},
            "enforce": [{"run": {"phase": "lint", "whole": {"extension": "docker-nonroot"}}}],
            "tests": {"match": [{"files": {"Dockerfile": "FROM alpine:3.20\n"}}]},
        })
    }

    /// A marker rule (`MARK` in `.txt` files) that replaces `ids`.
    fn replacing(ids: &[&str]) -> Value {
        let mut rule = grep_rule_in("No STRICT-MARK in text files.", "MARK", &["**/*.txt"], "MARK\n");
        rule["replaces"] = json!(ids);
        rule
    }

    #[test]
    fn s02_22_a_replacement_names_a_known_item_of_its_kind() {
        let unknown = Project::new();
        unknown.pack(&Pack::new("acme").rule("strict-marker", replacing(&["acme/nothing"])));
        unknown.assert_refused_at(".forge/packs/acme/rules/strict-marker.yaml", "/replaces");

        let other_kind = Project::new();
        other_kind.pack(
            &Pack::new("acme")
                .capability("helper", capability("A helper procedure.", "Do it this way.\n"))
                .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/helper"]))),
        );
        other_kind.assert_refused_at(".forge/packs/acme/sub/rules/strict-marker.yaml", "/replaces");

        // rules and policies count as one kind
        let policy = Project::new();
        policy.pack(
            &Pack::new("acme")
                .policy("no-rm", no_rm_policy())
                .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/no-rm"]))),
        );
        policy.assert_loads();
    }
    #[test]
    fn s02_25_a_project_rule_names_a_loaded_pack_and_no_pack_id() {
        let p = Project::new();
        p.rule("nowhere/extra", marker_rule());
        p.assert_refused_at(".forge/rules/nowhere/extra.yaml", "");

        let q = Project::new();
        q.pack(&Pack::new("acme"));
        q.rule("acme", marker_rule());
        q.assert_refused_at(".forge/rules/acme.yaml", "");
    }
    #[test]
    fn s02_30_a_project_tool_overrides_a_bundled_one_and_is_defined_once() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .tool("ast-grep", json!({"description": "The project's own ast-grep.", "source": ["path"]})),
        );
        p.assert_loads();

        let q = Project::new();
        q.pack(&Pack::new("one").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
        q.pack(&Pack::new("two").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
        q.assert_refused_at("tools/thing.yaml", "");
    }
    #[test]
    fn s02_33_a_tool_and_a_command_model_may_share_an_id_but_not_two_models() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
                .command("thing", json!({"options": {"value": ["-c"]}})),
        );
        p.assert_loads();

        let q = Project::new();
        q.pack(&Pack::new("one").command("thing", json!({"options": {"value": ["-c"]}})));
        q.pack(&Pack::new("two").command("thing", json!({"options": {"value": ["-c"]}})));
        q.assert_refused_at("commands/thing.yaml", "");
    }
    #[test]
    fn s02_34_a_pack_holds_only_its_file_kinds() {
        let p = Project::new();
        p.pack(&Pack::new("acme").file("README.md", "# acme\n"));
        p.assert_refused_at(".forge/packs/acme/README.md", "");
    }
    #[test]
    fn s02_35_subdirectories_are_child_packs_with_unreserved_names() {
        let p = Project::new();
        p.pack(&Pack::new("acme").file("misc/notes.yaml", "a: 1\n"));
        p.assert_refused_at(".forge/packs/acme/misc", "");

        let q = Project::new();
        q.pack(&Pack::new("acme").child(Pack::new("rules")));
        q.assert_refused_at(".forge/packs/acme/rules", "");
    }
    #[test]
    fn s02_38_data_is_read_by_a_consumer_in_its_schema() {
        let unread = Project::new();
        unread.pack(&Pack::new("acme").data("orphan", json!({"a": {"b": 1}})));
        unread.assert_refused_at(".forge/packs/acme/data/orphan.yaml", "");

        // `locks` is engine data (03.57): its entries need `files`, `default`, `manifest` and `command`
        let malformed = Project::new();
        malformed.pack(&Pack::new("acme").data("locks", json!({"thing": {"install": ["not", "text"]}})));
        malformed.assert_refused_at(".forge/packs/acme/data/locks.yaml", "/thing");
    }
    #[test]
    fn s02_42_a_project_pack_declares_no_code() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .field("code", json!([{"kind": "check", "name": "my-check", "description": "Checks things."}])),
        );
        p.assert_refused_at(".forge/packs/acme/pack.yaml", "/code");
    }
    #[test]
    fn s02_43_a_code_reference_resolves_to_a_declared_entry_of_its_kind() {
        let p = Project::new();
        let mut rule = nonroot_rule();
        rule["enforce"][0]["run"]["whole"]["extension"] = json!("no-such-check");
        p.pack(&Pack::new("acme").when(json!({"packs": ["docker"]})).rule("checked", rule));
        p.assert_refused_at(".forge/packs/acme/rules/checked.yaml", "/enforce/0");

        // `toml-packages` is a lock reader, not a check
        let q = Project::new();
        let mut rule = nonroot_rule();
        rule["enforce"][0]["run"]["whole"]["extension"] = json!("toml-packages");
        q.pack(&Pack::new("acme").when(json!({"packs": ["python"]})).rule("checked", rule));
        q.assert_refused_at(".forge/packs/acme/rules/checked.yaml", "/enforce/0");
    }
}

/// From crates/forge-tests/tests/forge/s02_packs/validation.rs.
mod s02_packs_validation {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    #[test]
    fn s02_54_a_reference_to_something_unknown_is_refused() {
        let pack = Project::new();
        pack.pack(&marked("acme").when(json!({"packs": ["nowhere"]})));
        pack.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

        let role = Project::new();
        role.pack(
            &Pack::new("acme").rule("in-role", grep_rule_at("No MARK.", "MARK", &["@no-such-role"], "a.txt", "MARK\n")),
        );
        role.assert_refused_at(".forge/packs/acme/rules/in-role.yaml", "/scope");

        let fact = Project::new();
        fact.pack(&marked("acme").when(json!({"facts": {"no.such.fact": "x"}})));
        fact.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

        let tool = Project::new();
        tool.pack(&Pack::new("acme").rule(
            "tooled",
            json!({
                "description": "Runs a tool nobody defines.",
                "enforce": [{"run": {"phase": "lint", "whole": {"tool": "no-such-tool", "op": "lint"}}}],
                "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
            }),
        ));
        tool.assert_refused_at(".forge/packs/acme/rules/tooled.yaml", "/enforce/0");
    }
    #[test]
    fn s02_55_bad_regexes_and_ranges_are_refused() {
        let regex = Project::new();
        regex.pack(&Pack::new("acme").rule("broken", grep_rule_in("No MARK.", "MARK(", &["**/*.txt"], "MARK(\n")));
        regex.assert_refused_at(".forge/packs/acme/rules/broken.yaml", "/enforce/0");

        let range = Project::new();
        range
            .pack(&marked("acme").when(json!({"dep": {"ecosystem": "npm", "name": "react", "version": ">>>18 nope"}})));
        range.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    }
    /// A value its type refuses is reported at its field, not at the file (02.52).
    #[test]
    fn s02_55_a_bad_regex_in_a_role_is_reported_at_its_field() {
        let p = Project::new();
        let each = json!({"files": ["*.toml"], "matches": "MARK(", "values": {}, "patterns": ["src/**"]});
        p.pack(
            &Pack::new("acme")
                .role("notes", json!({"description": "Notes.", "files": ["notes/**"], "config": [{"each": each}]})),
        );
        let issue = p.assert_refused_at(".forge/packs/acme/roles/notes.yaml", "/config/0/each/matches");
        let message = issue["message"].as_str().unwrap_or_default();
        assert!(message.contains("the regular expression \"MARK(\" does not compile"), "{message}");
    }
    #[test]
    fn s02_68_a_marker_is_true_or_absent() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "prose": false})),
        );
        p.assert_refused_at(".forge/packs/acme/roles/notes.yaml", "/prose");

        let q = Project::new();
        q.pack(
            &Pack::new("acme")
                .role("notes", json!({"description": "Notes.", "files": ["notes/**"], "marks": ["prose"]})),
        );
        q.assert_loads();
    }
    #[test]
    fn s02_56_settings_is_one_shape_of_the_subset() {
        let p = Project::new();
        p.pack(&Pack::new("acme").field(
            "settings",
            // an object with `properties` takes no other key, `type` included
            json!({"properties": {"level": {"type": "string", "enum": ["low", "high"]}}}),
        ));
        p.assert_loads();

        let q = Project::new();
        q.pack(
            &Pack::new("acme")
                .field("settings", json!({"type": "object", "properties": {"ratio": {"type": "number"}}})),
        );
        q.assert_refused_at(".forge/packs/acme/pack.yaml", "/settings");

        let r = Project::new();
        r.pack(
            &Pack::new("acme").field(
                "settings",
                json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]}),
            ),
        );
        r.assert_refused_at(".forge/packs/acme/pack.yaml", "/settings");
    }
    #[test]
    fn s02_48_yaml_is_plain_core_schema() {
        let anchors = Project::new();
        anchors.pack(&Pack::new("acme").rule(
            "anchored",
            "description: &d No MARK.\nhint: *d\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
        ));
        anchors.assert_refused_at(".forge/packs/acme/rules/anchored.yaml", "");

        let tags = Project::new();
        tags.pack(&Pack::new("acme").rule(
            "tagged",
            "description: !custom No MARK.\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
        ));
        tags.assert_refused_at(".forge/packs/acme/rules/tagged.yaml", "");

        let duplicate = Project::new();
        duplicate.pack(&Pack::new("acme").rule(
            "twice",
            "description: No MARK.\ndescription: No MARK again.\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
        ));
        duplicate.assert_refused_at(".forge/packs/acme/rules/twice.yaml", "");

        // core schema: `yes` is a string, so it is not the marker value `true`
        let yes = Project::new();
        yes.pack(&Pack::new("acme").rule(
            "yes",
            "description: No MARK.\nenforce:\n  - grep: {pattern: MARK, prose: yes}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
        ));
        yes.assert_refused_at(".forge/packs/acme/rules/yes.yaml", "/enforce/0/grep/prose");
    }
    #[test]
    fn s02_49_an_undefined_field_is_refused() {
        for field in ["id", "name", "tool", "colour"] {
            let p = Project::new();
            let mut rule = marker_rule();
            rule[field] = json!("x");
            p.pack(&Pack::new("acme").rule("marker", rule));
            p.assert_refused_at(".forge/packs/acme/rules/marker.yaml", &format!("/{field}"));
        }
    }
}

/// From crates/forge-tests/tests/forge/s03_conditions/conditions.rs.
mod s03_conditions_conditions {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::report::entry;
    use forge_tests::{Pack, Value, json, merge};

    #[test]
    fn s03_6_a_plan_time_site_refuses_run_atoms_and_machine_facts() {
        let p = Project::new();
        p.pack(&marked_when("acme", json!({"env": {"var": "ACME_X"}})));
        let issue = p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
        assert!(issue["message"].as_str().unwrap_or_default().contains("env"), "{issue:#}");

        let q = Project::new();
        q.pack(&facts_pack());
        q.pack(&marked_when("acme", json!({"facts": {"acme.mode": "on"}})));
        let issue = q.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
        assert!(issue["message"].as_str().unwrap_or_default().contains("acme.mode"), "{issue:#}");
    }
    #[test]
    fn s03_7_an_atom_a_site_does_not_allow_is_refused() {
        // `rules` is allowed only in a setup's and a setup action's `when`
        let p = Project::new();
        p.pack(&marked_when("acme", json!({"rules": ["acme/marker"]})));
        p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

        // a signal's `when` takes no `packs` atom
        let q = Project::new();
        q.pack(&Pack::new("acme").ecosystem(json!({
            "facts": {"acme.kind": {"description": "A kind.", "otherwise": "none"}},
            "signals": {"acme.kind": [{"rank": 10, "value": "a", "when": {"packs": ["code"]}}]},
        })));
        q.assert_refused_at(".forge/packs/acme/ecosystem.yaml", "/signals");
    }
    #[test]
    fn s03_8_a_fact_atom_names_a_value_the_fact_can_take() {
        let p = Project::new();
        p.pack(&facts_pack());
        p.pack(&marked_when("acme", json!({"facts": {"acme.kind": "purple"}})));
        p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

        let q = Project::new();
        q.pack(&facts_pack());
        q.pack(&marked_when("acme", json!({"facts": {"acme.kind": ["a", "none"]}})));
        q.assert_loads();
    }
}

/// From crates/forge-tests/tests/forge/s03_conditions/ecosystem_data.rs.
mod s03_conditions_ecosystem_data {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    #[test]
    fn s03_53_an_ecosystem_is_declared_once_and_referenced_declared() {
        let twice = Project::new();
        twice.pack(&Pack::new("one").ecosystem(json!({"ecosystems": {"acmeeco": {"description": "Test packages."}}})));
        twice.pack(&Pack::new("two").ecosystem(json!({"ecosystems": {"acmeeco": {"description": "Test packages."}}})));
        twice.assert_refused_saying("acmeeco");

        let undeclared = Project::new();
        undeclared.pack(&marked_when("acme", json!({"dep": {"ecosystem": "nowhere", "name": "x"}})));
        undeclared.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    }
    #[test]
    fn s03_54_an_ecosystems_code_names_resolve_to_known_code() {
        let p = Project::new();
        p.pack(&Pack::new("acme").ecosystem(json!({
            "ecosystems": {"acmeeco": {"description": "Test packages.", "names": "no-such-names"}},
        })));
        p.assert_refused_at(".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/names");

        // a project pack names python's code
        let q = Project::new();
        q.pack(&deps_ecosystem(json!({})));
        q.assert_loads();
    }
    #[test]
    fn s03_55_forms_and_readers_are_code_of_their_kind() {
        let p = Project::new();
        p.pack(&deps_ecosystem(
            json!({"dependencies": [{"rank": 10, "ecosystem": "acmedeps", "files": "deps.toml", "format": "toml",
                                     "read": [{"key": "deps", "form": "toml-packages"}]}]}),
        ));
        p.assert_refused_at("acmedeps/ecosystem.yaml", "/dependencies/0");

        let q = Project::new();
        q.pack(&deps_ecosystem(
            json!({"locks": [{"rank": 10, "ecosystem": "acmedeps", "manager": "acmepm", "lock": "deps.lock", "manifest": "deps.toml", "reader": "requirements"}]}),
        ));
        q.assert_refused_at("acmedeps/ecosystem.yaml", "/locks/0");
    }
}

/// From crates/forge-tests/tests/forge/s03_conditions/roles.rs.
mod s03_conditions_roles {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// A role `name` with `fields` over the description.
    fn role(fields: Value) -> Value {
        forge_tests::merge(json!({"description": "Some files."}), fields)
    }

    #[test]
    fn s03_41_an_unknown_grammar_is_refused() {
        let p = Project::new();
        p.pack(&Pack::new("acme").ecosystem(json!({"languages": {
            "acmelang": {"description": "A language.", "files": ["*.acme"], "grammar": "no-such-grammar", "parses": ["acme"]},
        }})));
        p.assert_refused_at(".forge/packs/acme/ecosystem.yaml", "/languages/acmelang");
    }
    #[test]
    fn s03_44_a_roles_patterns_never_name_a_role() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .role("base", role(json!({"files": ["a/**"]})))
                .role("other", role(json!({"files": ["@base"]}))),
        );
        p.assert_refused_at(".forge/packs/acme/roles/other.yaml", "/files");
    }
    #[test]
    fn s03_45_part_of_names_a_known_role_without_cycles() {
        let unknown = Project::new();
        unknown.pack(&Pack::new("acme").role("part", role(json!({"files": ["a/**"], "part_of": ["nowhere"]}))));
        unknown.assert_refused_at(".forge/packs/acme/roles/part.yaml", "/part_of");

        let cycle = Project::new();
        cycle.pack(
            &Pack::new("acme")
                .role("one", role(json!({"files": ["a/**"], "part_of": ["two"]})))
                .role("two", role(json!({"files": ["b/**"], "part_of": ["one"]}))),
        );
        cycle.assert_refused_at(".forge/packs/acme/roles/", "/part_of");
    }
    /// A role's patterns name the values its part reads, and an environment's launch the tool (03.44, 03.66).
    #[test]
    fn s03_44_b_a_placeholder_no_value_gives_is_refused() {
        let config = |part: Value| {
            let p = Project::new();
            p.pack(&Pack::new("acme").role("notes", role(json!({"files": ["a/**"], "config": [part]}))));
            p
        };
        let from = json!([{"file": "a.json", "format": "json"}]);
        let values = json!({"dir": {"key": "dir"}});
        let file = ".forge/packs/acme/roles/notes.yaml";
        let pattern = config(json!({"from": from, "values": values, "patterns": ["{folder}/**"]}));
        let said = pattern.assert_refused_at(file, "/config/0/patterns/0");
        assert!(said["message"].as_str().is_some_and(|m| m.contains("{folder}")), "{said}");
        config(json!({"from": from, "values": values, "patterns": ["{dir}/**"], "needs": ["folder"]}))
            .assert_refused_at(file, "/config/0/needs/0");
        config(
            json!({"from": from, "values": {"dir": {"key": "dir", "note": "{file}: no"}}, "patterns": ["{dir}/**"]}),
        )
        .assert_refused_at(file, "/config/0/values/dir/note");

        let p = Project::new();
        p.pack(&Pack::new("t").ecosystem(json!({
            "ecosystems": {"acmeeco": {"description": "Test packages.", "manager": "acme.pm"}},
            "facts": {"acme.pm": {"description": "The package manager.", "otherwise": "none"}},
            "environments": [{"ecosystem": "acmeeco", "manager": "none", "launch": ["pm", "run", "{name}"]}],
        })));
        p.assert_refused_at(".forge/packs/t/ecosystem.yaml", "/environments/0/launch/2");
    }
    #[test]
    fn s03_51_role_markers_are_a_closed_list() {
        let p = Project::new();
        p.pack(&Pack::new("acme").role("gen", role(json!({"files": ["gen/**"], "marks": ["generated"]}))));
        p.assert_refused_at(".forge/packs/acme/roles/gen.yaml", "/marks/0");

        let q = Project::new();
        let markers =
            ["vendored", "non_source", "excluded", "tests", "prose", "tool_cache", "type_environment", "packaging"];
        let mut pack = Pack::new("acme");
        for (i, marker) in markers.iter().enumerate() {
            let mut fields = json!({"files": [format!("m{i}/**")]});
            fields["marks"] = json!([marker]);
            pack = pack.role(&format!("marked-{i}"), role(fields));
        }
        q.pack(&pack);
        q.assert_loads();
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/policies/guards.rs.
mod s04_rules_policies_guards {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// A policy whose one guard entry is decided by `decider`.
    fn decider_policy(description: &str, decision: &str, decider: &str) -> Value {
        json!({
            "description": description,
            "guards": [{"decision": decision, "decider": decider}],
            "tests": {"match": ["npx cowsay"], "no_match": ["true"]},
        })
    }

    #[test]
    fn s04_111_a_decider_has_its_own_decision() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .policy("deny-ephemeral", decider_policy("Fetched packages are refused.", "deny", "ephemeral-exec"))
                .policy(
                    "ask-manager",
                    json!({
                        "description": "Packages go through the manager.",
                        "guards": [{"decision": "ask", "decider": "package-manager", "fact": "python.pm"}],
                        "tests": {"match": ["pip install requests"], "no_match": ["true"]},
                    }),
                ),
        );
        p.assert_refused_at("acme/policies/deny-ephemeral.yaml", "/guards");
        p.assert_refused_at("acme/policies/ask-manager.yaml", "/guards");
    }

    #[test]
    fn s04_114_a_fact_without_its_decider_is_refused() {
        let p = Project::new();
        let mut policy = decider_policy("Packages go through the manager.", "deny", "package-manager");
        policy["guards"] = json!([{"decision": "deny", "command": {"name": "pip"}, "fact": "python.pm"}]);
        p.pack(&Pack::new("acme").policy("manager", policy));
        p.assert_refused_at("acme/policies/manager.yaml", "/guards/0/fact");
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/policies/permissions.rs.
mod s04_rules_policies_permissions {
    use super::Load as Project;
    use forge_tests::{Pack, json};

    #[rstest::rstest]
    #[case::unclosed("Read(docs/**", "is no permission rule: write Tool or Tool(specifier) (04.96)")]
    #[case::a_glob_that_does_not_compile("Read(docs/[a)", "docs/[a")]
    fn s04_96_a_malformed_permission_rule_is_refused(#[case] rule: &str, #[case] says: &str) {
        let p = Project::new();
        p.pack(&Pack::new("acme").policy(
            "paths",
            json!({
                "description": "These files are the person's.",
                "permissions": [{"decision": "deny", "rule": rule, "via": "hook"}],
                "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(a.md)"]},
            }),
        ));
        p.assert_refused("acme/policies/paths.yaml", says);
        p.assert_refused_at("acme/policies/paths.yaml", "/permissions");
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/rules/file_scope.rs.
mod s04_rules_rules_file_scope {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::Run;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// `rule` without its field `key`.
    fn drop_field(rule: &mut Value, key: &str) {
        if let Some(map) = rule.as_object_mut() {
            map.remove(key);
        }
    }

    #[test]
    fn s04_3_a_rule_without_enforcement_is_refused() {
        for enforce in [Some(json!([])), None] {
            let p = Project::new();
            let mut rule = marker_rule();
            match enforce {
                Some(empty) => rule["enforce"] = empty,
                None => {
                    drop_field(&mut rule, "enforce");
                }
            }
            p.pack(&Pack::new("acme").rule("marker", rule));
            p.assert_refused_at("acme/rules/marker.yaml", "");
        }
    }
    #[test]
    fn s04_4_an_entry_has_exactly_one_kind_and_no_unknown_field() {
        let p = Project::new();
        let mut rule = marker_rule();
        rule["enforce"] =
            json!([{"grep": {"pattern": "MARK"}, "files": {"says": "x", "forbidden": {"files": ["*.log"]}}}]);
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0");

        let p = Project::new();
        let mut rule = marker_rule();
        rule["enforce"] = json!([{}]);
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0");

        let p = Project::new();
        let mut rule = marker_rule();
        rule["enforce"][0]["grep"]["colour"] = json!("red");
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0/grep/colour");
    }
    #[test]
    fn s04_13_unmet_without_a_machine_fact_when_is_refused() {
        let p = Project::new();
        let mut rule = marker_rule();
        rule["unmet"] = json!("never says anything");
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/unmet");
    }
    #[test]
    fn s04_20_review_is_accepted_only_with_test_edits() {
        let p = Project::new();
        let mut rule = marker_rule();
        rule["review"] = json!("Is this change intended?");
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/review");

        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "kept-tests",
            json!({
                "description": "Existing tests are kept.",
                "review": "Did the task ask to change these tests?",
                "enforce": [{"run": {"phase": "test", "whole": {"function": "test-edits"}}}],
                "tests": {"match": [{"head": {"tests/a.txt": "one\n"}, "files": {"tests/a.txt": "two\n"}}]},
            }),
        ));
        p.assert_loads();
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/rules/files_run.rs.
mod s04_rules_rules_files_run {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::Run;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// A rule with one `files` enforcement and a `match` fixture case.
    fn files_rule(description: &str, files: Value) -> Value {
        json!({
            "description": description,
            "enforce": [{"files": files}],
            "tests": {"match": [{"head": {"a.txt": "one\n"}, "files": {"a.txt": "two\n"}}]},
        })
    }

    /// Appends an enforcement entry to `rule`'s `enforce`.
    fn push_enforce(rule: &mut Value, entry: Value) {
        if let Some(list) = rule["enforce"].as_array_mut() {
            list.push(entry);
        }
    }

    /// A rule: `description`, the one `enforce` entry, and a `match` case `sample` (04.82) written at `src/a.txt` (in
    /// the rule's scope, also where a test narrows it to `src/**`).
    fn rule_with(description: &str, enforce: Value, sample: &str) -> Value {
        json!({
            "description": description,
            "enforce": [enforce],
            "tests": {"match": [{"files": {"src/a.txt": sample}}]},
        })
    }

    #[test]
    fn s04_56_a_files_enforcement_holds_exactly_one_form() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "two-forms",
            files_rule(
                "Two forms.",
                json!({"says": "{file}", "immutable": {"files": ["a.txt"]}, "forbidden": {"files": ["*.log"]}}),
            ),
        ));
        p.assert_refused_at("acme/rules/two-forms.yaml", "/enforce/0/files");
    }
    #[test]
    fn s04_65_files_enforcements_share_phase_and_base_and_do_not_mix_forbidden() {
        let p = Project::new();
        let mut rule = files_rule("Two phases.", json!({"says": "{file}", "immutable": {"files": ["a/*"]}}));
        push_enforce(&mut rule, json!({"files": {"says": "{file}", "phase": "test", "immutable": {"files": ["b/*"]}}}));
        p.pack(&Pack::new("acme").rule("mixed", rule));
        p.assert_refused_at("acme/rules/mixed.yaml", "/enforce");

        let p = Project::new();
        let mut rule = files_rule("Mixed forms.", json!({"says": "{file}", "immutable": {"files": ["a/*"]}}));
        push_enforce(&mut rule, json!({"files": {"says": "{file}", "forbidden": {"files": ["*.log"]}}}));
        p.pack(&Pack::new("acme").rule("mixed", rule));
        p.assert_refused_at("acme/rules/mixed.yaml", "/enforce");
    }
    #[test]
    fn s04_68_an_action_is_exactly_one_kind() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "lint",
            rule_with(
                "Two actions in one.",
                json!({"run": {"phase": "lint", "whole": {"shell": "true", "function": "lock-sync"}}}),
                "x\n",
            ),
        ));
        p.assert_refused_at("acme/rules/lint.yaml", "/enforce/0/run/whole");
    }
    #[test]
    fn s04_69_a_files_action_must_receive_files() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "lint",
            rule_with(
                "No files placeholder.",
                json!({"run": {"phase": "lint", "whole": {"shell": "true"}, "files": {"shell": "true"}}}),
                "x\n",
            ),
        ));
        p.assert_refused_at("acme/rules/lint.yaml", "/enforce/0/run/files");
    }
    #[test]
    fn s04_71_an_extension_must_be_a_check_bound_in_a_composed_pack() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "ext",
            rule_with(
                "Unknown extension.",
                json!({"run": {"phase": "lint", "whole": {"extension": "no-such-check"}}}),
                "x\n",
            ),
        ));
        p.assert_refused_at("acme/rules/ext.yaml", "/enforce/0/run/whole");
    }
    #[test]
    fn s04_73_b_a_setting_placeholder_names_a_key_the_packs_settings_declare() {
        let shell = |script: &str| {
            rule_with("Reads a setting.", json!({"run": {"phase": "lint", "whole": {"shell": script}}}), "x\n")
        };
        let pack = || {
            Pack::new("acme")
                .field("settings", json!({"properties": {"lint": {"properties": {"level": {"type": "string"}}}}}))
        };
        Project::new().pack(&pack().rule("lint", shell("echo {setting.lint.level}"))).assert_loads();

        let p = Project::new();
        p.pack(&pack().rule("lint", shell("echo {setting.lint.other}")));
        p.assert_refused_at("acme/rules/lint.yaml", "/enforce/0/run/whole/shell");

        let p = Project::new();
        p.pack(&Pack::new("acme").rule("lint", shell("echo {setting.level}")));
        p.assert_refused_at("acme/rules/lint.yaml", "/enforce/0/run/whole/shell");
    }
    #[test]
    fn s04_72_a_function_names_an_engine_function() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "fn",
            rule_with(
                "Unknown function.",
                json!({"run": {"phase": "lint", "whole": {"function": "make-coffee"}}}),
                "x\n",
            ),
        ));
        p.assert_refused_at("acme/rules/fn.yaml", "/enforce/0/run/whole");
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/rules/fix_tests.rs.
mod s04_rules_rules_fix_tests {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::Run;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// The shell command replacing `MARK` by `done` in `{files}`.
    const SED_FIX: &str = "for f in {files}; do sed 's/MARK/done/' \"$f\" > \"$f.tmp\" && mv \"$f.tmp\" \"$f\"; done";

    /// `rule` without its field `key`.
    fn drop_field(rule: &mut Value, key: &str) {
        if let Some(map) = rule.as_object_mut() {
            map.remove(key);
        }
    }

    #[test]
    fn s04_81_reports_needs_a_lint_files_action() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "marks",
            json!({
                "description": "No MARK.",
                "enforce": [{"run": {"phase": "test", "whole": {"shell": "true"}}}],
                "fix": {"apply": {"shell": SED_FIX}, "reports": true},
                "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
            }),
        ));
        p.assert_refused_at("acme/rules/marks.yaml", "/fix");
    }
    #[test]
    fn s04_82_tests_are_required_but_for_tool_only_rules() {
        let p = Project::new();
        let mut rule = marker_rule();
        drop_field(&mut rule, "tests");
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "");

        let p = Project::new();
        let mut rule = marker_rule();
        rule["tests"] = json!({"no_match": [{"files": {"a.txt": "fine\n"}}]});
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "/tests");

        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "no-eval",
            json!({"description": "No eval.", "enforce": [{"tool": {"tool": "ruff", "codes": ["S307"]}}]}),
        ));
        p.assert_loads();
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/rules/patterns.rs.
mod s04_rules_rules_patterns {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::Run;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// `rule` without its field `key`.
    fn drop_field(rule: &mut Value, key: &str) {
        if let Some(map) = rule.as_object_mut() {
            map.remove(key);
        }
    }

    /// A grep rule over `.txt` files with this `grep` entry.
    fn grep_entry_rule(description: &str, grep: Value) -> Value {
        json!({
            "description": description,
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": grep}],
            "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
        })
    }

    /// An `ast-grep` rule on python finding `print(…)` calls, with `extra` merged into the entry.
    fn print_rule(extra: Value) -> Value {
        let entry = forge_tests::merge(json!({"rule": {"pattern": "print($$$A)"}}), extra);
        json!({
            "description": "No print calls.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": entry}],
            "tests": {"match": [{"files": {"app.py": "print(1)\n"}}], "no_match": [{"files": {"app.py": "log(1)\n"}}]},
        })
    }

    /// Appends an enforcement entry to `rule`'s `enforce`.
    fn push_enforce(rule: &mut Value, entry: Value) {
        if let Some(list) = rule["enforce"].as_array_mut() {
            list.push(entry);
        }
    }

    #[test]
    fn s04_21_ast_grep_needs_a_language_with_a_grammar() {
        let p = Project::new();
        let mut rule = print_rule(json!({}));
        drop_field(&mut rule, "scope");
        p.pack(&Pack::new("acme").rule("no-print", rule));
        p.assert_refused_at("acme/rules/no-print.yaml", "");

        let p = Project::new();
        let mut rule = print_rule(json!({}));
        rule["scope"] = json!({"language": "acme-notes"});
        p.pack(
            &Pack::new("acme")
                .ecosystem(json!({"languages": {"acme-notes": {"description": "Notes.", "files": ["*.note"]}}}))
                .rule("no-print", rule),
        );
        p.assert_refused_at("acme/rules/no-print.yaml", "");
    }
    #[test]
    fn s04_22_an_ast_grep_rule_that_does_not_compile_is_refused() {
        let p = Project::new();
        let mut rule = print_rule(json!({}));
        rule["enforce"][0]["ast-grep"]["rule"] = json!({"kind": "no_such_node_kind"});
        p.pack(&Pack::new("acme").rule("no-print", rule));
        p.assert_refused_at("acme/rules/no-print.yaml", "/enforce/0");
    }
    #[test]
    fn s04_27_where_refuses_ratchets_and_needs_requires_where() {
        let p = Project::new();
        p.pack(
            &Pack::new("acme").rule(
                "no-print",
                print_rule(json!({"mode": "no-increase", "where": {"A": {"type": {"name": "str"}}}})),
            ),
        );
        p.assert_refused_at("acme/rules/no-print.yaml", "/enforce/0");

        let p = Project::new();
        p.pack(
            &Pack::new("acme").rule("no-print", print_rule(json!({"needs": [{"ecosystem": "pypi", "name": "attrs"}]}))),
        );
        p.assert_refused_at("acme/rules/no-print.yaml", "/enforce/0");
    }
    #[test]
    fn s04_29_a_rule_has_at_most_one_ast_grep_enforcement() {
        let p = Project::new();
        let mut rule = print_rule(json!({}));
        let second = rule["enforce"][0].clone();
        push_enforce(&mut rule, second);
        p.pack(&Pack::new("acme").rule("no-print", rule));
        p.assert_refused_at("acme/rules/no-print.yaml", "/enforce");
    }
    #[test]
    fn s04_37_table_references_are_checked_at_load() {
        let cases = [
            // an unknown data name
            (json!({}), json!({"table": "acme-none", "patterns": [{"pattern": "{key}", "rows": {"kind": "x"}}]})),
            // a field no record has
            (
                json!({"a": {"kind": "x"}}),
                json!({"table": "acme-data", "patterns": [{"pattern": "{colour}", "rows": {"kind": "x"}}]}),
            ),
            // a placeholder in an entry without rows
            (json!({"a": {"kind": "x"}}), json!({"table": "acme-data", "patterns": [{"pattern": "{key}"}]})),
        ];
        for (data, grep) in cases {
            let p = Project::new();
            let mut pack = Pack::new("acme").rule("calls", grep_entry_rule("Calls.", grep));
            if data.as_object().is_some_and(|d| !d.is_empty()) {
                pack = pack.data("acme-data", data);
            }
            p.pack(&pack);
            p.assert_refused_at("acme/rules/calls.yaml", "/enforce/0");
        }
    }
    #[test]
    fn s04_41_grep_shape_is_checked_at_load() {
        let cases = [json!({"pattern": "a", "patterns": [{"pattern": "b"}]}), json!({"ignore_case": true})];
        for grep in cases {
            let p = Project::new();
            p.pack(&Pack::new("acme").rule("words", grep_entry_rule("Words.", grep)));
            p.assert_refused_at("acme/rules/words.yaml", "/enforce/0");
        }

        let p = Project::new();
        let mut rule = marker_rule();
        rule["enforce"] = json!([{"grep": {"pattern": "A"}}, {"grep": {"pattern": "B"}}]);
        p.pack(&Pack::new("acme").rule("words", rule));
        p.assert_refused_at("acme/rules/words.yaml", "/enforce");
    }
}

/// From crates/forge-tests/tests/forge/s04_rules/rules/tool_keys.rs.
mod s04_rules_rules_tool_keys {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::Run;
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::{Pack, Value, json, merge};

    /// Appends an enforcement entry to `rule`'s `enforce`.
    fn push_enforce(rule: &mut Value, entry: Value) {
        if let Some(list) = rule["enforce"].as_array_mut() {
            list.push(entry);
        }
    }

    /// A rule switching on ruff's `S307` (`eval`) with this `tool` entry and a `match` case.
    fn ruff_rule(tool: Value) -> Value {
        json!({
            "description": "No eval.",
            "enforce": [{"tool": tool}],
            "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]},
        })
    }

    #[test]
    fn s04_43_a_tool_enforcement_needs_a_tool_with_an_audit() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(json!({"tool": "ast-grep", "codes": ["X1"]}))));
        p.assert_refused_at("acme/rules/no-eval.yaml", "/enforce/0");

        let p = Project::new();
        p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(json!({"tool": "ruff", "codes": ["S307"]}))));
        p.assert_loads();
    }
    #[test]
    fn s04_44_a_rule_has_one_tool_enforcement_per_tool() {
        let p = Project::new();
        let mut rule = ruff_rule(json!({"tool": "ruff", "codes": ["S307"]}));
        push_enforce(&mut rule, json!({"tool": {"tool": "ruff", "codes": ["S102"]}}));
        p.pack(&Pack::new("acme").rule("no-eval", rule));
        p.assert_refused_at("acme/rules/no-eval.yaml", "/enforce");
    }
    #[test]
    fn s04_46_codes_are_never_switched_on_through_settings() {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "no-eval",
            ruff_rule(json!({"tool": "ruff", "codes": ["S307"], "settings": {"lint": {"extend-select": ["S102"]}}})),
        ));
        p.assert_refused_at("acme/rules/no-eval.yaml", "/enforce/0/tool/settings");
    }
    #[test]
    fn s04_50_b_an_assertions_file_is_one_path() {
        let rule = |file: &str| {
            json!({
                "description": "Named.",
                "enforce": [{"keys": {
                    "files": [{"file": "package.json"}],
                    "assert": [{"key": "name", "present": "required", "says": "unnamed", "file": file}]
                }}],
                "tests": {"match": [{"files": {"package.json": "{}\n"}}]},
            })
        };
        Project::new().pack(&Pack::new("acme").rule("named", rule("pkg/package.json"))).assert_loads();
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("named", rule("pkg/*.json")));
        p.assert_refused_saying("no path of one file");
    }
    #[test]
    fn s04_50_c_an_ini_files_table_is_one_section() {
        let rule = |table: &str| {
            json!({
                "description": "Strict.",
                "enforce": [{"keys": {
                    "files": [{"file": "setup.cfg", "format": "ini", "table": table}],
                    "assert": [{"key": "strict", "present": "required", "says": "not strict"}]
                }}],
                "tests": {"match": [{"files": {"setup.cfg": "[mypy]\n"}}]},
            })
        };
        Project::new().pack(&Pack::new("acme").rule("strict", rule("mypy"))).assert_loads();
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("strict", rule("tool.mypy")));
        p.assert_refused_at("acme/rules/strict.yaml", "/enforce/0/keys/files/0/table");
    }
    #[test]
    fn s04_127_options_go_with_codes_of_tools_that_place_them() {
        // A code in `options` that is not in `codes`.
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "no-console",
            ruff_rule(json!({"tool": "eslint", "codes": ["no-console"], "options": {"eqeqeq": ["always"]}})),
        ));
        p.assert_refused_at("acme/rules/no-console.yaml", "/enforce/0/tool/options");

        // Options for a tool that places no options (no `options` in `audit.effective.at`).
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .rule("no-eval", ruff_rule(json!({"tool": "ruff", "codes": ["S307"], "options": {"S307": true}}))),
        );
        p.assert_refused_at("acme/rules/no-eval.yaml", "/enforce/0/tool/options");
    }
}

/// From crates/forge-tests/tests/forge/s06_tools/config.rs.
mod s06_tools_config {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::files::{files_below, some_file_has};
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::gg::*;
    use forge_tests::report::{
        assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
    };
    use forge_tests::{Pack, Value, json, merge};

    /// A rule switching on ruff's `codes` in the Python files, `fields` set on its `tool` enforcement. Scoped to Python:
    /// unscoped, ruff would count as the formatter of every file apply writes (10.13).
    fn ruff_rule(codes: &[&str], fields: Value) -> Value {
        json!({
            "description": "ruff's checks hold.",
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"tool": forge_tests::merge(json!({"tool": "ruff", "codes": codes}), fields)}],
            "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]}
        })
    }

    #[test]
    fn s06_145_b_codes_for_a_tool_without_effective_at_are_refused() {
        let p = Project::new();
        let mut tool = gg();
        // A complete audit (op, example, report, applies) with no `effective`: the tool file loads.
        tool["audit"] = json!({
            "op": "lint",
            "example": "stdin",
            "report": {},
            "applies": {"files": ["gg.toml"]},
        });
        p.pack(&Pack::new("t").tool("gg", tool).rule(
            "codes",
            json!({"description": "X1 is on.", "enforce": [{"tool": {"tool": "gg", "codes": ["X1"]}}]}),
        ));

        p.assert_refused_at("rules/codes.yaml", "");
    }
    /// What Forge writes in a config is taken out knowing its file's name alone.
    #[test]
    fn s06_149_a_written_config_whose_name_does_not_say_its_dialect_is_refused() {
        let config = |file: &str, layering: Value| {
            let mut tool = gg();
            tool["config"] = merge(json!({"locations": [{"file": file}], "dialect": "yaml"}), layering);
            let p = Project::new();
            p.pack(&Pack::new("t").tool("gg", tool));
            p
        };
        let include = json!({"layering": {"include": {"file": "gg.yaml", "key": "extends"}}});

        config(".ggrc", include.clone()).assert_refused_at("tools/gg.yaml", "/config/locations/0/file");
        config("gg.yaml", merge(include.clone(), json!({"create": ".ggrc"})))
            .assert_refused_at("tools/gg.yaml", "/config/create");
        config("gg.yaml", include).assert_loads();
        config(".ggrc", json!({})).assert_loads();
    }
    #[test]
    fn s06_146_options_for_a_tool_placing_no_options_are_refused() {
        let p = Project::new();
        p.pack(&Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({"options": {"S307": {"strict": true}}}))));

        p.assert_refused_at("rules/eval.yaml", "");
    }
}

/// From crates/forge-tests/tests/forge/s06_tools/files.rs.
mod s06_tools_files {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::files::{files_below, some_file_has};
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::gg::*;
    use forge_tests::report::{
        assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
    };
    use forge_tests::{Pack, Value, json, merge};

    #[rstest::rstest]
    fn s06_1_a_tool_file_naming_itself_is_refused(#[values("id", "name", "tool")] field: &str) {
        let p = Project::new();
        let mut tool = gg();
        tool[field] = json!("gg");
        p.pack(&Pack::new("t").tool("gg", tool));

        p.assert_refused_at(".forge/packs/t/tools/gg.yaml", &format!("/{field}"));
    }
    #[rstest::rstest]
    fn s06_4_a_project_tool_with_provision_or_serve_is_refused(#[values("provision", "serve")] section: &str) {
        let p = Project::new();
        let mut tool = gg();
        tool[section] = json!({"version": "1.0.0"});
        p.pack(&Pack::new("t").tool("gg", tool));

        p.assert_refused(
            "tools/gg.yaml",
            &format!(
                "invalid tool: gg has a {section} section; Forge downloads and serves only what its bundled packs declare"
            ),
        );
    }
    #[test]
    fn s06_5_a_project_pin_no_bundled_tool_pins_is_refused() {
        let p = Project::new();
        let mut tool = gg();
        tool["source"] = json!(["pinned"]);
        p.pack(&Pack::new("t").tool("gg", tool));

        p.assert_refused("tools/gg.yaml", "invalid tool: gg pins a release no bundled pack pins");
    }
    #[test]
    fn s06_9_a_command_model_naming_an_unknown_fact_is_refused() {
        let p = Project::new();
        p.pack(&Pack::new("t").command("mytool", json!({"managed_by": "no.such-fact"})));

        p.assert_refused_at("commands/mytool.yaml", "/managed_by");
    }
    #[test]
    fn s06_9_b_two_command_models_answering_to_one_alias_are_refused() {
        // the bundled `fly` answers to `flyctl` too
        let p = Project::new();
        p.pack(&Pack::new("t").command("airfly", json!({"aliases": ["af", "flyctl"]})));

        let issue = p.assert_refused_at("t/commands/airfly.yaml", "/aliases/1");
        let said = issue["message"].as_str().unwrap_or_default();
        assert!(said.contains("airfly") && said.contains("fly") && said.contains("flyctl"), "{said}");
    }
    #[test]
    fn s06_151_a_provider_that_is_the_tool_itself_or_leads_back_to_it_is_refused() {
        let provided = |from: &str| json!({"v": {"from": {"tool": from, "op": "lint", "args": []}, "each": "line"}});
        let own = Project::new();
        let mut gg_own = gg();
        gg_own["provided"] = provided("gg");
        own.pack(&Pack::new("t").tool("gg", gg_own));
        own.assert_refused("tools/gg.yaml", "invalid tool: gg leads back to itself: gg provides v from gg");

        let cycle = Project::new();
        let (mut one, mut two) = (gg(), gg());
        one["provided"] = provided("hh");
        two["provided"] = provided("gg");
        cycle.pack(&Pack::new("t").tool("gg", one).tool("hh", two));
        cycle.assert_refused(
            "tools/gg.yaml",
            "invalid tool: gg leads back to itself: gg provides v from hh, hh provides v from gg",
        );
    }
    #[test]
    fn s06_18_b_a_launcher_that_leads_back_to_the_tool_it_launches_is_refused() {
        // hh, a project tool of acmeeco, is launched by gg, and gg's provided value comes from hh: resolving hh
        // resolves gg, which runs hh
        let p = Project::new();
        let mut launcher = gg();
        launcher["provided"] = json!({"v": {"from": {"tool": "hh", "op": "lint", "args": []}, "each": "line"}});
        let mut launched = gg();
        launched["source"] = json!(["project"]);
        launched["packages"] = json!({"acmeeco": "hh"});
        p.pack(&Pack::new("t").tool("gg", launcher).tool("hh", launched).ecosystem(json!({
            "ecosystems": {"acmeeco": {"description": "Test packages.", "manager": "acme.pm"}},
            "facts": {"acme.pm": {"description": "The package manager.", "otherwise": "none"}},
            "environments": [{"ecosystem": "acmeeco", "manager": "acmepm", "launch": ["gg", "run", "{tool}"]}],
        })));

        p.assert_refused(
            "tools/hh.yaml",
            "invalid tool: hh leads back to itself: hh is launched (acmeeco acmepm) by gg, gg provides v from hh",
        );
    }
    #[test]
    fn s06_148_a_formatting_operation_not_reading_stdin_is_refused() {
        let p = Project::new();
        let mut tool = gg();
        tool["operations"]["lint"]["formats"] = json!(true);
        p.pack(&Pack::new("t").tool("gg", tool));

        p.assert_refused(
            "tools/gg.yaml",
            "an operation that formats reads standard input and takes one file (`stdin: true`, `files: one`)",
        );
    }
}

/// From crates/forge-tests/tests/forge/s06_tools/versions.rs.
mod s06_tools_versions {
    #![allow(unused_imports)]
    use super::Load as Project;
    use forge_tests::files::{files_below, some_file_has};
    use forge_tests::fixtures::*;
    use forge_tests::fixtures::*;
    use forge_tests::gg::*;
    use forge_tests::gg::*;
    use forge_tests::report::{
        assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
    };
    use forge_tests::{Pack, Value, json, merge};

    const TODO: &[&str] = &["grep", "--no-index", "-n", "-e", "TODO", "--", "{files}"];

    /// `gg` with these ranges.
    fn ranged(ranges: Value) -> Value {
        let mut tool = gg();
        tool["versions"]["ranges"] = ranges;
        tool
    }

    #[test]
    fn s06_33_ranges_with_a_gap_or_a_missing_template_are_refused() {
        let gap = Project::new();
        gap.pack(&Pack::new("t").tool(
            "gg",
            ranged(json!([
                {"from": "1.0.0", "to": "2.0.0", "source": "a", "ops": {"lint": TODO}},
                {"from": "3.0.0", "source": "b", "ops": {"lint": TODO}}
            ])),
        ));
        let missing = Project::new();
        let mut tool = gg();
        tool["operations"]["other"] = json!({});
        missing.pack(&Pack::new("t").tool("gg", tool));

        assert!(!gap.load_errors().is_empty());
        missing.assert_refused_at("tools/gg.yaml", "");
    }
    #[test]
    fn s06_38_a_a_template_with_an_undeclared_placeholder_or_without_its_files_is_refused() {
        let unknown = Project::new();
        let mut tool = gg();
        tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "{bogus}", "{files}"]);
        unknown.pack(&Pack::new("t").tool("gg", tool));
        let without = Project::new();
        let mut tool = gg();
        tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "-e", "TODO"]);
        without.pack(&Pack::new("t").tool("gg", tool));

        unknown.assert_refused("tools/gg.yaml", "{bogus}");
        without.assert_refused("tools/gg.yaml", "{files}");
    }
    /// What a tool file's texts name is known at load: a placeholder of the place it is written in, a field its reader
    /// reads, a data entry, an operation of the tool.
    #[rstest::rstest]
    #[case("/versions/ranges/0/ops/lint/0", "x{args}", "/versions/ranges/0/ops/lint", "{args}")]
    #[case("/read/lint/fails", "gg said {whyy}", "/read/lint/fails", "{whyy}")]
    #[case("/read/lint/lines/0/says", "{what}", "/read/lint/lines/0/says", "{what}")]
    #[case("/read/lint/attribute", json!({"key": "{resource}"}), "/read/lint/attribute/key", "{resource}")]
    #[case("/read/lint/keep", "no-such-data.codes", "/read/lint/keep", "no-such-data")]
    #[case("/provided/v", json!({"from": {"tool": "gg", "op": "lint", "args": ["{nope}"]}, "each": "line"}),
           "/provided/v/from/args/0", "{nope}")]
    #[case("/provided/v", json!({"from": {"tool": "gg", "op": "lint"}, "each": "line", "kept_by": ["{nope}/*.pth"]}),
           "/provided/v/kept_by/0", "{nope}")]
    #[case("/audit", json!({"op": "nope", "example": "stdin", "report": {}, "applies": {}}), "/audit/op", "nope")]
    #[case("/audit", json!({"op": "lint", "example": "stdin", "report": {}, "applies": {},
                            "effective": {"at": [{"code": "^(?P<rule>.+)$", "pointers": ["/rules/{name}"]}]}}),
           "/audit/effective/at/0/pointers/0", "{name}")]
    #[case("/diagnostics", json!({"lines": [{"pattern": "^(?<path>.+)$", "message": "{wat}"}]}),
           "/diagnostics/lines/0/message", "{wat}")]
    #[case("/diagnostics", json!({"lines": [{"pattern": "^(?<file>.+)$"}]}), "/diagnostics/lines/0/pattern", "file")]
    #[case("/read/lint/lines/0/pattern", "(", "/read/lint/lines/0/pattern", "does not compile")]
    fn s06_38_b_a_name_a_tool_file_s_text_cannot_give_is_refused_where_it_is_written(
        #[case] at: &str,
        #[case] value: impl Into<Value>,
        #[case] pointer: &str,
        #[case] says: &str,
    ) {
        let p = Project::new();
        let mut tool = gg();
        let (parent, key) = at.rsplit_once('/').expect("a pointer");
        if parent == "/provided" {
            tool["provided"] = json!({});
        }
        match tool.pointer_mut(parent).expect("the parent") {
            Value::Array(items) => items[key.parse::<usize>().expect("an index")] = value.into(),
            object => object[key] = value.into(),
        }
        p.pack(&Pack::new("t").tool("gg", tool));

        let issue = p.assert_refused_at("tools/gg.yaml", pointer);
        assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{issue}");
    }
    #[test]
    fn s06_40_a_call_with_fewer_arguments_than_params_is_refused() {
        let p = Project::new();
        let mut tool = gg();
        tool["versions"]["ranges"][0]["ops"]["lint"] =
            json!(["grep", "--no-index", "-n", "-e", "{1}", "--", "{files}"]);
        tool["operations"]["lint"] = json!({"params": 1, "files": "many"});
        p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));

        p.assert_refused_at("rules/no-todo.yaml", "");
    }
    #[test]
    fn s06_41_a_call_of_an_undeclared_operation_is_refused() {
        let p = Project::new();
        p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", run_rule("gg", "nope")));

        p.assert_refused("rules/no-todo.yaml", "invalid rule: gg has no operation nope");
    }
}

/// Every text of an enforcement or of a condition is read once, at load, over the placeholders of its place: an unknown
/// one, a pattern that does not compile or a reference to nothing is refused at its field.
mod s04_rules_compiled_texts {
    use super::Load as Project;
    use forge_tests::{Pack, Value, json};

    /// A rule of one enforcement, beside a data `acme-data` with one record.
    fn refused(enforcement: Value, pointer: &str, says: &str) {
        let p = Project::new();
        let rule = json!({
            "description": "Texts.",
            "enforce": [enforcement],
            "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
        });
        p.pack(&Pack::new("acme").rule("texts", rule).data("acme-data", json!({"a": {"kind": "x", "none": null}})));
        let issue = p.assert_refused_at("acme/rules/texts.yaml", &format!("/enforce/0/{pointer}"));
        assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
    }

    #[rstest::rstest]
    #[case::pattern_of_a_record("pattern", json!({"pattern": "{key}(", "rows": {"kind": "x"}}), "does not compile")]
    #[case::unknown_field("says", json!({"pattern": "{key}", "rows": {"kind": "x"}, "says": "{colour}"}), "colour")]
    #[case::field_without_value("says", json!({"pattern": "{key}", "rows": {"kind": "x"}, "says": "{none}"}), "none")]
    #[case::unknown_group("says", json!({"pattern": "(M)ARK", "says": "{2}"}), "{2}")]
    #[case::unless_group("unless", json!({"pattern": "(M)ARK", "unless": {"group": 2}}), "group 2")]
    fn s04_37_a_table_entry(#[case] field: &str, #[case] entry: Value, #[case] says: &str) {
        let grep = json!({"grep": {"table": "acme-data", "patterns": [entry]}});
        refused(grep, &format!("grep/patterns/0/{field}"), says);
    }

    #[test]
    fn s04_40_an_installs_message() {
        let installs = json!({"which": "unlocked", "says": {"packages": "{command}: {options}"}});
        refused(
            json!({"grep": {"records": "dockerfile", "installs": installs}}),
            "grep/installs/says/packages",
            "{options}",
        );
    }

    #[rstest::rstest]
    #[case::near_a_name("cat {filez}", "{filez}")]
    #[case::near_a_prefix("cat {rol:sources}", "{rol:sources}")]
    #[case::escape("cat {filez}", "\\{filez} writes it")]
    #[case::role("cat {role:no-such-role}", "no-such-role")]
    #[case::fact("echo {fact:no.such-fact}", "no.such-fact")]
    #[case::no_operation("{op:ruff}", "{op:ruff}")]
    #[case::operation("{op:ruff/no-such-op}", "no-such-op")]
    fn s04_73_a_shell_command(#[case] shell: &str, #[case] says: &str) {
        refused(json!({"run": {"phase": "lint", "whole": {"shell": shell}}}), "run/whole/shell", says);
    }

    /// The braces of a shell and of the programs it runs are its own.
    #[test]
    fn s04_73_a_shells_braces_are_text() {
        for shell in [
            "awk '{print}' {files}",
            "jq '{name,version}' {files}",
            "jq '{name}' {files}",
            "jq -c '.[]|{name}' {files}",
            "cat {a,b}.txt",
            "git rev-parse HEAD^{commit}",
            "curl -w '%{http_code}' x",
            "echo \\{filez}",
        ] {
            let p = Project::new();
            p.pack(&Pack::new("acme").rule(
                "texts",
                json!({
                    "description": "Texts.",
                    "enforce": [{"run": {"phase": "lint", "whole": {"shell": shell}}}],
                    "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
                }),
            ));
            p.assert_loads();
        }
    }

    #[rstest::rstest]
    #[case::pair(json!({"pair": {"needs": [{"files": ["b"]}]}, "says": "{files}"}), "{files}")]
    #[case::immutable(json!({"immutable": {"files": ["b"]}, "says": "{was}"}), "{was}")]
    #[case::forbidden(json!({"forbidden": {"files": ["b"]}, "says": "{original}"}), "{original}")]
    #[case::fact(json!({"forbidden": {"files": ["b"]}, "says": "{locks[no.such-fact].exec}"}), "no.such-fact")]
    #[case::data(json!({"forbidden": {"files": ["b"]}, "says": "{no-data[js.pm].exec}"}), "no-data")]
    #[case::data_key(json!({"forbidden": {"files": ["b"]}, "says": "{locks[js.pm].no-key}"}), "no-key")]
    #[case::related(json!({"related": {"names": {"first": [{"pattern": "(a)"}]}, "related": {"templates": ["{modul}"]}}, "says": "x"}), "{modul}")]
    #[case::group_dir(json!({"pair": {"needs": [{"files": ["{dir}/b"]}]}, "says": "x"}), "{dir}")]
    #[case::matching(json!({"immutable": {"matching": ["!b"]}, "says": "x"}), "!b")]
    fn s04_56_a_files_text(#[case] files: Value, #[case] says: &str) {
        refused(json!({"files": files}), "files", says);
    }

    /// What would find nothing, silently, is refused where it is written.
    #[rstest::rstest]
    #[case::no_file("immutable/files", json!({"immutable": {"files": []}}), "04.7")]
    #[case::only_excluded("immutable/files", json!({"immutable": {"files": ["!a"]}}), "04.7")]
    #[case::which_glob("immutable/files/1", json!({"immutable": {"files": ["a", "[z-a]"]}}), "[z-a]")]
    #[case::no_related("related/related/templates", json!({"related": {"names": {"first": [{"pattern": "(a)"}]}, "related": {"templates": []}}}), "empty")]
    #[case::no_companion("pair/companion/first", json!({"pair": {"changed": {"files": ["a"]}, "companion": {"first": [], "line": "x", "unmatched": "x"}}}), "empty")]
    #[case::marker("forbidden/at/marker/1", json!({"forbidden": {"files": ["b"], "at": {"marker": ["ok", "*.toml"]}}}), "*.toml")]
    #[case::nearest("pair/group/nearest", json!({"pair": {"group": {"nearest": "*.toml"}, "needs": [{"files": ["b"]}]}}), "*.toml")]
    #[case::copy_group("forbidden/copy_of/original", json!({"forbidden": {"files": ["b"], "copy_of": {"pattern": "(a)", "original": "$2"}}}), "2")]
    fn s04_57_files_that_match_nothing(#[case] at: &str, #[case] mut files: Value, #[case] says: &str) {
        files["says"] = json!("x");
        refused(json!({"files": files}), &format!("files/{at}"), says);
    }

    #[test]
    fn s04_76_when_changed_excludes_nothing() {
        let run = json!({"phase": "lint", "whole": {"shell": "true"}, "when_changed": ["*.lock", "!b.lock"]});
        refused(json!({"run": run}), "run/when_changed", "!b.lock");
    }

    #[rstest::rstest]
    #[case::unknown(json!({"key": "a", "present": "required", "says": "{valeu}"}), "says", "{valeu}")]
    #[case::other_operation(json!({"key": "a", "present": "required", "says": "{range}"}), "says", "{range}")]
    #[case::at_least(json!({"key": "a", "op": "at-least", "at_least": "3 moons", "says": "x"}), "at_least", "3 moons")]
    #[case::under_a_second(json!({"key": "a", "op": "at-least", "at_least": "500ms", "says": "x"}), "at_least", "500ms")]
    #[case::no_values(json!({"key": "a", "op": "contains-any", "says": "x"}), "", "values")]
    #[case::no_version(json!({"key": "a", "op": "version-at-least", "says": "x"}), "", "version")]
    #[case::level(json!({"key": "a", "op": "no-loosen", "levels": ["off", "on"], "unset": "maybe", "says": "x"}), "unset", "maybe")]
    fn s04_49_a_keys_assertion(#[case] assert: Value, #[case] field: &str, #[case] says: &str) {
        let keys = json!({"files": [{"file": "a.toml"}], "assert": [assert]});
        refused(json!({"keys": keys}), format!("keys/assert/0/{field}").trim_end_matches('/'), says);
    }

    #[rstest::rstest]
    #[case::neither("keys", json!({}), "one of them")]
    #[case::both("keys", json!({"files": [{"file": "a.toml"}], "config": "ruff"}), "one of them")]
    #[case::no_file("keys/files", json!({"files": []}), "no file")]
    #[case::first_of_a_pattern("keys/files/1/file", json!({"files": [{"file": "a.toml"}, {"file": "*.toml"}], "pick": "first"}), "*.toml")]
    fn s04_50_a_keys_places(#[case] at: &str, #[case] mut keys: Value, #[case] says: &str) {
        keys["assert"] = json!([{"key": "a", "present": "required", "says": "x"}]);
        refused(json!({"keys": keys}), at, says);
    }

    #[test]
    fn s04_36_unless_reads_a_table() {
        let grep = json!({"grep": {"patterns": [{"pattern": "(M)ARK", "unless": {"group": 1}}]}});
        refused(grep, "grep/patterns/0/unless", "table");
    }

    #[rstest::rstest]
    #[case::two_ends(json!({"from": "a", "through": "b", "until": "c"}), "one of them")]
    #[case::no_end(json!({"from": "a"}), "one of them")]
    #[case::balance(json!({"from": "a", "balance": "(x)"}), "(x)")]
    fn s04_57_a_block(#[case] block: Value, #[case] says: &str) {
        let immutable = json!({"immutable": {"files": ["a"], "compare": {"blocks": [block]}}, "says": "x"});
        refused(json!({"files": immutable}), "files/immutable/compare", says);
    }

    #[test]
    fn s04_110_a_guard_with_no_command() {
        let p = Project::new();
        let guard = json!({"command": [], "decision": "deny"});
        p.pack(&Pack::new("acme").policy("none", json!({"description": "None.", "guards": [guard]})));
        p.assert_refused_at("acme/policies/none.yaml", "/guards/0/command");
    }

    /// Code data and engine data hold patterns and structural rules too: each is compiled with its file.
    #[rstest::rstest]
    #[case::code_pattern("docker", json!({"nonroot_images": "("}), "/nonroot_images")]
    #[case::test_block("test-blocks", json!({"python": [{"id": "forge-test", "rule": {"kind": "no_such_kind"}}]}), "/python")]
    fn s02_38_a_data_file(#[case] name: &str, #[case] data: Value, #[case] pointer: &str) {
        let p = Project::new();
        p.items(Pack::new("").data(name, data));
        p.assert_refused_at(&format!("data/{name}.yaml"), pointer);
    }

    #[rstest::rstest]
    #[case::what("what", json!("in {file}"), "/actions/0/what", "{file}")]
    #[case::failed("failed", json!("{why}"), "/actions/0/failed", "{why}")]
    #[case::ignore("ignore", json!({"file": ["{dir}.gitignore"], "header": "# acme", "patterns": ["x"]}), "/actions/0/ignore/file/0", "`per`")]
    fn s05_67_a_setups_text(#[case] field: &str, #[case] value: Value, #[case] pointer: &str, #[case] says: &str) {
        let mut action =
            json!({"ignore": {"file": [".gitignore"], "header": "# acme", "patterns": ["x"]}, "what": "ignore x"});
        action[field] = value;
        let p = Project::new();
        p.items(Pack::new("").setup("acme", json!({"title": "Acme", "actions": [action]})));
        let issue = p.assert_refused_at("setups/acme/setup.yaml", pointer);
        assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
    }

    #[test]
    fn s03_60_a_hook_managers_block() {
        let block = json!({"yaml": {"map": ["hooks"], "key": "forge", "entry": "run: {chek}"}});
        let p = Project::new();
        p.items(Pack::new("").data("hook-managers", json!({"acme": {"rank": 1, "detect": [".acme"], "block": block}})));
        p.assert_refused_at("data/hook-managers.yaml", "/acme");
    }
}
