//! The JavaScript test runners' configs, the `test_runners` offer action of the typescript pack
//! (§3.5): for each runner whose rule is active, a setup file loaded before each test file and a
//! random order, in the config the runner reads, where it is data (JSON, TOML) or one of the few
//! shapes of code understood (the keys go first in the config's one object, written as a
//! JavaScript object literal). Each edit only adds: a value the project set is never changed, and
//! a file whose shape is not one of these is left alone (`None`).

use std::collections::{BTreeMap, BTreeSet};

use forge_helpers::edits;
use forge_packs::offer::OfferStep;
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::offer::{Edit, Env, Part, Redo, and};

/// The step's value: the JavaScript test runners' configs, edited where they are data or one of
/// the few shapes of code understood: a setup file loaded before each test file (`network`),
/// and a random order (`shuffle`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestRunnersOp {
    /// The ecosystem the runners and the setup file's package are packages of (`npm`).
    pub ecosystem: String,
    pub runners: Vec<TestRunner>,
    pub network: Network,
    /// Why, for a random order.
    pub shuffle_why: String,
    /// `add {added} to {file}`.
    pub what: String,
    /// `create {file} with {added}`.
    pub what_created: String,
}

/// The setup file's dependency, added with the project's package manager; not where the project
/// declares one of `unless`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub package: forge_packs::offer::Package,
    pub with: IndexMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    pub why: String,
}

/// A runner, where `rule` is active: its config (the first of `configs` that exists, else
/// `otherwise`, which is created when `create`), edited by its editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestRunner {
    /// How its config is edited.
    pub edit: RunnerEdits,
    pub rule: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub configs: Vec<String>,
    pub otherwise: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub create: bool,
    /// The setup file: created from the template, named in the config as `as`.
    pub setup: SetupFile,
    /// The runner's package, and the versions that first read the setup file and the
    /// random order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<RunnerVersion>,
    /// What the settings are called, `{setup}` naming the file; `prefix` before both where the
    /// config is in the manifest.
    pub texts: RunnerTexts,
}

/// Where a runner's settings go in its config, by the config's kind: JSON (`.json`: the object
/// `under` names for the file, else the root), TOML (`.toml`: `table`), else code (the keys go
/// first in the one object the expression `object` opens, which ends at its `{`; a config the
/// offer creates is `created`, `{members}` on a line of its own). `setup` is the list key that
/// loads the setup file, `shuffle` the key (a dotted path in code) turned on for a random
/// order; a config with a `skip` key gets nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerEdits {
    pub setup: String,
    pub shuffle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub under: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupFile {
    pub file: String,
    pub template: String,
    #[serde(rename = "as")]
    pub as_: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerVersion {
    pub package: String,
    pub setup: String,
    pub shuffle: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerTexts {
    pub setup: String,
    pub shuffle: String,
    /// Manifest file → the prefix (`package.json: "jest."`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prefix: BTreeMap<String, String>,
}

/// The version of a package the project runs: its install's (the ecosystem's `installed`
/// manifest in its environment), else the root's declared one (`""`: unknown).
fn version(env: &dyn Env, eco: &str, deps: &forge_detect::deps::Deps, name: &str) -> String {
    forge_detect::deps::project_version(env.base(), eco, name, deps).unwrap_or_default()
}

/// The JavaScript test runners' configs, for each runner whose rule is active: the setup file
/// loaded before each test file (where the project has no package of `network.unless`, and its
/// package is declared or can be added), and a random order, each from the runner's version that
/// first reads it. The setup file is created from its template, its package added first.
pub fn test_runners(
    env: &dyn Env,
    _step: &OfferStep,
    v: &serde_json::Value,
) -> Result<Option<Part>, String> {
    let op: TestRunnersOp = crate::offer::value(v)?;
    if let Some(t) = op
        .runners
        .iter()
        .map(|r| &r.setup.template)
        .find(|t| t.contains('/') || !t.contains('.'))
    {
        return Err(format!("template {t} is a file name beside the offer"));
    }
    Ok(runners_part(env, &op))
}

fn runners_part(env: &dyn Env, op: &TestRunnersOp) -> Option<Part> {
    use forge_detect::versions::satisfies;
    let deps = env.declared(&op.ecosystem);
    let net = &op.network;
    let pm = env.command(&net.with);
    let has_pkg = deps.contains_key(net.package.name());
    let network = !net.unless.iter().any(|d| deps.contains_key(d)) && (has_pkg || pm.is_some());
    let mut edits: Vec<(&TestRunner, String, Option<String>, RunnerEdit, Redo)> = Vec::new();
    for r in op.runners.iter().filter(|r| env.rule_active(&r.rule)) {
        let own = r.configs.iter().find(|f| env.base().join(f).is_file());
        let file = own.cloned().unwrap_or_else(|| r.otherwise.clone());
        let text = env.read(&file);
        let exists = env.base().join(&file).exists();
        if (exists && text.is_none()) || (!exists && !r.create) {
            continue;
        }
        let (setup_ok, shuffle_ok) = match &r.version {
            Some(v) => {
                let have = version(env, &op.ecosystem, &deps, &v.package);
                (
                    satisfies(&have, Some(&v.setup)),
                    satisfies(&have, Some(&v.shuffle)),
                )
            }
            None => (true, true),
        };
        let setup = (network && setup_ok).then_some(r.setup.as_.as_str());
        let edit = with_runner_setup(&file, text.as_deref(), &r.edit, setup, shuffle_ok);
        if let Some(e) = edit {
            // made again on the config as it is when it is written
            let (f, how, setup) = (file.clone(), r.edit.clone(), setup.map(str::to_owned));
            let redo = crate::offer::Redo::new(move |now| {
                with_runner_setup(&f, now, &how, setup.as_deref(), shuffle_ok).map(|e| e.text)
            });
            edits.push((r, file, text, e, redo));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let loads: Vec<&TestRunner> = edits
        .iter()
        .filter(|(_, _, _, e, _)| e.setup)
        .map(|(r, ..)| *r)
        .collect();
    let mut part = Part::default();
    if !loads.is_empty()
        && !has_pkg
        && let Some(cmd) = &pm
    {
        let p = &net.package;
        part.add(
            cmd,
            &[(p.name().to_string(), p.spec().to_string())],
            net.failed.as_deref(),
        );
    }
    let mut created = BTreeSet::new();
    for r in &loads {
        let f = &r.setup.file;
        if !env.base().join(f).exists() && created.insert(f.clone()) {
            let text = env.template(&r.setup.template)?;
            part.what.push(format!("create {f}"));
            part.edits.push(Edit::Write {
                file: f.clone(),
                before: None,
                after: String::from_utf8_lossy(&text).into_owned(),
                added: None,
                redo: None,
            });
        }
    }
    if !loads.is_empty() {
        part.why.push(net.why.clone());
    }
    if edits.iter().any(|(_, _, _, e, _)| e.shuffle) {
        part.why.push(op.shuffle_why.clone());
    }
    for (r, file, before, e, redo) in edits {
        let prefix = r.texts.prefix.get(&file).map(String::as_str).unwrap_or("");
        let mut parts = Vec::new();
        if e.setup {
            parts.push(format!(
                "{prefix}{}",
                r.texts.setup.replace("{setup}", &r.setup.as_)
            ));
        }
        if e.shuffle {
            parts.push(format!("{prefix}{}", r.texts.shuffle));
        }
        let added = and(&parts);
        let t = if before.is_none() {
            &op.what_created
        } else {
            &op.what
        };
        part.what
            .push(t.replace("{added}", &added).replace("{file}", &file));
        part.edits.push(Edit::Write {
            file,
            before,
            after: e.text,
            added: Some(added),
            redo: Some(redo),
        });
    }
    Some(part)
}

/// A config edit for the JavaScript test runners: its new text, and what it added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerEdit {
    pub text: String,
    pub setup: bool,
    pub shuffle: bool,
}

/// A test runner's config (`text`, `None`: there is none) with its setup file loaded and a random
/// order on, as the offer's `edit` says (`forge_packs::offer::RunnerEdits`): where it has
/// neither. By the file's kind: JSON (`.json`: the object `under` names for the file, else the
/// root), TOML (`.toml`: the `table`), else code (the keys go first in the one object `object`
/// opens; a created one is `created`). A key the config has (in code, any word of its path) is
/// left alone, a config with a `skip` key gets nothing, and a file whose shape is not one of these
/// is left alone (`None`).
pub fn with_runner_setup(
    file: &str,
    text: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    if file.ends_with(".json") {
        let under = edit.under.get(file).map(String::as_str);
        return json_runner(text.unwrap_or(""), under, edit, setup, shuffle);
    }
    if file.ends_with(".toml") {
        return toml_runner(text.unwrap_or(""), edit, setup, shuffle);
    }
    code_runner(text, edit, setup, shuffle)
}

/// A key path's member in code: `a.b` with `v` is `a: { b: v }`.
fn code_member(path: &str, value: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let mut m = value.to_string();
    for (i, p) in parts.iter().enumerate().rev() {
        m = if i + 1 == parts.len() {
            format!("{p}: {m}")
        } else {
            format!("{p}: {{ {m} }}")
        };
    }
    m
}

fn code_runner(
    text: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    let member_setup = |s: &str| code_member(&edit.setup, &format!("[\"{s}\"]"));
    let member_shuffle = || code_member(&edit.shuffle, "true");
    let Some(t) = text else {
        // a created config: the members on lines of their own, where `{members}` is
        let created = edit.created.as_deref()?;
        let mut items = Vec::new();
        if let Some(s) = setup {
            items.push(member_setup(s));
        }
        if shuffle {
            items.push(member_shuffle());
        }
        if items.is_empty() {
            return None;
        }
        let line = created.lines().find(|l| l.contains("{members}"))?;
        let indent = &line[..line.len() - line.trim_start().len()];
        let block: String = items.iter().map(|i| format!("{indent}{i},\n")).collect();
        return Some(RunnerEdit {
            text: created.replace(&format!("{line}\n"), &block),
            setup: setup.is_some(),
            shuffle,
        });
    };
    let word = |w: &str| {
        Regex::new(&format!(r"\b{}\b", regex::escape(w)))
            .expect("regex")
            .is_match(t)
    };
    if edit.skip.iter().any(|k| word(k)) {
        return None;
    }
    let re = Regex::new(edit.object.as_deref()?).ok()?;
    let found: Vec<_> = re.find_iter(t).collect();
    let [m] = found.as_slice() else {
        return None;
    };
    let has = |path: &str| path.split('.').any(&word);
    let setup = setup.filter(|_| !has(&edit.setup));
    let shuffle = shuffle && !has(&edit.shuffle);
    let mut items = Vec::new();
    if let Some(s) = setup {
        items.push(member_setup(s));
    }
    if shuffle {
        items.push(member_shuffle());
    }
    if items.is_empty() {
        return None;
    }
    Some(RunnerEdit {
        text: edits::insert_members(t, m.end(), &items, ","),
        setup: setup.is_some(),
        shuffle,
    })
}

fn toml_runner(
    text: &str,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    let mut t = doc.as_table_mut();
    for part in edit.table.as_deref()?.split('.') {
        t = t
            .entry(part)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_mut()?;
    }
    if edit.skip.iter().any(|k| t.contains_key(k)) {
        return None;
    }
    let setup = setup.filter(|_| !t.contains_key(&edit.setup));
    let shuffle = shuffle && !t.contains_key(&edit.shuffle);
    if setup.is_none() && !shuffle {
        return None;
    }
    if let Some(s) = setup {
        let a: Array = [s].into_iter().collect();
        t.insert(&edit.setup, value(a));
    }
    if shuffle {
        t.insert(&edit.shuffle, value(true));
    }
    let mut out = doc.to_string();
    if text.is_empty() {
        out = out.trim_start().to_string();
    }
    Some(RunnerEdit {
        text: out,
        setup: setup.is_some(),
        shuffle,
    })
}

/// [`with_runner_setup`] on JSON: the edit is made in the text (its formatting kept) and then
/// checked: the file must parse to what it was, with only these keys added. `under`: the key of
/// the object the settings go in (added when the file has none), else the root.
fn json_runner(
    text: &str,
    under: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    randomize: bool,
) -> Option<RunnerEdit> {
    use serde_json::{Value, json};
    let before: Value = serde_json::from_str(text).ok()?;
    let root = before.as_object()?;
    let cfg = if let Some(key) = under {
        match root.get(key) {
            Some(Value::Object(o)) => Some(o),
            Some(_) => return None,
            None => None,
        }
    } else {
        Some(root)
    };
    if cfg.is_some_and(|c| edit.skip.iter().any(|k| c.contains_key(k))) {
        return None;
    }
    let (list_key, on_key) = (edit.setup.as_str(), edit.shuffle.as_str());
    let list = cfg.and_then(|c| c.get(list_key));
    let setup = match list {
        None => setup,
        Some(Value::Array(a)) => setup.filter(|s| !a.iter().any(|x| x.as_str() == Some(*s))),
        Some(_) => None,
    };
    let randomize = randomize && !cfg.is_some_and(|c| c.contains_key(on_key));
    if setup.is_none() && !randomize {
        return None;
    }
    let mut want = before.clone();
    let target = if let Some(key) = under {
        want.as_object_mut()?
            .entry(key)
            .or_insert_with(|| json!({}))
    } else {
        &mut want
    };
    let t = target.as_object_mut()?;
    if let Some(s) = setup {
        match t.get_mut(list_key) {
            Some(Value::Array(a)) => a.insert(0, json!(s)),
            _ => {
                t.insert(list_key.into(), json!([s]));
            }
        }
    }
    if randomize {
        t.insert(on_key.into(), json!(true));
    }
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut new_keys = Vec::new();
    let mut out = text.to_string();
    // the file goes first in an existing list
    if let (Some(s), Some(Value::Array(_))) = (setup, list) {
        let re = Regex::new(&format!(r#"{}\s*:\s*\["#, regex::escape(&quoted(list_key))))
            .expect("regex");
        let found: Vec<_> = re.find_iter(&out).collect();
        let [m] = found.as_slice() else {
            return None;
        };
        out = edits::insert_members(&out, m.end(), &[quoted(s)], "");
    } else if let Some(s) = setup {
        new_keys.push(format!("{}: [{}]", quoted(list_key), quoted(s)));
    }
    if randomize {
        new_keys.push(format!("{}: true", quoted(on_key)));
    }
    if !new_keys.is_empty() {
        let at = match (under, cfg) {
            (Some(key), None) => {
                // a new object, as the root's first member
                let open = out.find('{')? + 1;
                let inner = format!("{}: {{{}}}", quoted(key), new_keys.join(", "));
                out = edits::insert_members(&out, open, &[inner], "");
                None
            }
            (Some(key), Some(_)) => {
                let re = Regex::new(&format!(r#"{}\s*:\s*\{{"#, regex::escape(&quoted(key))))
                    .expect("regex");
                let found: Vec<_> = re.find_iter(&out).collect();
                let [m] = found.as_slice() else {
                    return None;
                };
                Some(m.end())
            }
            (None, _) => Some(out.find('{')? + 1),
        };
        if let Some(at) = at {
            out = edits::insert_members(&out, at, &new_keys, "");
        }
    }
    let after: Value = serde_json::from_str(&out).ok()?;
    (after == want).then_some(RunnerEdit {
        text: out,
        setup: setup.is_some(),
        shuffle: randomize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // The built-in offer's value reads, the rules it names exist, its templates are beside it.
    #[test]
    fn the_builtin_runners_read() {
        let steps = crate::offer::builtin_steps("test_runners");
        assert!(!steps.is_empty());
        let tmp = tempfile::tempdir().unwrap();
        for (o, v) in steps {
            let op: TestRunnersOp =
                crate::offer::value(&v).unwrap_or_else(|e| panic!("{}: {e}", o.id));
            for r in &op.runners {
                assert!(
                    crate::offer::builtin_rule(&r.rule),
                    "{}: unknown rule {}",
                    o.id,
                    r.rule
                );
                assert!(
                    forge_packs::offer_file(&o, tmp.path(), &r.setup.template).is_some(),
                    "{}: {}",
                    o.id,
                    r.setup.template
                );
            }
        }
    }

    /// The offer's edit of the runner whose rule is `rule` (packs/typescript/offers).
    fn edits(rule: &str) -> RunnerEdits {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
        set.packs
            .values()
            .flat_map(|p| &p.offers)
            .flat_map(|o| &o.steps)
            .filter_map(|s| s.action.get("test_runners"))
            .flat_map(|v| crate::offer::value::<TestRunnersOp>(v).unwrap().runners)
            .find(|r| r.rule == rule)
            .map(|r| r.edit)
            .expect("the runner")
    }

    fn with_vitest_setup(
        text: Option<&str>,
        setup: Option<&str>,
        shuffle: bool,
    ) -> Option<RunnerEdit> {
        let e = edits("typescript/vitest/run");
        with_runner_setup("vitest.config.ts", text, &e, setup, shuffle)
    }

    fn with_bun_test_setup(text: &str, setup: Option<&str>, shuffle: bool) -> Option<RunnerEdit> {
        let e = edits("typescript/bun/test");
        with_runner_setup("bunfig.toml", Some(text), &e, setup, shuffle)
    }

    fn with_jest_setup(
        file: &str,
        text: &str,
        setup: Option<&str>,
        shuffle: bool,
    ) -> Option<RunnerEdit> {
        let e = edits("typescript/jest/run");
        with_runner_setup(file, Some(text), &e, setup, shuffle)
    }

    #[test]
    fn vitest_config_gets_setup_files_and_shuffle() {
        let cfg = "import { defineConfig } from \"vitest/config\";\n\nexport default defineConfig({\n  test: {\n    environment: \"node\",\n  },\n});\n";
        let e = with_vitest_setup(Some(cfg), Some("./test/no-network.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "import { defineConfig } from \"vitest/config\";\n\nexport default defineConfig({\n  test: {\n    setupFiles: [\"./test/no-network.ts\"],\n    sequence: { shuffle: true },\n    environment: \"node\",\n  },\n});\n"
        );
        let inline = "export default { test: { globals: true } };\n";
        assert_eq!(
            with_vitest_setup(Some(inline), None, true).unwrap().text,
            "export default { test: { sequence: { shuffle: true }, globals: true } };\n"
        );
        let empty = "export default defineConfig({ test: {} });\n";
        assert_eq!(
            with_vitest_setup(Some(empty), Some("./s.ts"), false)
                .unwrap()
                .text,
            "export default defineConfig({ test: { setupFiles: [\"./s.ts\"] } });\n"
        );
        // a value the project set is kept; what is left is added
        let some = "export default defineConfig({\n  test: {\n    setupFiles: [\"./setup.ts\"],\n  },\n});\n";
        let e = with_vitest_setup(Some(some), Some("./n.ts"), true).unwrap();
        assert!(!e.setup && e.shuffle, "{e:?}");
        // no test object, or two: code Forge does not edit
        assert!(
            with_vitest_setup(
                Some("export default defineConfig({ plugins: [] });\n"),
                Some("./n.ts"),
                true
            )
            .is_none()
        );
        assert!(
            with_vitest_setup(
                Some("const a = { test: {} };\nconst b = { test: {} };\n"),
                None,
                true
            )
            .is_none()
        );
        // none yet: created
        assert!(
            with_vitest_setup(None, Some("./n.ts"), true)
                .unwrap()
                .text
                .contains("setupFiles: [\"./n.ts\"],\n    sequence: { shuffle: true },")
        );
    }

    #[test]
    fn bunfig_gets_preload_and_randomize() {
        let e = with_bun_test_setup("", Some("./test/no-network.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "[test]\npreload = [\"./test/no-network.ts\"]\nrandomize = true\n"
        );
        let some = "[install]\nminimumReleaseAge = 604800\n\n[test]\npreload = [\"./setup.ts\"]\n";
        let e = with_bun_test_setup(some, Some("./n.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "[install]\nminimumReleaseAge = 604800\n\n[test]\npreload = [\"./setup.ts\"]\nrandomize = true\n"
        );
        assert!(!e.setup);
        assert!(
            with_bun_test_setup(
                "[test]\npreload = \"./a.ts\"\nrandomize = false\n",
                Some("./n.ts"),
                true
            )
            .is_none()
        );
    }

    #[test]
    fn jest_config_gets_setup_and_randomize() {
        let f = "<rootDir>/test/no-network.cjs";
        // package.json without a jest key: a new one, first
        let pkg = "{\n  \"name\": \"shop\",\n  \"devDependencies\": {\n    \"jest\": \"^30.0.0\"\n  }\n}\n";
        let e = with_jest_setup("package.json", pkg, Some(f), true).unwrap();
        assert_eq!(
            e.text,
            "{\n  \"jest\": {\"setupFilesAfterEnv\": [\"<rootDir>/test/no-network.cjs\"], \"randomize\": true},\n  \"name\": \"shop\",\n  \"devDependencies\": {\n    \"jest\": \"^30.0.0\"\n  }\n}\n"
        );
        assert!(e.setup && e.shuffle);
        // its jest object: the file goes first in the list it has, randomize is added
        let pkg = "{\n  \"jest\": {\n    \"setupFilesAfterEnv\": [\n      \"@testing-library/jest-dom\"\n    ],\n    \"testEnvironment\": \"node\"\n  }\n}\n";
        assert_eq!(
            with_jest_setup("package.json", pkg, Some(f), true)
                .unwrap()
                .text,
            "{\n  \"jest\": {\n    \"randomize\": true,\n    \"setupFilesAfterEnv\": [\n      \"<rootDir>/test/no-network.cjs\",\n      \"@testing-library/jest-dom\"\n    ],\n    \"testEnvironment\": \"node\"\n  }\n}\n"
        );
        // a value the project set is kept; projects, a config path: nothing
        assert!(
            with_jest_setup(
                "package.json",
                "{\"jest\": {\"randomize\": false}}",
                None,
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup(
                "package.json",
                "{\"jest\": {\"projects\": [\"a\"]}}",
                Some(f),
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup("package.json", "{\"jest\": \"./jest.json\"}", Some(f), true).is_none()
        );
        assert_eq!(
            with_jest_setup("jest.config.json", "{}\n", None, true)
                .unwrap()
                .text,
            "{ \"randomize\": true }\n"
        );
        // a module: its one exported object
        let js = "/** @type {import('jest').Config} */\nmodule.exports = {\n  testEnvironment: \"node\",\n};\n";
        assert_eq!(
            with_jest_setup("jest.config.js", js, Some(f), true)
                .unwrap()
                .text,
            "/** @type {import('jest').Config} */\nmodule.exports = {\n  setupFilesAfterEnv: [\"<rootDir>/test/no-network.cjs\"],\n  randomize: true,\n  testEnvironment: \"node\",\n};\n"
        );
        let ts = "import type { Config } from \"jest\";\n\nconst config: Config = {\n  setupFilesAfterEnv: [\"./setup.ts\"],\n};\n\nexport default config;\n";
        let e = with_jest_setup("jest.config.ts", ts, Some(f), true).unwrap();
        assert!(!e.setup && e.shuffle);
        assert!(
            e.text
                .contains("const config: Config = {\n  randomize: true,\n  setupFilesAfterEnv")
        );
        // two objects, or projects: code Forge does not edit
        assert!(
            with_jest_setup(
                "jest.config.js",
                "const a = {};\nmodule.exports = { ...a };\n",
                Some(f),
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup(
                "jest.config.js",
                "module.exports = { projects: [\"a\"] };\n",
                Some(f),
                true
            )
            .is_none()
        );
    }
}
