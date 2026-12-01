//! Python libraries and packaging (`python.sh`): type stubs that mirror a module, pinned
//! requirements, uv's lock.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::Report;

use crate::Run;
use crate::util::{basename, dirname, has_word, py_word, re};

/// `forge_py_public`: the public names of a Python module: the entries of `__all__` when it
/// has one, else its top-level def and class names without a leading underscore.
fn py_public(text: &str) -> BTreeSet<String> {
    let (mut all, mut inall) = (false, false);
    let mut a = BTreeSet::new();
    let mut d = BTreeSet::new();
    for l in text.lines() {
        if re(r"^__all__[ \t]*(:[^=]*)?\+?=").is_match(l) {
            all = true;
            inall = true;
        }
        if inall {
            for c in re(r#"["']([A-Za-z_][A-Za-z0-9_]*)["']"#).captures_iter(l) {
                a.insert(c[1].to_owned());
            }
            if l.contains(']') || l.contains(')') {
                inall = false;
            }
            continue;
        }
        if let Some(c) =
            re(r"^(?:(?:async[ \t]+)?def|class)[ \t]+([A-Za-z][A-Za-z0-9_]*)").captures(l)
        {
            d.insert(c[1].to_owned());
        }
    }
    if all { a } else { d }
}

/// Every top-level def and class name, private ones included.
fn py_defined(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| {
            re(r"^(?:(?:async[ \t]+)?def|class)[ \t]+([A-Za-z_][A-Za-z0-9_]*)")
                .captures(l)
                .map(|c| c[1].to_owned())
        })
        .collect()
}

/// `forge_py_module`: the module path inside its top-level package ("experimental/client" for
/// pkg/experimental/client.py and for pkg-api/pkg_api/experimental/client.pyi): directories
/// with an `__init__.py` or `__init__.pyi` count as packages, the topmost one is dropped.
fn py_module(run: &Run<'_>, path: &str) -> String {
    let mut d = dirname(path);
    let b = basename(path);
    let mut m = b
        .strip_suffix(".pyi")
        .or_else(|| b.strip_suffix(".py"))
        .unwrap_or(b)
        .to_owned();
    let mut top = String::new();
    while d != "."
        && d != "/"
        && (run.exists(&format!("{d}/__init__.py")) || run.exists(&format!("{d}/__init__.pyi")))
    {
        if !top.is_empty() {
            m = format!("{top}/{m}");
        }
        top = basename(&d).to_owned();
        d = dirname(&d);
    }
    m
}

/// `forge_stub_sync`: for each changed module that gained public names, each .pyi stub in the
/// repository with the same module path mentions every new name.
pub fn stub_sync(run: &Run<'_>, _args: &[String]) -> Report {
    let mut r = Report::default();
    let stubs: Vec<(String, String)> = run
        .ls_files(&["--cached", "--others", "--exclude-standard", "--", "*.pyi"])
        .into_iter()
        .filter(|s| run.exists(s))
        .map(|s| (py_module(run, &s), s))
        .collect();
    if stubs.is_empty() {
        return r;
    }
    for f in run.files().iter().filter(|f| f.ends_with(".py")) {
        let module = py_module(run, f);
        let mine: Vec<&String> = stubs
            .iter()
            .filter(|(m, _)| *m == module)
            .map(|(_, s)| s)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let now = py_public(&run.read(f).unwrap_or_default());
        let then: BTreeSet<String> = match run.base(f) {
            Some(b) => py_public(&b).into_iter().chain(py_defined(&b)).collect(),
            None => BTreeSet::new(),
        };
        let new: Vec<&String> = now.iter().filter(|n| !then.contains(*n)).collect();
        if new.is_empty() {
            continue;
        }
        for s in mine {
            let text = run.read(s).unwrap_or_default();
            let missing: Vec<&str> = new
                .iter()
                .filter(|n| !has_word(&text, n, py_word))
                .map(|n| n.as_str())
                .collect();
            if !missing.is_empty() {
                // the stub is not part of the change: a finding about the change as a whole
                r.findings.push(run.finding(format!(
                    "The stub {s} does not have {}, new in {f}; add it there too.",
                    missing.join(", ")
                )));
            }
        }
    }
    r
}

/// `forge_pinned_requirements`: an entry a change adds to a requirements file pins an exact
/// version where the file does: its base copy pins every entry, or the change created it (an
/// added entry: a line the base copy does not have). A
/// file that writes ranges or bare names keeps its own convention, and the whole project
/// (`--all`) has no change to hold to one.
pub fn pinned_requirements(run: &Run<'_>, _args: &[String]) -> Report {
    run.check.mark_attributed();
    let mut r = Report::default();
    if run.all() {
        return r;
    }
    for f in run.files() {
        let base = run.base(f);
        if base
            .as_deref()
            .is_some_and(|b| forge_detect::deps::requirements_pinned(b) == Some(false))
        {
            continue;
        }
        // the entries the change added: lines its base copy does not have (as many times)
        let mut before: BTreeMap<&str, usize> = BTreeMap::new();
        for l in base.as_deref().unwrap_or("").lines() {
            *before.entry(l.trim()).or_default() += 1;
        }
        let text = run.read(f).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if let Some(k) = before.get_mut(line.trim()).filter(|k| **k > 0) {
                *k -= 1;
                continue;
            }
            if !forge_detect::deps::unpinned_requirement(line) {
                continue;
            }
            let entry = line.split(" #").next().unwrap_or(line).trim();
            let name = re(r"^[A-Za-z0-9][A-Za-z0-9._-]*(\[[^\]]*\])?")
                .find(entry)
                .map_or(entry, |m| m.as_str());
            let why = if base.is_some() {
                "as the file's other entries are"
            } else {
                "so every install gets the same version"
            };
            r.findings.push(run.at(
                f,
                Some(n),
                format!("`{entry}` has no exact version: pin it (`{name}==<version>`), {why}."),
            ));
        }
    }
    r
}

/// `forge_uv_lock`: uv.lock matches pyproject.toml, kept so as [`crate::lock::keep`] says.
pub fn uv_lock(run: &Run<'_>, _args: &[String]) -> Report {
    match crate::lock::of(run, "uv") {
        Ok(l) => crate::lock::keep(run, &l),
        Err(e) => run.only_note(forge_core::NoteKind::ForgeFailure, e),
    }
}
