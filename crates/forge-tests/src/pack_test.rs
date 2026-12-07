//! The cases of `claude-forge pack test --json` (spec 02.64–02.69), run once per build of the binary.
//!
//! nextest starts the `packs` test binary to list its trials, then once per trial. Listing must not wait for the
//! cases to run, or every behaviour test would wait for them too: the trial names come from `pack dump` (each
//! item's `tests`, [`names`]), and the listing starts `pack test` in the background ([`start`]), beside the behaviour
//! tests. (Not at a lower priority: the cases' type service, starved, then answers too late.) Each trial then reads
//! its case from that one run's result ([`outcome`]): `<shared cache>/pack-test/<key>/`, keyed by what a result
//! depends on: the binary under test (which embeds the bundled packs and their cases) and this test binary (the
//! harness: sandbox, mirror), each by path, size and modification time; one small file per item. The first process to find no result takes the lock
//! and runs the cases (the background one, or a trial when it is gone); the others wait on the lock, then read. A
//! new build of either runs the cases again.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use crate::paths;
use crate::project::Project;
use crate::run::parse_json_lines;

/// The variable that makes the `packs` test binary run the cases and exit (the background run of [`start`]).
pub const RUNNER: &str = "FORGE_TESTS_PACK_RUNNER";

/// The `expect` keys of an item's `tests` that hold cases (02.64); `deps` holds what the cases install.
const CASE_KEYS: &[&str] = &["match", "no_match"];

/// The file of a result that holds the run's exit code and stderr; it is written last.
const RUN_FILE: &str = "run.json";

/// How long an earlier build's result is kept: another checkout's trials may still be reading it.
const KEEP_OLD: Duration = Duration::from_secs(3600);

/// The trial name of a case: `<item>::<expect>[<case>]`. The one source of both the listed names (from `pack dump`)
/// and the run's (from `pack test` lines).
fn trial_name(item: &str, expect: &str, case: &Value) -> String {
    match case {
        Value::String(s) => format!("{item}::{expect}[{s}]"),
        other => format!("{item}::{expect}[{other}]"),
    }
}

/// The trial name of every case `pack test` runs, from `pack dump`: each item of every kind that has `tests`, in
/// dump order.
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
    for pack in entries(&dump["packs"]).map(|(_, pack)| pack) {
        for (id, item) in entries(pack).flat_map(|(_, kind)| entries(kind)) {
            for key in CASE_KEYS {
                let count = item["value"]["tests"][*key].as_array().map_or(0, Vec::len);
                names.extend((0..count).map(|i| trial_name(id, key, &json!(i))));
            }
        }
    }
    Ok(names)
}

/// The entries of a JSON object (none when it is something else).
fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

/// Starts the cases' one run in the background, unless this build's result is already kept: this test binary
/// again, with [`RUNNER`] set, detached from the listing.
pub fn start() {
    let Ok(bin) = paths::forge_bin() else { return };
    if result_dir(&bin).join(RUN_FILE).is_file() {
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

/// The outcome of the case named `name`: `Ok` when it passed, else what happened. Runs the cases first when this
/// build has no result yet.
pub fn outcome(name: &str) -> Result<(), String> {
    let dir = result_dir(&paths::forge_bin()?);
    ensure(&dir);
    let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap_or_default();
    let run: Value = serde_json::from_str(&read(RUN_FILE)).unwrap_or_default();
    let item = name.split_once("::").map_or(name, |(item, _)| item);
    let line = read(&item_file(item))
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|line| line_name(line).as_deref() == Some(name));
    match line {
        Some(line) if line["outcome"] == "pass" => Ok(()),
        Some(line) => Err(match line["detail"].as_str() {
            Some(d) => format!("{d}\n{line}"),
            None => line.to_string(),
        }),
        None => Err(format!(
            "`claude-forge pack test --json` printed no line for {name} (exit {})\n--- stderr\n{}",
            run["code"],
            run["stderr"].as_str().unwrap_or_default()
        )),
    }
}

/// Runs the cases into `dir` once: the background run's job, or a trial's when the background run is gone.
pub fn ensure_run() {
    if let Ok(bin) = paths::forge_bin() {
        ensure(&result_dir(&bin));
    }
}

/// The trial name of a line of `pack test --json`; `None` when the line lacks its item, expect or case.
fn line_name(line: &Value) -> Option<String> {
    let (item, expect) = (line["item"].as_str()?, line["expect"].as_str()?);
    (!line["case"].is_null()).then(|| trial_name(item, expect, &line["case"]))
}

/// An item's file in a result: its id with `/` written `%2F` (and `%` as `%25`).
fn item_file(item: &str) -> String {
    format!("{}.jsonl", item.replace('%', "%25").replace('/', "%2F"))
}

/// The lock of the results: held by the process that runs the cases.
fn lock_file() -> Option<fs::File> {
    let dir = paths::shared_cache().join("pack-test");
    fs::create_dir_all(&dir).ok()?;
    fs::File::create(dir.join(".lock")).ok()
}

/// The results' lock when no process holds it (no pack test is running), for `cargo t` to clear old test projects.
pub fn lock_if_idle() -> Option<fs::File> {
    let lock = lock_file()?;
    lock.try_lock().ok()?;
    Some(lock)
}

/// Makes `dir` hold this build's result: unless it does, takes the lock, then (when no other process made it while
/// this one waited) runs `pack test --json` and writes the result.
fn ensure(dir: &Path) {
    if dir.join(RUN_FILE).is_file() {
        return;
    }
    let _lock = lock_file().filter(|lock| lock.lock().is_ok());
    if dir.join(RUN_FILE).is_file() {
        return;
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
    if let Some(docker) = paths::machine_docker_config() {
        project.env("DOCKER_CONFIG", &docker.display().to_string());
    }
    let run = project.forge(["pack", "test", "--json"]);
    let mut stderr = run.stderr.clone();
    let lines = parse_json_lines(&run.stdout).unwrap_or_else(|e| {
        stderr = format!("`claude-forge pack test --json` printed something else than JSON ({e})\n{stderr}");
        Vec::new()
    });
    // A line that names no case is reported with every trial that finds no line.
    for line in lines.iter().filter(|l| line_name(l).is_none()) {
        stderr =
            format!("`claude-forge pack test --json` printed a line without item, expect or case: {line}\n{stderr}");
    }
    // Written in a directory of its own, then renamed into place whole.
    let tmp = dir.with_extension(format!("{}.tmp", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    if fs::create_dir_all(&tmp).is_err() {
        return;
    }
    let mut items: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for line in &lines {
        let file = item_file(line["item"].as_str().unwrap_or("<no item>"));
        items.entry(file).or_default().push_str(&format!("{line}\n"));
    }
    let written = items.iter().all(|(file, text)| fs::write(tmp.join(file), text).is_ok())
        && fs::write(tmp.join(RUN_FILE), json!({"code": run.code, "stderr": stderr}).to_string()).is_ok();
    if !written || fs::rename(&tmp, dir).is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    // Earlier builds' results are stale.
    for old in dir.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.path() != dir && old.file_name() != ".lock" && age.is_some_and(|a| a > KEEP_OLD) {
            let _ = fs::remove_dir_all(old.path()).or_else(|_| fs::remove_file(old.path()));
        }
    }
}

fn result_dir(bin: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    for file in [Some(bin.to_path_buf()), std::env::current_exe().ok()].into_iter().flatten() {
        file.hash(&mut hasher);
        if let Ok(meta) = fs::metadata(&file) {
            meta.len().hash(&mut hasher);
            meta.modified().ok().hash(&mut hasher);
        }
    }
    paths::shared_cache().join("pack-test").join(format!("{:016x}", hasher.finish()))
}
