//! A copy of the project with its virtual environments linked (a base tree, §10.6): the
//! project's own code they import (`.pth` files, editable installs' finders) must come from the
//! copy, through `PYTHONPATH`, and each environment's python must import none of it from the
//! working tree.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The project modules a venv's python could import from the working tree.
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

/// Prepare `python-paths`: the repository paths the linked venvs (`venvs`, relative to `root`)
/// add through their .pth files and editable finders, as their copies in `dest`, put first on
/// `PYTHONPATH`; then each venv's python checks it imports no project module from the working
/// tree (Err: why the copy is not isolated). No variable when the venvs add no path.
pub fn python_paths(
    root: &Path,
    venvs: &[String],
    dest: &Path,
) -> Result<Vec<(String, OsString)>, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mapping = regex::Regex::new(r#"'(/[^']+)'|"(/[^"]+)""#).expect("regex");
    for v in venvs {
        for lib in ["lib", "lib64"] {
            let Ok(rd) = std::fs::read_dir(root.join(v).join(lib)) else {
                continue;
            };
            for py in rd.flatten() {
                let sp = py.path().join("site-packages");
                let Ok(entries) = std::fs::read_dir(&sp) else {
                    continue;
                };
                for e in entries.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    let text = std::fs::read_to_string(e.path()).unwrap_or_default();
                    let mut found: Vec<PathBuf> = Vec::new();
                    if n.ends_with(".pth") {
                        found.extend(
                            text.lines()
                                .filter(|l| !l.starts_with("import") && !l.starts_with('#'))
                                .map(PathBuf::from),
                        );
                    } else if n.starts_with("__editable__") && n.ends_with("finder.py") {
                        for l in text.lines().filter(|l| l.starts_with("MAPPING")) {
                            for c in mapping.captures_iter(l) {
                                let p = c
                                    .get(1)
                                    .or_else(|| c.get(2))
                                    .map(|m| m.as_str())
                                    .unwrap_or("");
                                if let Some(parent) = Path::new(p).parent() {
                                    found.push(parent.to_path_buf());
                                }
                            }
                        }
                    }
                    for p in found {
                        if let Ok(rel) = p.strip_prefix(root) {
                            let to = dest.join(rel);
                            if !paths.contains(&to) {
                                paths.push(to);
                            }
                        }
                    }
                }
            }
        }
    }
    let pp = std::env::join_paths(
        paths.iter().chain(
            std::env::var_os("PYTHONPATH")
                .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
                .unwrap_or_default()
                .iter(),
        ),
    )
    .unwrap_or_default();
    for v in venvs {
        let python = root.join(v).join("bin/python");
        if !python.exists() {
            continue;
        }
        let venv_real = std::fs::canonicalize(root.join(v)).unwrap_or_else(|_| root.join(v));
        let out = Command::new(&python)
            .current_dir(dest)
            .env("PYTHONPATH", &pp)
            .args(["-c", PY_LEAKS])
            .arg(root)
            .arg(&venv_real)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| format!("could not check which code {v}/bin/python imports"))?;
        if !out.status.success() {
            return Err(format!("could not check which code {v}/bin/python imports"));
        }
        let leak = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !leak.is_empty() {
            return Err(format!(
                "{v}/bin/python imports {leak} from the working tree, not from the copy"
            ));
        }
    }
    Ok(if paths.is_empty() {
        Vec::new()
    } else {
        vec![("PYTHONPATH".to_string(), pp)]
    })
}
