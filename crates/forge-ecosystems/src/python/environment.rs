//! Prepare `python-paths`: a copy of the project with its virtual environments linked (a base tree). The project's
//! own code those environments import (`.pth` files, editable installs' finders) must come from the copy, through
//! `PYTHONPATH`, and each environment's python must import none of it from the working tree.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use forge_core::world::proc::Invocation;
use forge_sdk::Ports;
use forge_sdk::ecosystem::{EnvVar, NotIsolated, PrepareInput};
use forge_sdk::files::{EntryKind, FileView};
use regex::Regex;

/// The variable the copy's paths go in.
const PYTHONPATH: &str = "PYTHONPATH";

/// The project modules a venv's python could import from the working tree (argv: root, venv).
const PY_LEAKS: &str = r#"import importlib.util, os, sys
root, venv = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
def real(p):
    p = os.path.realpath(p)
    return (p == root or p.startswith(root + os.sep)) and not (p == venv or p.startswith(venv + os.sep))
names = set()
for p in sys.path:
    if p and os.path.isdir(p) and real(p):
        for e in os.listdir(p):
            if e.endswith(".py") and e[:-3].isidentifier(): names.add(e[:-3])
            elif e.isidentifier() and os.path.isfile(os.path.join(p, e, "__init__.py")): names.add(e)
for m in list(sys.modules.values()):
    mapping = getattr(m, "MAPPING", None)
    if (getattr(m, "__name__", "") or "").startswith("__editable__") and isinstance(mapping, dict):
        names.update(k for k, v in mapping.items() if isinstance(v, str) and real(v))
leak = []
for n in sorted(x for x in names if not x.startswith("__")):
    try:
        s = importlib.util.find_spec(n)
    except Exception:
        continue
    if s is None: continue
    where = s.origin if s.origin not in (None, "namespace", "built-in", "frozen") else next(iter(s.submodule_search_locations or []), None)
    if where and real(where): leak.append(n)
print(" ".join(leak[:5]))
"#;

/// The repository paths the venvs add through their `.pth` files and editable finders, as their copies, put first
/// on `PYTHONPATH`; then each venv's python checks it imports no project module from the working tree. No variable
/// when the venvs add no path.
pub(super) fn python_paths(input: &PrepareInput<'_>, ports: &Ports<'_>) -> Result<Vec<EnvVar>, NotIsolated> {
    let repo = FileView::new(input.root);
    let mut paths: Vec<PathBuf> = Vec::new();
    for venv in input.environments {
        for found in added_paths(&repo, venv) {
            if let Ok(rel) = found.strip_prefix(input.root) {
                let to = input.copy.join(rel);
                if !paths.contains(&to) {
                    paths.push(to);
                }
            }
        }
    }
    let inherited: Vec<PathBuf> =
        ports.env.get_os(PYTHONPATH).map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    let joined = std::env::join_paths(paths.iter().chain(&inherited)).unwrap_or_default();
    for venv in input.environments {
        check_isolated(input, venv, &joined, ports)?;
    }
    Ok(if paths.is_empty() { Vec::new() } else { vec![EnvVar { name: PYTHONPATH.to_owned(), value: joined }] })
}

/// The files of a venv's site-packages directories (`lib*/<python>/site-packages`): (path, name).
fn site_files(repo: &FileView, venv: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for lib in ["lib", "lib64"] {
        let lib_dir = format!("{venv}/{lib}");
        for py in repo.entries(&lib_dir).unwrap_or_default().into_iter().filter(|e| e.kind == EntryKind::Dir) {
            let site = format!("{lib_dir}/{}/site-packages", py.name);
            let files = repo.entries(&site).unwrap_or_default().into_iter().filter(|e| e.kind == EntryKind::File);
            out.extend(files.map(|e| (format!("{site}/{}", e.name), e.name)));
        }
    }
    out
}

/// The paths one site-packages file adds (its text read only when it adds some): a `.pth` file's lines, an editable
/// finder's mapped packages' parents.
fn file_paths(name: &str, text: impl FnOnce() -> String) -> Vec<PathBuf> {
    static MAPPING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"'(/[^']+)'|"(/[^"]+)""#).expect("a valid regex"));
    if name.ends_with(".pth") {
        return text().lines().filter(|l| !l.starts_with("import") && !l.starts_with('#')).map(PathBuf::from).collect();
    }
    if !(name.starts_with("__editable__") && name.ends_with("finder.py")) {
        return Vec::new();
    }
    let text = text();
    let mapped = text.lines().filter(|l| l.starts_with("MAPPING")).flat_map(|l| MAPPING.captures_iter(l));
    mapped
        .filter_map(|c| {
            let p = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            Path::new(p).parent().map(Path::to_path_buf)
        })
        .collect()
}

/// The absolute paths a venv's site-packages add.
fn added_paths(repo: &FileView, venv: &str) -> Vec<PathBuf> {
    let read = |path: &str| repo.read_text(path).ok().flatten().unwrap_or_default();
    site_files(repo, venv).into_iter().flat_map(|(path, name)| file_paths(&name, || read(&path))).collect()
}

/// The venv's python, run in the copy with `PYTHONPATH`, imports no project module from the working tree.
fn check_isolated(
    input: &PrepareInput<'_>,
    venv: &str,
    pythonpath: &OsString,
    ports: &Ports<'_>,
) -> Result<(), NotIsolated> {
    let python = input.root.join(venv).join("bin/python");
    if !python.exists() {
        return Ok(());
    }
    let venv_real = std::fs::canonicalize(input.root.join(venv)).unwrap_or_else(|_| input.root.join(venv));
    let inv = Invocation::new(&python)
        .cwd(input.copy)
        .env(PYTHONPATH, pythonpath)
        .args(["-c", PY_LEAKS])
        .arg(input.root)
        .arg(&venv_real);
    let cannot = || NotIsolated(format!("could not check which code {venv}/bin/python imports"));
    let out = ports.proc.run(&inv).map_err(|_| cannot())?;
    if !out.status.success() {
        return Err(cannot());
    }
    let leak = out.stdout_text().trim().to_owned();
    if leak.is_empty() {
        Ok(())
    } else {
        Err(NotIsolated(format!("{venv}/bin/python imports {leak} from the working tree, not from the copy")))
    }
}
