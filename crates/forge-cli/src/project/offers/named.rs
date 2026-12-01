//! The offers' two named operations: what a generic edit cannot say, because the config is spread
//! over several files with their own precedence (pytest's) or is code (Vitest's, Jest's).
//! Everything else is the offer's data: the plugins, settings, package managers, rules, files
//! and texts. The config readers and editors themselves are
//! [`forge_builtins_data::test_setup`]'s.

use std::collections::BTreeSet;

use forge_builtins_data::test_setup::{self, PytestSetup, Setting};
use forge_packs::model::Ecosystem;
use forge_packs::offer::{
    self as def, OfferStep, PytestOp, RunnerEditor, StrictKind, TestRunnersOp,
};

use super::{Env, Part, Step, add_part, and};

/// pytest's settings: each plugin the settings do not turn off and the project has none of the
/// settings of, declared or added with the package manager's command (with none, only the
/// plugins it declares), with its settings; the strictness settings it lacks in every form; the
/// filterwarnings entries the active rules expect. A file it cannot edit: only the plugins that
/// need no setting.
pub fn pytest(env: &Env, s: &OfferStep, op: &PytestOp) -> Option<Part> {
    let places = test_setup::pytest_places(Some(env.base())).ok()?;
    let cfg = test_setup::pytest_config(&|f| env.read(f), &places)?;
    let deps: BTreeSet<String> = env.declared(Ecosystem::Pypi).into_keys().collect();
    let add_cmd = env.command(&op.with);
    let mut add: Vec<String> = Vec::new();
    let mut want = PytestSetup::default();
    // the plugins offered, with whether they bring settings
    let mut chosen: Vec<(&def::PytestPlugin, bool)> = Vec::new();
    for p in &op.plugins {
        if p.unless_deps.iter().any(|d| deps.contains(d)) {
            continue;
        }
        let set = p.unless_opts.iter().any(|o| cfg.has_opt(o))
            || p.unless_keys.iter().any(|k| cfg.has_key(k));
        let have = deps.contains(&p.package);
        if cfg.disables(&p.plugin) || set || !(have || add_cmd.is_some()) {
            continue;
        }
        if !have {
            add.push(p.package.clone());
        }
        want.addopts.extend(p.addopts.iter().cloned());
        if !p.local_addopts.is_empty()
            && (op.local.iter().any(|d| deps.contains(d)) || !env.services().is_empty())
        {
            want.addopts.extend(p.local_addopts.iter().cloned());
        }
        for (k, v) in &p.keys {
            want.keys.push((k.clone(), setting(v)?));
        }
        let settings = !p.addopts.is_empty() || !p.keys.is_empty();
        chosen.push((p, settings));
    }
    let mut strict_why = Vec::new();
    for st in &op.strict {
        let has = match st.strict {
            StrictKind::Markers => cfg.strict_markers(),
            StrictKind::Config => cfg.strict_config(),
            StrictKind::Xfail => cfg.strict_xfail(),
        };
        if has {
            continue;
        }
        if let Some(o) = &st.addopt {
            want.addopts.push(o.clone());
        }
        if let Some(k) = &st.key {
            want.keys.push((k.clone(), Setting::Bool(true)));
        }
        strict_why.push(st.why.clone());
    }
    for (rule, entry) in &op.filterwarnings {
        if env.rule_active(rule) && !cfg.filters(entry) {
            want.filterwarnings.push(entry.clone());
        }
    }
    let file = cfg.file.path();
    let before = env.read(file).unwrap_or_default();
    let after = test_setup::with_pytest_setup(&before, &cfg, &want);
    if after.is_none() {
        // a file it cannot edit: only what needs no setting is offered
        add.retain(|a| {
            chosen
                .iter()
                .any(|(p, settings)| p.package == *a && !settings)
        });
        want = PytestSetup::default();
        strict_why.clear();
        if add.is_empty() {
            return None;
        }
    }
    let mut settings: Vec<String> = want.addopts.clone();
    settings.extend(want.keys.iter().map(|(k, _)| k.clone()));
    if !want.filterwarnings.is_empty() {
        settings.push("filterwarnings".into());
    }
    let mut why: Vec<String> = chosen
        .iter()
        .filter(|(p, settings)| add.contains(&p.package) || (*settings && after.is_some()))
        .map(|(p, _)| p.why.clone())
        .collect();
    why.extend(strict_why);
    if !want.filterwarnings.is_empty()
        && let Some(w) = &op.filterwarnings_why
    {
        why.push(w.clone());
    }
    let mut part = Part::default();
    if let (false, Some(cmd)) = (add.is_empty(), &add_cmd) {
        let packages: Vec<(String, String)> = add.iter().map(|a| (a.clone(), a.clone())).collect();
        part = add_part(s, cmd, &packages, s.failed.as_deref());
        part.why.clear();
    }
    if let Some(after) = after {
        let list = and(&settings);
        part.what.push((
            op.what.replace("{settings}", &list).replace("{file}", file),
            Vec::new(),
        ));
        part.steps.push(Step::Write {
            file: file.into(),
            before: env.read(file),
            after,
            added: Some(op.added.replace("{settings}", &list)),
            done: None,
        });
    }
    part.why = why;
    Some(part)
}

/// A setting's value from the data: an integer or a boolean.
fn setting(v: &serde_json::Value) -> Option<Setting> {
    v.as_bool()
        .map(Setting::Bool)
        .or_else(|| v.as_i64().map(Setting::Int))
}

/// The version of an npm package the project runs: its install's, else the root's declared
/// one (`""`: unknown).
fn npm_version(env: &Env, deps: &forge_detect::deps::Deps, name: &str) -> String {
    env.read(&format!("node_modules/{name}/package.json"))
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("version").and_then(|v| v.as_str()).map(str::to_owned))
        .or_else(|| deps.get(name).cloned())
        .unwrap_or_default()
}

/// The JavaScript test runners' configs, for each runner whose rule is active: the setup file
/// loaded before each test file (where the project has no package of `network.unless`, and its
/// package is declared or can be added), and a random order, each from the runner's version that
/// first reads it. The setup file is created from its template, its package added first.
pub fn test_runners(env: &Env, o: &def::Offer, s: &OfferStep, op: &TestRunnersOp) -> Option<Part> {
    use forge_detect::versions::satisfies;
    let deps = env.declared(Ecosystem::Npm);
    let net = &op.network;
    let pm = env.command(&net.with);
    let has_pkg = deps.contains_key(net.package.name());
    let network = !net.unless.iter().any(|d| deps.contains_key(d)) && (has_pkg || pm.is_some());
    let mut edits: Vec<(
        &def::TestRunner,
        String,
        Option<String>,
        test_setup::RunnerEdit,
    )> = Vec::new();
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
                let have = npm_version(env, &deps, &v.package);
                (
                    satisfies(&have, Some(&v.setup)),
                    satisfies(&have, Some(&v.shuffle)),
                )
            }
            None => (true, true),
        };
        let setup = (network && setup_ok).then_some(r.setup.as_.as_str());
        let edit = match r.editor {
            RunnerEditor::Vitest => {
                test_setup::with_vitest_setup(text.as_deref(), setup, shuffle_ok)
            }
            RunnerEditor::Bunfig => {
                test_setup::with_bun_test_setup(text.as_deref().unwrap_or(""), setup, shuffle_ok)
            }
            RunnerEditor::Jest => {
                test_setup::with_jest_setup(&file, text.as_deref().unwrap_or(""), setup, shuffle_ok)
            }
        };
        if let Some(e) = edit {
            edits.push((r, file, text, e));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let loads: Vec<&def::TestRunner> = edits
        .iter()
        .filter(|(_, _, _, e)| e.setup)
        .map(|(r, ..)| *r)
        .collect();
    let mut part = Part::default();
    if !loads.is_empty()
        && !has_pkg
        && let Some(cmd) = &pm
    {
        let p = &net.package;
        part = add_part(
            s,
            cmd,
            &[(p.name().to_string(), p.spec().to_string())],
            net.failed.as_deref(),
        );
    }
    let mut created = BTreeSet::new();
    for r in &loads {
        let f = &r.setup.file;
        if !env.base().join(f).exists() && created.insert(f.clone()) {
            let text = forge_packs::offer_file(o, env.base(), &r.setup.template)?;
            part.what.push((format!("create {f}"), Vec::new()));
            part.steps.push(Step::Write {
                file: f.clone(),
                before: None,
                after: String::from_utf8_lossy(&text).into_owned(),
                added: None,
                done: None,
            });
        }
    }
    part.why.clear();
    if !loads.is_empty() {
        part.why.push(net.why.clone());
    }
    if edits.iter().any(|(_, _, _, e)| e.shuffle) {
        part.why.push(op.shuffle_why.clone());
    }
    for (r, file, before, e) in edits {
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
        part.what.push((
            t.replace("{added}", &added).replace("{file}", &file),
            Vec::new(),
        ));
        part.steps.push(Step::Write {
            file,
            before,
            after: e.text,
            added: Some(added),
            done: None,
        });
    }
    Some(part)
}
