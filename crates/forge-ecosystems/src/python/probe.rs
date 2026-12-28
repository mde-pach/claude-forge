//! Probe `python` (spec 03.69): the environment at a path a way found (a virtual environment's directory,
//! a prefix, or an interpreter), as the interpreter itself says: its prefix, its package directories and its
//! `major.minor` version. The interpreter runs isolated and without `site` (`-I -S`), so none of the environment's
//! start-up code (`.pth` files) runs. Without `site`, `sys.prefix` and `sysconfig`'s paths are the base
//! interpreter's (`site` makes them the virtual environment's), so the snippet takes the prefix from the
//! `pyvenv.cfg` beside the interpreter's folder, as `site` would, and the package directories under it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::world::proc::Invocation;
use forge_sdk::Ports;
use forge_sdk::ecosystem::{EnvironmentValue, Probed};

/// Prints the prefix (a virtual environment's: the folder holding `pyvenv.cfg` above the interpreter's), the
/// version and the package directories, one per line.
const PY_PATHS: &str = r#"import os, sys, sysconfig
venv = os.path.dirname(os.path.dirname(os.path.abspath(sys.executable)))
prefix = venv if os.path.isfile(os.path.join(venv, "pyvenv.cfg")) else sys.prefix
print(prefix)
print("%d.%d" % sys.version_info[:2])
paths = sysconfig.get_paths(vars={"base": prefix, "platbase": prefix})
for k in ("purelib", "platlib"):
    print(paths[k])
"#;

/// An interpreter answers in well under this; one that does not is none.
const LIMIT: Duration = Duration::from_secs(10);

/// The environment at `path`; `None` when it holds no interpreter that answers.
pub(super) fn python_sysconfig(path: &Path, ports: &Ports<'_>) -> Option<Probed> {
    let exe = interpreter(path)?;
    let inv = Invocation::new(&exe).args(["-I", "-S", "-c", PY_PATHS]).timeout(LIMIT);
    let out = ports.proc.run(&inv).ok().filter(|o| o.status.success())?;
    let text = out.stdout_text();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let (prefix, version) = (lines.next()?, lines.next()?);
    let mut packages: Vec<String> = Vec::new();
    for p in lines.map(str::to_owned) {
        if !packages.contains(&p) {
            packages.push(p);
        }
    }
    let values = [
        (EnvironmentValue::Interpreter, vec![exe.to_string_lossy().into_owned()]),
        (EnvironmentValue::Packages, packages),
        (EnvironmentValue::Version, vec![version.to_owned()]),
    ];
    Some(Probed { root: PathBuf::from(prefix), values: BTreeMap::from(values) })
}

/// The interpreter at `path`: the path itself when it is a file, else the one in its `bin` (`Scripts` on Windows).
pub(super) fn interpreter(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    ["bin/python3", "bin/python", "Scripts/python.exe"].iter().map(|r| path.join(r)).find(|p| p.is_file())
}
