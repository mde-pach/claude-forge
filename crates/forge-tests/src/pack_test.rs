//! The cases of `claude-forge pack test --json` (spec 02.64–02.69), run once per build of the binary.
//!
//! nextest starts the `packs` test binary to list its trials, then once per trial. Listing must not wait for the
//! cases to run, or every behaviour test would wait for them too: the trial names come from `pack dump` (each
//! item's `tests`, [`names`]), and the listing starts `pack test` in the background ([`start`]), beside the behaviour
//! tests. (Not at a lower priority: the cases' type service, starved, then answers too late.) Each trial then reads
//! its case from that one run's result ([`outcome`]): `<shared cache>/pack-test/<key>/`, keyed by what a result
//! depends on: the binary under test (which embeds the bundled packs and their cases) and this test binary (the
//! harness: sandbox, mirror), each by path, size and modification time; one small file per item. The first process
//! to find no result takes the lock and runs the cases (the background one, or a trial when it is gone); the others
//! wait on the lock, then read. A new build of either runs the cases again.
//!
//! `forge pack test` installs each set of manifests its cases declare as a project of the cache,
//! `<cache root>/test-projects/<hash>/`, and never removes one: a run of the cases first removes the old ones
//! (`clear_projects`).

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
const CASE_KEYS: &[&str] = &["match", "no_match", "fails"];

/// The trial that fails when `pack test` ran a case no trial is named after: its failure would be seen by none.
const EVERY_CASE: &str = "pack-test::every-case-has-its-trial";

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

/// The trial name of every case `pack test` runs, from `pack dump` (each item of every kind that has `tests`, in
/// dump order), and `EVERY_CASE`.
pub fn names() -> Result<Vec<String>, String> {
    paths::forge_bin()?;
    let project = Project::new();
    let run = project.forge(["pack", "dump"]);
    if run.code != 0 {
        return Err(format!("`claude-forge pack dump` exited {}\n--- stderr\n{}", run.code, run.stderr));
    }
    let dump: Value =
        serde_json::from_str(&run.stdout).map_err(|e| format!("`claude-forge pack dump` printed no JSON ({e})"))?;
    let mut names = vec![EVERY_CASE.to_string()];
    for pack in entries(&dump["packs"]).map(|(_, pack)| pack) {
        for (id, item) in entries(pack).flat_map(|(_, kind)| entries(kind)) {
            let tests = &item["value"]["tests"];
            for key in CASE_KEYS {
                // A catalogue's `tests` is the list of its cases, each a `match` (05.106).
                let cases = if tests.is_array() && *key == "match" { tests } else { &tests[*key] };
                let count = cases.as_array().map_or(0, Vec::len);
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
    if name == EVERY_CASE {
        return every_case(&dir, &run);
    }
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

/// Fails when the run printed what no trial reads: a case [`names`] does not list, or a line that is not a case.
fn every_case(dir: &Path, run: &Value) -> Result<(), String> {
    let listed: std::collections::BTreeSet<String> = names()?.into_iter().collect();
    let texts = crate::files::files_below(dir).into_iter().filter(|f| f.extension().is_some_and(|x| x == "jsonl"));
    let lines: Vec<String> = texts
        .flat_map(|f| fs::read_to_string(f).unwrap_or_default().lines().map(str::to_string).collect::<Vec<_>>())
        .collect();
    let unread: Vec<&String> = lines
        .iter()
        .filter(|l| {
            let name = serde_json::from_str::<Value>(l).ok().as_ref().and_then(line_name);
            name.is_none_or(|name| !listed.contains(&name))
        })
        .collect();
    if lines.is_empty() || !unread.is_empty() {
        return Err(format!(
            "`claude-forge pack test --json` (exit {}) printed {} lines, these without a trial: {unread:#?}\n--- stderr\n{}",
            run["code"],
            lines.len(),
            run["stderr"].as_str().unwrap_or_default()
        ));
    }
    Ok(())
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

/// How long a test project stays in the shared cache after its install. When one was last used is written nowhere, so
/// one still in use is installed again, from the package managers' download caches.
const PROJECT_AGE: Duration = Duration::from_secs(2 * 24 * 3600);

/// What a removed test project is named until its files are gone.
const REMOVED: &str = ".removed-";

/// The lock of the shared cache's test projects: every `forge pack test` of the harness holds it shared
/// ([`use_projects`]), whichever run or checkout it is of; [`clear_projects`] needs it alone.
fn projects_lock() -> fs::File {
    let path = paths::shared_cache().join("test-projects.lock");
    fs::File::create(&path).unwrap_or_else(|e| panic!("cannot create {}: {e}", path.display()))
}

/// Holds the shared cache's test projects while a `forge pack test` runs: none is removed meanwhile.
pub(crate) fn use_projects() -> fs::File {
    let lock = projects_lock();
    lock.lock_shared().unwrap_or_else(|e| panic!("cannot lock the test projects: {e}"));
    lock
}

/// Removes the shared cache's test projects installed more than [`PROJECT_AGE`] ago, unless a `forge pack test` is
/// running. They are renamed under the lock, which no test then waits long for, and deleted after. Called under the
/// results' lock, so by one process at a time.
fn clear_projects() {
    let dir = paths::shared_cache_root().join("test-projects");
    let entries = || fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
    let lock = projects_lock();
    if lock.try_lock().is_err() {
        return;
    }
    for project in entries() {
        let name = project.file_name().to_string_lossy().into_owned();
        let age = project.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if !name.starts_with('.') && age.is_some_and(|age| age > PROJECT_AGE) {
            let _ = fs::rename(project.path(), dir.join(format!("{REMOVED}{name}")));
            let _ = fs::remove_file(dir.join(format!(".{name}.lock")));
        }
    }
    drop(lock);
    for removed in entries().filter(|e| e.file_name().to_string_lossy().starts_with(REMOVED)) {
        let _ = fs::remove_dir_all(removed.path());
    }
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
    clear_projects();
    // A fresh git repository with no project pack: only the bundled packs' cases run. The cases judge rules against
    // the real tools of this machine, as a person running `forge pack test` does (resolution 225): runtimes and
    // programs Forge does not download (node, docker, …) are machine copies found on the machine's `PATH`, and
    // docker keeps its CLI plugins (Compose) through `DOCKER_CONFIG`. HOME, state and caches stay the sandbox's.
    let project = Project::new();
    project.env("PATH", &format!("{}:{}", project.sandbox_bin().display(), paths::machine_path()));
    // The case projects' installs are kept in the shared cache across runs, and their venvs link to the Python uv
    // installed: that Python is kept beside them, not in this sandbox's data directory, which is removed with it.
    project.env("UV_PYTHON_INSTALL_DIR", &crate::uv::python_dir().display().to_string());
    if let Some(docker) = paths::machine_docker_config() {
        project.env("DOCKER_CONFIG", &docker.display().to_string());
    }
    let run = project.forge(["pack", "test", "--json"]);
    let mut stderr = run.stderr.clone();
    let lines = parse_json_lines(&run.stdout).unwrap_or_else(|e| {
        stderr = format!("`claude-forge pack test --json` printed something else than JSON ({e})\n{stderr}");
        Vec::new()
    });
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
