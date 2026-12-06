//! The cases of `claude-forge pack test --json` (spec 02.64–02.69), run once per build of the binary.
//!
//! nextest starts the `packs` test binary to list its trials, then once per trial. Listing must not wait for the
//! cases to run, or every behaviour test would wait for them too: the trial names come from `pack dump` (each
//! item's `tests`), and the listing starts `pack test` in the background ([`start`]), beside the behaviour tests.
//! (Not at a lower priority: the cases' type service, starved, then answers too late.) Each trial then waits for that one run's result, kept in
//! `<shared cache>/pack-test/<key>.json` and keyed by the binary's path, size and modification time: the first
//! process to take the lock runs the cases (the background one, or a trial when it is gone), the others read its
//! result. A new build of the binary runs the cases again.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::paths;
use crate::project::Project;
use crate::run::parse_json_lines;

/// The variable that makes the `packs` test binary run the cases and exit (the background run of [`start`]).
pub const RUNNER: &str = "FORGE_TESTS_PACK_RUNNER";

/// The `expect` keys of an item's `tests` that hold cases (02.64); `deps` holds what the cases install.
const CASE_KEYS: &[&str] = &["match", "no_match", "selected", "not_selected"];

/// One test case's outcome, as one trial.
#[derive(Debug, Clone)]
pub struct Case {
    /// The trial name: `<item>::<expect>[<case>]`.
    pub name: String,
    /// Whether it passed.
    pub passed: bool,
    /// What happened (the case's `detail`, and the whole line).
    pub detail: String,
}

/// Every case of every loaded rule, policy and capability, or why `pack test` could not give them.
pub fn cases() -> Result<Vec<Case>, String> {
    let bin = paths::forge_bin()?;
    let (code, stdout, stderr) = cached_run(&bin);
    let lines = parse_json_lines(&stdout)
        .map_err(|e| format!("`claude-forge pack test --json` printed something else than JSON ({e})\n{stderr}"))?;
    if lines.is_empty() && code != 0 {
        return Err(format!("`claude-forge pack test --json` exited {code} with no case\n--- stderr\n{stderr}"));
    }
    Ok(lines.iter().map(case).collect())
}

/// The trial name of every case `pack test` runs, from `pack dump`: `<item>::<expect>[<index>]`, in dump order.
pub fn names() -> Result<Vec<String>, String> {
    paths::forge_bin()?;
    let project = Project::new();
    let run = project.forge(["pack", "dump"]);
    if run.code != 0 {
        return Err(format!("`claude-forge pack dump` exited {}\n--- stderr\n{}", run.code, run.stderr));
    }
    let dump: Value =
        serde_json::from_str(&run.stdout).map_err(|e| format!("`claude-forge pack dump` printed no JSON ({e})"))?;
    let mut names = Vec::new();
    for pack in dump["packs"].as_object().into_iter().flat_map(|packs| packs.values()) {
        for kind in ["rules", "policies", "capabilities"] {
            for (id, item) in pack[kind].as_object().into_iter().flatten() {
                for key in CASE_KEYS {
                    let count = item["value"]["tests"][*key].as_array().map_or(0, Vec::len);
                    names.extend((0..count).map(|i| format!("{id}::{key}[{i}]")));
                }
            }
        }
    }
    Ok(names)
}

/// Starts the cases' one run in the background, unless this build's result is already kept: this test binary
/// again, with [`RUNNER`] set, detached from the listing.
pub fn start() {
    let Ok(bin) = paths::forge_bin() else { return };
    if cache_file(&bin).is_file() {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    let mut cmd = Command::new(me);
    cmd.env(RUNNER, "1");
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let _ = cmd.spawn();
}

fn case(line: &Value) -> Case {
    let item = line["item"].as_str().unwrap_or("<no item>");
    let index = match &line["case"] {
        Value::String(s) => s.clone(),
        Value::Null => "?".into(),
        other => other.to_string(),
    };
    let expect = line["expect"].as_str().unwrap_or("case");
    let outcome = line["outcome"].as_str().unwrap_or("");
    let passed = matches!(outcome, "pass" | "passed" | "ok");
    let detail = match line["detail"].as_str() {
        Some(d) => format!("{d}\n{line}"),
        None => line.to_string(),
    };
    Case { name: format!("{item}::{expect}[{index}]"), passed, detail }
}

/// `(exit code, stdout, stderr)` of `pack test --json`, from the cache when this binary already ran it.
fn cached_run(bin: &Path) -> (i32, String, String) {
    let file = cache_file(bin);
    // One process runs `pack test`; the others (nextest runs each trial in its own process) wait on the lock and
    // then read its result.
    let _lock = file.parent().and_then(|dir| {
        fs::create_dir_all(dir).ok()?;
        let lock = fs::File::create(dir.join(".lock")).ok()?;
        lock.lock().ok()?;
        Some(lock)
    });
    if let Some(cached) = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        let text = |k: &str| cached[k].as_str().unwrap_or_default().to_string();
        let code = cached["code"].as_i64().and_then(|c| i32::try_from(c).ok()).unwrap_or(-1);
        return (code, text("stdout"), text("stderr"));
    }
    // A fresh git repository with no project pack: only the bundled packs' cases run. The cases judge rules against
    // the real tools of this machine, as a person running `forge pack test` does (resolution 225): runtimes and
    // programs Forge does not download (node, docker, …) are machine copies found on the machine's `PATH`, and
    // docker keeps its CLI plugins (Compose) through `DOCKER_CONFIG`. HOME, state and caches stay the sandbox's.
    let project = Project::new();
    project.env("PATH", &format!("{}:{}", project.sandbox_bin().display(), paths::machine_path()));
    // The case projects' installs are kept in the shared cache across runs, and their venvs link to the Python uv
    // installed: that Python is kept beside them, not in this sandbox's data directory, which is removed with it.
    project.env("UV_PYTHON_INSTALL_DIR", &paths::shared_cache().join("uv-python").display().to_string());
    if let Some(dir) = paths::machine_docker_config() {
        project.env("DOCKER_CONFIG", &dir.display().to_string());
    }
    let run = project.forge(["pack", "test", "--json"]);
    let record = json!({"code": run.code, "stdout": run.stdout, "stderr": run.stderr});
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
        // Earlier builds' results are stale: keep only this one.
        for old in fs::read_dir(dir).into_iter().flatten().flatten() {
            if old.file_name() != ".lock" {
                let _ = fs::remove_file(old.path());
            }
        }
        let tmp = dir.join(format!(".{}.tmp", std::process::id()));
        if fs::write(&tmp, record.to_string()).is_ok() {
            let _ = fs::rename(&tmp, &file);
        }
    }
    (run.code, run.stdout, run.stderr)
}

fn cache_file(bin: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    bin.hash(&mut hasher);
    if let Ok(meta) = fs::metadata(bin) {
        meta.len().hash(&mut hasher);
        if let Ok(modified) = meta.modified() {
            modified.hash(&mut hasher);
        }
    }
    paths::shared_cache().join("pack-test").join(format!("{:016x}.json", hasher.finish()))
}
