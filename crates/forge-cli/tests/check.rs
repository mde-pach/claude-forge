//! `forge check` end to end, in temporary git repositories: the packs' check examples (each in
//! a repository of its own, as a turn that started at its `head`), forge_do through a fake tool,
//! and what the agent reads.
//!
//! Project tools are left out of PATH, so a check whose tool is missing is skipped, and a skip is
//! read from the run's notes (structured), never from its text.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// The forge under test (`FORGE_TEST_EXE` overrides it: a copy, when the target dir is shared).
fn exe() -> String {
    std::env::var("FORGE_TEST_EXE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_forge").to_string())
}
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

fn git(dir: &Path, args: &[&str]) {
    let st = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=forge",
            "-c",
            "user.email=forge@localhost",
            "-c",
            "maintenance.auto=false",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(
        st.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&st.stderr)
    );
}

fn write(dir: &Path, files: &BTreeMap<String, String>) {
    for (p, t) in files {
        let f = dir.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, t).unwrap();
    }
}

/// A repository holding `head` (committed) and a turn snapshot of that head, outside it.
struct Repo {
    dir: tempfile::TempDir,
    snap: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Repo {
    fn new(head: &BTreeMap<String, String>) -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let snap = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]);
        let mut head = head.clone();
        head.entry(".gitignore".into())
            .or_insert_with(|| "node_modules/\n.venv/\n".into());
        write(dir.path(), &head);
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-qm", "head", "--allow-empty"]);
        let rev = Command::new("git")
            .current_dir(dir.path())
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        std::fs::write(snap.path().join("head"), &rev.stdout).unwrap();
        std::fs::write(snap.path().join("dirty"), "").unwrap();
        Repo { dir, snap, home }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// `--changed` checks what the commit holds: everything is staged first, as the person
    /// does before committing (the unstaged cases stage by hand, with [`Repo::check_staged`]).
    fn check(&self, mode: &[&str], rules: &[&str], path: &str) -> (i32, Value) {
        if mode.contains(&"--changed") {
            git(self.path(), &["add", "-A"]);
        }
        self.check_staged(mode, rules, path)
    }

    /// `forge check` with the index as it is.
    fn check_staged(&self, mode: &[&str], rules: &[&str], path: &str) -> (i32, Value) {
        let mut args: Vec<String> = vec!["check".into(), "--json".into()];
        args.extend(mode.iter().map(|s| s.to_string()));
        if !rules.is_empty() {
            args.push(format!("--rules={}", rules.join(",")));
        }
        let out = Command::new(exe())
            .current_dir(self.path())
            .args(&args)
            .env("PATH", path)
            .env("FORGE_HOME", self.home.path())
            .env("FORGE_NO_DOWNLOAD", "1")
            .env_remove("VIRTUAL_ENV")
            .env_remove("CLAUDECODE")
            .env_remove("DATABASE_URL")
            .output()
            .expect("forge check");
        let code = out.status.code().unwrap_or(-1);
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "{e}: {}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        });
        (code, v)
    }

    fn turn(&self, rules: &[&str]) -> (i32, Value) {
        let snap = self.snap.path().display().to_string();
        self.check(&["--turn", &snap], rules, PATH)
    }
}

fn findings_of<'a>(v: &'a Value, rule: &str) -> Vec<&'a Value> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["rule"] == rule)
        .collect()
}

fn notes_of<'a>(v: &'a Value, rule: &str) -> Vec<&'a Value> {
    v["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["rule"] == rule)
        .collect()
}

fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// A forbid rule counts every match in a changed file, the ones already there included.
#[test]
fn forbid_in_changed_files() {
    let swallow = "import asyncio\n\n\nasync def a(q):\n    try:\n        await q.get()\n    except asyncio.CancelledError:\n        pass\n";
    let r = Repo::new(&files(&[("app.py", swallow)]));
    let twice = format!(
        "{swallow}\n\n{}",
        swallow
            .replace("def a", "def b")
            .replacen("import asyncio\n\n\n", "", 1)
    );
    write(r.path(), &files(&[("app.py", &twice)]));
    let id = "python/no-swallowed-cancel";
    for scope in ["--changed", "--all"] {
        let (code, v) = r.check(&[scope], &[id], PATH);
        assert_eq!(code, 1, "{v}");
        let f = findings_of(&v, id);
        let texts: Vec<&str> = f
            .iter()
            .map(|x| x["agent_text"].as_str().unwrap())
            .collect();
        assert_eq!(texts.len(), 2, "{scope}: {v}");
        assert!(
            texts[0].starts_with("app.py:7 An except handler"),
            "{texts:?}"
        );
        assert!(
            texts[1].starts_with("app.py:14 An except handler"),
            "{texts:?}"
        );
    }
}

#[test]
fn deleted_tests_and_counts() {
    let r = Repo::new(&files(&[
        ("tests/test_a.py", "def test_a():\n    assert True\n"),
        ("a.py", "x = 1\n"),
    ]));
    std::fs::remove_file(r.path().join("tests/test_a.py")).unwrap();
    let (code, v) = r.turn(&["python/no-eval"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(findings_of(&v, "forge/deleted-test").len(), 1, "{v}");
}

#[test]
fn forge_do_drives_a_fake_tool_and_notes_what_it_cannot() {
    // a project ruff that says its version and reports one finding per file
    let ruff = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.6.9'; exit 0 ;; esac\nfor a; do case $a in *.py) echo \"$a:1:1: F401 \\`os\\` imported but unused\"; st=1 ;; esac; done\nexit ${st:-0}\n";
    let r = Repo::new(&files(&[
        ("a.py", "x = 1\n"),
        ("ruff.toml", "line-length = 100\n"),
    ]));
    write(
        r.path(),
        &files(&[(".venv/bin/ruff", ruff), ("a.py", "import os\n")]),
    );
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/ruff"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let (code, v) = r.turn(&["python/lint"]);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, "python/lint");
    assert!(!f.is_empty(), "{v}");
    assert!(
        f[0]["agent_text"].as_str().unwrap().starts_with("a.py:1 "),
        "{v}"
    );
    // a version no range covers: not enforced, a note, and the check passes
    let old = ruff.replace("0.6.9", "0.0.1");
    write(r.path(), &files(&[(".venv/bin/ruff", &old)]));
    let (code, v) = r.turn(&["python/lint"]);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, "python/lint").is_empty());
    let notes = notes_of(&v, "python/lint");
    assert!(notes.iter().any(|n| n["kind"] == "not-enforced"), "{v}");
}

/// Forge's pinned ty runs with the levels the active `tool: ty` rules need (`--error <rule>`)
/// where the project leaves ty to its defaults; a project's own ty config is left to decide.
#[test]
fn ty_runs_at_the_active_rules_levels_unless_the_project_configures_it() {
    // a ty that reports redundant-cast as a warning unless told it is an error
    let ty = "#!/bin/sh\ncase \"$1\" in --version) echo 'ty 0.0.86'; exit 0 ;; esac\ngrep -q 'cast(' a.py || exit 0\ncase \" $* \" in *' --error redundant-cast '*) echo 'a.py:1:5: error[redundant-cast] Value is already of type `int`'; exit 1 ;; esac\necho 'a.py:1:5: warning[redundant-cast] Value is already of type `int`'; exit 0\n";
    let r = Repo::new(&files(&[("a.py", "x = 1\n")]));
    let bin = tempfile::tempdir().unwrap();
    write(bin.path(), &files(&[("ty", ty)]));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        bin.path().join("ty"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let path = format!("{}:{PATH}", bin.path().display());
    let snap = r.snap.path().display().to_string();
    write(r.path(), &files(&[("a.py", "x = cast(int, 1)\n")]));
    let rules = ["python/typecheck", "python/no-useless-cast"];
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, "python/typecheck")[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("error[redundant-cast]"),
        "{v}"
    );
    // [tool.ty]: the project's config decides (a warning there passes)
    write(
        r.path(),
        &files(&[(
            "pyproject.toml",
            "[project]\nname = \"x\"\n\n[tool.ty.rules]\n",
        )]),
    );
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 0, "{v}");
}

/// Where the project does not configure ruff, `forge_do ruff` runs Forge's ruff with Forge's
/// config (ruff's classic rules and the active `tool: ruff` rules' snippets, as `--config`
/// overrides); where it does, the project's ruff and config decide.
#[test]
fn ruff_selects_the_active_rules_codes_unless_the_project_configures_it() {
    // Forge's ruff (found on PATH, downloads being off) reports S307 for eval( only when the
    // command line selects it; the project's own reports nothing
    let ruff = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\ncase \" $* \" in *'\"S307\"'*) grep -q 'eval(' a.py && { echo 'a.py:1:5: S307 Use of possibly insecure function'; exit 1; } ;; esac\nexit 0\n";
    let quiet = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\nexit 0\n";
    let r = Repo::new(&files(&[("a.py", "x = 1\n")]));
    let bin = tempfile::tempdir().unwrap();
    write(bin.path(), &files(&[("ruff", ruff)]));
    write(r.path(), &files(&[(".venv/bin/ruff", quiet)]));
    use std::os::unix::fs::PermissionsExt;
    for f in [bin.path().join("ruff"), r.path().join(".venv/bin/ruff")] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{PATH}", bin.path().display());
    let snap = r.snap.path().display().to_string();
    write(r.path(), &files(&[("a.py", "x = eval('1')\n")]));
    let rules = ["python/lint", "python/no-eval"];
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, "python/lint")[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("S307"),
        "{v}"
    );
    // [tool.ruff]: the project's config decides (it selects nothing more here)
    write(
        r.path(),
        &files(&[(
            "pyproject.toml",
            "[project]\nname = \"x\"\n\n[tool.ruff]\nline-length = 100\n",
        )]),
    );
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 0, "{v}");
}

/// A nested .gitignore holds only for its directory and below: changing one asks again only the
/// templates there (`depends_on`), never a template elsewhere whose .env it cannot ignore.
#[test]
fn a_nested_gitignore_asks_only_its_own_directory() {
    let r = Repo::new(&files(&[
        (".env.example", "X=\n"),
        ("api/.env.example", "Y=\n"),
    ]));
    std::fs::remove_file(r.path().join(".gitignore")).unwrap();
    git(r.path(), &["commit", "-qam", "no ignore"]);
    write(r.path(), &files(&[("web/.gitignore", "dist/\n")]));
    let (code, v) = r.check(&["--changed"], &["secrets/env-not-committed"], PATH);
    assert_eq!(code, 0, "{v}");
    write(r.path(), &files(&[("api/.gitignore", "dist/\n")]));
    let (code, v) = r.check(&["--changed"], &["secrets/env-not-committed"], PATH);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, "secrets/env-not-committed");
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["path"], "api/.env", "{v}");
}

/// In a commit and in CI (`--changed`, `--since`) Forge writes nothing: a formatter's `changed_run`
/// that rewrote a file has it put back, and the file is a finding naming the command to run. In
/// the agent's turn the formatter's rewrite stays and passes.
#[test]
fn a_commit_writes_nothing_and_names_the_formatter_command() {
    // the project's ruff: `format <files>` rewrites each file, as ruff does
    let ruff = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\ncase \"$*\" in *--stdin-filename*) cat; exit 0 ;; esac\ncase \"$1\" in format) shift; for f; do printf 'x = 2\\n' > \"$f\"; done ;; esac\nexit 0\n";
    let r = Repo::new(&files(&[
        ("a.py", "x = 1\n"),
        ("ruff.toml", "line-length = 100\n"),
    ]));
    write(
        r.path(),
        &files(&[(".venv/bin/ruff", ruff), ("a.py", "x=2\n")]),
    );
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/ruff"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let (code, v) = r.check(&["--changed"], &["python/format"], PATH);
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("a.py")).unwrap(),
        "x=2\n"
    );
    let f = findings_of(&v, "python/format");
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["path"], "a.py", "{v}");
    assert!(
        f[0]["message"]
            .as_str()
            .unwrap()
            .contains("run `.venv/bin/ruff format a.py`, then add it and commit again"),
        "{v}"
    );
    // a formatted file passes, and stays as it is
    write(r.path(), &files(&[("a.py", "x = 2\n")]));
    let (code, v) = r.check(&["--changed"], &["python/format"], PATH);
    assert_eq!(code, 0, "{v}");
    // the agent's turn keeps the formatter's rewrite
    write(r.path(), &files(&[("a.py", "x=2\n")]));
    let (code, v) = r.turn(&["python/format"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("a.py")).unwrap(),
        "x = 2\n"
    );
}

/// A check run in a workspace package's directory names its command from there:
/// `(cd <dir> && …)`.
#[test]
fn a_package_formatter_command_runs_from_its_directory() {
    // the package's Biome: `check … <files>` rewrites each file
    let biome = "#!/bin/sh\ncase \"$1\" in --version) echo 'Version: 2.6.3'; exit 0 ;; esac\ncase \"$*\" in *--stdin-file-path*) cat; exit 0 ;; esac\ncase \"$1\" in check) shift; for f; do case \"$f\" in -*) ;; *) printf 'export const x = 1;\\n' > \"$f\" ;; esac; done ;; esac\nexit 0\n";
    let r = Repo::new(&files(&[
        ("package.json", "{\"name\": \"mono\", \"private\": true}\n"),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
        (
            "packages/core/package.json",
            "{\"name\": \"core\", \"devDependencies\": {\"@biomejs/biome\": \"2.6.3\"}}\n",
        ),
        ("packages/core/biome.json", "{}\n"),
        ("packages/core/tsconfig.json", "{}\n"),
        ("packages/core/src/index.ts", "export const x = 1;\n"),
    ]));
    write(
        r.path(),
        &files(&[
            ("packages/core/node_modules/.bin/biome", biome),
            ("packages/core/src/index.ts", "export const x=1\n"),
        ]),
    );
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join("packages/core/node_modules/.bin/biome"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    // every rule: the plan says where each check runs
    let (code, v) = r.check(&["--changed"], &[], PATH);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, "typescript/format-lint");
    assert_eq!(f[0]["path"], "packages/core/src/index.ts", "{v}");
    let m = f[0]["message"].as_str().unwrap();
    assert!(
        m.contains("run `(cd packages/core && node_modules/.bin/biome check --colors=off --write --no-errors-on-unmatched src/index.ts)`"),
        "{v}"
    );
}

/// The whole project's audit (`forge check --all`): every step runs whatever failed before it,
/// no check's findings are capped, binary files are not read, and the report counts the
/// findings per rule, says a shared message once, and names the rules that only judge a change.
#[test]
fn the_audit_reports_everything() {
    // the project's ruff: every one of 20 files is unformatted
    let ruff = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\ncase \"$1\" in format) for f in f*.py; do echo \"$f:1:1: unformatted: File would be reformatted\"; done; exit 1 ;; esac\nexit 0\n";
    let mut head = vec![
        ("ruff.toml".to_string(), "line-length = 100\n".to_string()),
        // a conflict marker: the forbid step fails first
        ("notes.txt".to_string(), "<<<<<<< HEAD\n".to_string()),
    ];
    for i in 0..20 {
        head.push((format!("f{i}.py"), "x=1\n".to_string()));
    }
    let head: BTreeMap<String, String> = head.into_iter().collect();
    let r = Repo::new(&head);
    write(r.path(), &files(&[(".venv/bin/ruff", ruff)]));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/ruff"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    // a binary file with the marker's bytes is not read
    std::fs::write(r.path().join("blob.bin"), b"\0\n<<<<<<< HEAD\n").unwrap();
    let rules = [
        "git/no-conflict-markers",
        "python/format",
        "python/config-ratchet",
    ];
    let (code, v) = r.check(&["--all"], &rules, PATH);
    assert_eq!(code, 1, "{v}");
    let markers = findings_of(&v, "git/no-conflict-markers");
    assert_eq!(markers.len(), 1, "{v}");
    assert_eq!(markers[0]["path"], "notes.txt", "{v}");
    assert_eq!(
        findings_of(&v, "python/format").len(),
        20,
        "not capped: {v}"
    );
    assert!(
        notes_of(&v, "python/config-ratchet")
            .iter()
            .any(|n| n["kind"] == "not-applicable"),
        "{v}"
    );
    // the report a person reads
    let out = Command::new(exe())
        .current_dir(r.path())
        .args(["check", "--all", &format!("--rules={}", rules.join(","))])
        .env("PATH", PATH)
        .env("FORGE_HOME", r.home.path())
        .env("FORGE_NO_DOWNLOAD", "1")
        .env_remove("VIRTUAL_ENV")
        .env_remove("CLAUDECODE")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.starts_with("Audit: 21 errors, 0 advice, from 2 rules, in 21 files."),
        "{text}"
    );
    assert!(text.contains("Checked: 2 rules ran, 0 passed\n"), "{text}");
    assert!(
        text.contains(
            "Not applicable without a change (they hold what a change does): python/config-ratchet"
        ),
        "{text}"
    );
    assert!(
        text.contains("  python/format            20 errors in 20 files"),
        "{text}"
    );
    assert_eq!(
        text.matches("File would be reformatted").count(),
        1,
        "said once: {text}"
    );
    assert!(text.contains("    - f7.py:1"), "{text}");
}

/// The commit check reads what the commit holds (§10.1): a staged file as staged, whatever the
/// working tree has since; the edits not staged are put back as they were; a file not added is
/// not checked. An interrupted check's saved edits stop the next one until they are put back.
#[test]
fn the_commit_check_reads_what_is_staged() {
    // the project's ruff: `format <files>` rewrites each file, as ruff does
    let ruff = "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\ncase \"$*\" in *--stdin-filename*) cat; exit 0 ;; esac\ncase \"$1\" in format) shift; for f; do printf 'x = 2\\n' > \"$f\"; done ;; esac\nexit 0\n";
    let r = Repo::new(&files(&[
        ("a.py", "x = 1\n"),
        ("ruff.toml", "line-length = 100\n"),
        (".gitignore", ".venv/\n"),
    ]));
    write(r.path(), &files(&[(".venv/bin/ruff", ruff)]));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/ruff"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let read = |p: &str| std::fs::read_to_string(r.path().join(p)).unwrap();
    let patch = r.path().join(".git/forge-unstaged.patch");

    // staged unformatted, fixed in the tree since: the commit would hold the unformatted copy
    write(r.path(), &files(&[("a.py", "x=2\n")]));
    git(r.path(), &["add", "a.py"]);
    write(r.path(), &files(&[("a.py", "x = 2\n# more\n")]));
    let (code, v) = r.check_staged(&["--changed"], &["python/format"], PATH);
    assert_eq!(code, 1, "{v}");
    assert_eq!(findings_of(&v, "python/format")[0]["path"], "a.py", "{v}");
    assert_eq!(read("a.py"), "x = 2\n# more\n", "the unstaged edit is back");
    assert!(!patch.exists());

    // staged formatted, unformatted in the tree since: the commit is fine
    write(r.path(), &files(&[("a.py", "x = 2\n")]));
    git(r.path(), &["add", "a.py"]);
    write(r.path(), &files(&[("a.py", "x=3\n")]));
    let (code, v) = r.check_staged(&["--changed"], &["python/format"], PATH);
    assert_eq!(code, 0, "{v}");
    assert_eq!(read("a.py"), "x=3\n");

    // a file not added is not in the commit
    write(r.path(), &files(&[("a.py", "x = 2\n"), ("b.py", "y=1\n")]));
    let (code, v) = r.check_staged(&["--changed"], &["python/format"], PATH);
    assert_eq!(code, 0, "{v}");
    assert_eq!(read("b.py"), "y=1\n");

    // an earlier check's saved edits: refused until they are put back
    std::fs::write(&patch, "").unwrap();
    let out = Command::new(exe())
        .current_dir(r.path())
        .args(["check", "--changed"])
        .env("PATH", PATH)
        .env("FORGE_HOME", r.home.path())
        .env("FORGE_NO_DOWNLOAD", "1")
        .env_remove("CLAUDECODE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("git apply .git/forge-unstaged.patch"), "{err}");
    std::fs::remove_file(&patch).unwrap();

    // Ctrl-C during a slow check: its tools stop at once, and a file edited during the check
    // (over the edits put aside) is not overwritten: the edits stay in the patch
    let slow =
        "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\nsleep 30\n";
    write(r.path(), &files(&[(".venv/bin/ruff", slow)]));
    write(r.path(), &files(&[("a.py", "x=4\n")]));
    git(r.path(), &["add", "a.py"]);
    write(r.path(), &files(&[("a.py", "x = 4\n# unstaged\n")]));
    let started = std::time::Instant::now();
    let child = Command::new(exe())
        .current_dir(r.path())
        .args(["check", "--changed", "--rules=python/format"])
        .env("PATH", PATH)
        .env("FORGE_HOME", r.home.path())
        .env("FORGE_NO_DOWNLOAD", "1")
        .env_remove("VIRTUAL_ENV")
        .env_remove("CLAUDECODE")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !patch.exists() && started.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(read("a.py"), "x=4\n", "the index copy, for the check");
    write(
        r.path(),
        &files(&[("a.py", "x = 4  # saved during the check\n")]),
    );
    let killed = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let out = child.wait_with_output().unwrap();
    assert!(
        started.elapsed().as_secs() < 15,
        "the tool was stopped, not waited out"
    );
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("interrupted"), "{err}");
    assert!(err.contains("git apply .git/forge-unstaged.patch"), "{err}");
    assert_eq!(read("a.py"), "x = 4  # saved during the check\n");
    assert!(
        std::fs::read_to_string(&patch)
            .unwrap()
            .contains("+# unstaged")
    );

    // Ctrl-C with nothing changed meanwhile: the edits are back
    std::fs::remove_file(&patch).unwrap();
    write(r.path(), &files(&[("a.py", "x = 4\n# unstaged\n")]));
    let started = std::time::Instant::now();
    let child = Command::new(exe())
        .current_dir(r.path())
        .args(["check", "--changed", "--rules=python/format"])
        .env("PATH", PATH)
        .env("FORGE_HOME", r.home.path())
        .env("FORGE_NO_DOWNLOAD", "1")
        .env_remove("VIRTUAL_ENV")
        .env_remove("CLAUDECODE")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !patch.exists() && started.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(started.elapsed().as_secs() < 15);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        read("a.py"),
        "x = 4\n# unstaged\n",
        "the unstaged edit is back"
    );
    assert!(!patch.exists());
}

/// Forge's own ruff (the project does not configure ruff) lints but never formats: the format
/// check does not run it. The project's ruff config turns formatting on.
#[test]
fn forges_own_ruff_does_not_format() {
    // any ruff here reports every file unformatted, and logs what it was asked
    let bin = tempfile::tempdir().unwrap();
    let log = bin.path().join("log");
    let ruff = format!(
        "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.17.1'; exit 0 ;; esac\necho \"$*\" >> '{}'\ncase \"$1\" in format) echo 'Would reformat: a.py'; exit 1 ;; esac\nexit 0\n",
        log.display()
    );
    let r = Repo::new(&files(&[("a.py", "x = 1\n")]));
    write(bin.path(), &files(&[("ruff", &ruff)]));
    write(r.path(), &files(&[(".venv/bin/ruff", &ruff)]));
    use std::os::unix::fs::PermissionsExt;
    for f in [bin.path().join("ruff"), r.path().join(".venv/bin/ruff")] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{PATH}", bin.path().display());
    let snap = r.snap.path().display().to_string();
    write(r.path(), &files(&[("a.py", "x=2\n")]));
    let rules = ["python/format", "python/lint"];
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 0, "{v}");
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(!asked.lines().any(|l| l.starts_with("format")), "{asked}");
    assert!(
        asked.lines().any(|l| l.starts_with("check")),
        "it lints: {asked}"
    );
    assert!(
        notes_of(&v, "python/format").iter().any(|n| n["text"]
            .as_str()
            .unwrap()
            .starts_with("not run (ruff format")),
        "{v}"
    );
    // the project's config: its ruff formats
    write(r.path(), &files(&[("ruff.toml", "line-length = 100\n")]));
    let (code, v) = r.check(&["--turn", &snap], &rules, &path);
    assert_eq!(code, 1, "{v}");
    assert!(!findings_of(&v, "python/format").is_empty(), "{v}");
}

/// uv's cooldown in a change: what the change broke is a finding; a setting the project already
/// lacked is not the agent's to fix (forge apply offers it), even when the change touches the
/// lock; the whole project (`--all`) reports it.
#[test]
fn the_uv_cooldown_blocks_only_what_the_change_broke() {
    let rule = ["python/uv/exclude-newer"];
    let bare = "[project]\nname = \"x\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n";
    let r = Repo::new(&files(&[("pyproject.toml", bare)]));
    write(r.path(), &files(&[("uv.lock", "version = 1\n")]));
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, rule[0]).is_empty(), "{v}");
    let (code, v) = r.check(&["--all"], &rule, PATH);
    assert_eq!(code, 1, "{v}");
    assert_eq!(findings_of(&v, rule[0]).len(), 2, "{v}");
    // a change that drops the cooldown the project had
    let good =
        format!("{bare}\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n");
    let r = Repo::new(&files(&[("pyproject.toml", &good)]));
    write(
        r.path(),
        &files(&[(
            "pyproject.toml",
            &format!("{bare}\n[tool.uv]\nrequired-version = \">=0.9.17\"\n"),
        )]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("exclude-newer is unset"),
        "{v}"
    );
}

/// A pyproject.toml the agent's turn creates gets uv's cooldown from Forge, as advice (the keys
/// are mechanical); a commit that creates one without it is still refused.
#[test]
fn the_uv_cooldown_is_added_to_a_created_pyproject() {
    let rule = ["python/uv/exclude-newer"];
    let bare = "[project]\nname = \"x\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n";
    let r = Repo::new(&files(&[("main.py", "print(1)\n")]));
    write(
        r.path(),
        &files(&[("pyproject.toml", bare), ("uv.lock", "version = 1\n")]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 4, "advice only: {v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["severity"], "advice", "{v}");
    assert_eq!(
        f[0]["message"], "pyproject.toml: added [tool.uv] exclude-newer and required-version.",
        "{v}"
    );
    assert_eq!(
        std::fs::read_to_string(r.path().join("pyproject.toml")).unwrap(),
        format!("{bare}\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n")
    );
    // at commit, nothing is written: the missing settings are findings
    let r = Repo::new(&files(&[("main.py", "print(1)\n")]));
    write(
        r.path(),
        &files(&[("pyproject.toml", bare), ("uv.lock", "version = 1\n")]),
    );
    git(r.path(), &["add", "-A"]);
    let (code, v) = r.check(&["--changed"], &rule, PATH);
    assert_eq!(code, 1, "{v}");
    assert_eq!(findings_of(&v, rule[0]).len(), 2, "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("pyproject.toml")).unwrap(),
        bare
    );
}

/// python/pip/pinned-requirements follows the file's own convention: an unpinned entry added to
/// a file that pins every entry (or to a new file) is a finding; a file that writes ranges keeps
/// writing them.
#[test]
fn requirements_keep_their_own_convention() {
    let rule = ["python/pip/pinned-requirements"];
    let ranged = "django>=5.0\nrequests\n";
    let r = Repo::new(&files(&[("requirements.txt", ranged)]));
    write(
        r.path(),
        &files(&[("requirements.txt", &format!("{ranged}httpx>=0.27\n"))]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, rule[0]).is_empty(), "{v}");
    let pinned = "django==5.1.4\nrequests==2.32.5\n";
    let r = Repo::new(&files(&[("requirements.txt", pinned)]));
    write(
        r.path(),
        &files(&[("requirements.txt", &format!("{pinned}httpx>=0.27\n"))]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["path"], "requirements.txt", "{v}");
    assert_eq!(f[0]["line"], 3, "{v}");
    assert_eq!(
        f[0]["message"],
        "`httpx>=0.27` has no exact version: pin it (`httpx==<version>`), as the file's other entries are.",
        "{v}"
    );
    // the whole project has no change to hold to a convention
    let (code, v) = r.check(&["--all"], &rule, PATH);
    assert_eq!(code, 0, "{v}");
}

/// uv.lock is kept in sync rather than reported: a stale lock is relocked (advice in the turn; at
/// commit, a refusal to commit again with it; in CI, a finding and nothing written); a lock the
/// project never had is not the change's; a pyproject.toml that does not resolve is a finding.
#[test]
fn the_uv_lock_is_kept_in_sync() {
    let uv = "#!/bin/sh\ncase \"$1\" in --version) echo 'uv 0.13.1'; exit 0 ;; esac\nif [ \"$1 $2\" = 'lock --check' ]; then grep -q synced uv.lock 2>/dev/null && exit 0; echo 'error: The lockfile at `uv.lock` needs to be updated' >&2; exit 1; fi\nif [ \"$1\" = lock ]; then [ -f FAIL ] && { echo 'error: No solution found when resolving dependencies' >&2; exit 1; }; echo synced > uv.lock; exit 0; fi\nexit 0\n";
    let bin = tempfile::tempdir().unwrap();
    write(bin.path(), &files(&[("uv", uv)]));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        bin.path().join("uv"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let path = format!("{}:{PATH}", bin.path().display());
    let rule = ["python/uv/lock-sync"];
    let py = "[project]\nname = \"x\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n";
    let edited = py.replace("[]", "[\"httpx\"]");
    // no lock, before or after: setup, not the change's
    let r = Repo::new(&files(&[("pyproject.toml", py)]));
    write(r.path(), &files(&[("pyproject.toml", &edited)]));
    let snap = r.snap.path().display().to_string();
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, rule[0]).is_empty(), "{v}");
    assert!(!r.path().join("uv.lock").exists());
    // CI: the missing lock is reported
    let (code, v) = r.check(&["--all"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    // a stale lock in the turn: relocked, advice
    let r = Repo::new(&files(&[("pyproject.toml", py), ("uv.lock", "synced\n")]));
    write(
        r.path(),
        &files(&[("pyproject.toml", &edited), ("uv.lock", "old\n")]),
    );
    let snap = r.snap.path().display().to_string();
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 4, "advice only: {v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["severity"], "advice", "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("uv.lock")).unwrap(),
        "synced\n"
    );
    // at commit: relocked, and the commit is refused once
    write(r.path(), &files(&[("uv.lock", "old\n")]));
    let (code, v) = r.check(&["--changed"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("Add it and commit again"),
        "{v}"
    );
    // CI never writes
    write(r.path(), &files(&[("uv.lock", "old\n")]));
    let (code, v) = r.check(&["--all"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("uv.lock")).unwrap(),
        "old\n"
    );
    // a pyproject.toml that does not resolve
    write(r.path(), &files(&[("FAIL", "")]));
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("No solution found"),
        "{v}"
    );
}

/// A fake tool on PATH: `script` as `<dir>/<name>`; the PATH that finds it first.
fn fake_tool(bin: &Path, name: &str, script: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    write(bin, &files(&[(name, script)]));
    std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{PATH}", bin.display())
}

/// The JavaScript locks are kept in sync as uv's: a stale pnpm-lock.yaml is relocked with the
/// adapter's `lock` operation (advice in the turn; at commit, a refusal to commit again with it;
/// in CI, a finding and nothing written); a lock the project never had is not the change's; a
/// package.json that does not resolve is a finding; a failing lint check (the new-dependency
/// checks run there) stops the run before the relock; a release that cannot check the lock
/// without installing is a note.
#[test]
fn the_js_lock_is_kept_in_sync() {
    let pnpm = "#!/bin/sh\ncase \"$1\" in --version) echo '10.2.0'; exit 0 ;; esac\nif [ \"$1 $2\" = 'install --frozen-lockfile' ]; then grep -q synced pnpm-lock.yaml 2>/dev/null && exit 0; echo 'ERR_PNPM_OUTDATED_LOCKFILE' >&2; exit 1; fi\nif [ \"$1 $2 $3\" = 'install --lockfile-only --ignore-scripts' ]; then [ -f FAIL ] && { echo 'ERR_PNPM_FETCH_404 GET https://registry.npmjs.org/nope: Not Found - 404' >&2; exit 1; }; echo synced > pnpm-lock.yaml; exit 0; fi\nexit 9\n";
    let bin = tempfile::tempdir().unwrap();
    let path = fake_tool(bin.path(), "pnpm", pnpm);
    let rule = ["typescript/pnpm/lock-sync"];
    let pkg = "{\"name\": \"shop\", \"private\": true}\n";
    let edited =
        "{\"name\": \"shop\", \"private\": true, \"dependencies\": {\"zod\": \"4.1.12\"}}\n";
    // no lock, before or after: setup, not the change's
    let r = Repo::new(&files(&[
        ("package.json", pkg),
        ("pnpm-workspace.yaml", "packages: []\n"),
    ]));
    write(r.path(), &files(&[("package.json", edited)]));
    let snap = r.snap.path().display().to_string();
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 0, "{v}");
    assert!(!r.path().join("pnpm-lock.yaml").exists());
    // CI: the missing lock is reported
    let (code, v) = r.check(&["--all"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("pnpm-lock.yaml is missing: create it with `pnpm install --lockfile-only`"),
        "{v}"
    );
    // a stale lock in the turn: relocked, advice
    let r = Repo::new(&files(&[
        ("package.json", pkg),
        ("pnpm-lock.yaml", "synced\n"),
    ]));
    write(
        r.path(),
        &files(&[("package.json", edited), ("pnpm-lock.yaml", "old\n")]),
    );
    let snap = r.snap.path().display().to_string();
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 4, "advice only: {v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert_eq!(f[0]["severity"], "advice", "{v}");
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("pnpm-lock.yaml was updated to match package.json."),
        "{v}"
    );
    assert_eq!(
        std::fs::read_to_string(r.path().join("pnpm-lock.yaml")).unwrap(),
        "synced\n"
    );
    // a failing lint check stops the run before the relock (codegen)
    write(
        r.path(),
        &files(&[
            ("pnpm-lock.yaml", "old\n"),
            ("pnpm-workspace.yaml", "packages: []\n"),
        ]),
    );
    let (code, v) = r.check(
        &["--turn", &snap],
        &[rule[0], "typescript/pnpm/release-age"],
        &path,
    );
    assert_eq!(code, 1, "{v}");
    assert!(findings_of(&v, rule[0]).is_empty(), "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("pnpm-lock.yaml")).unwrap(),
        "old\n"
    );
    std::fs::remove_file(r.path().join("pnpm-workspace.yaml")).unwrap();
    // at commit: relocked, and the commit is refused once
    let (code, v) = r.check(&["--changed"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("Add it and commit again"),
        "{v}"
    );
    // CI never writes
    write(r.path(), &files(&[("pnpm-lock.yaml", "old\n")]));
    let (code, v) = r.check(&["--all"], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert_eq!(
        std::fs::read_to_string(r.path().join("pnpm-lock.yaml")).unwrap(),
        "old\n"
    );
    // a package.json that does not resolve
    write(r.path(), &files(&[("FAIL", "")]));
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("package.json does not resolve, so pnpm-lock.yaml cannot be updated: ERR_PNPM_FETCH_404"),
        "{v}"
    );
    // a Bun that cannot check its lock without installing: a note, and nothing runs
    let bun = "#!/bin/sh\ncase \"$1\" in --version) echo '1.1.42'; exit 0 ;; esac\ntouch INSTALLED\nexit 0\n";
    let bin = tempfile::tempdir().unwrap();
    let path = fake_tool(bin.path(), "bun", bun);
    let rule = ["typescript/bun/lock-sync"];
    let r = Repo::new(&files(&[("package.json", pkg), ("bun.lock", "{}\n")]));
    write(r.path(), &files(&[("package.json", edited)]));
    let snap = r.snap.path().display().to_string();
    let (code, v) = r.check(&["--turn", &snap], &rule, &path);
    assert_eq!(code, 0, "{v}");
    assert!(!r.path().join("INSTALLED").exists());
    assert!(
        notes_of(&v, rule[0])
            .iter()
            .any(|n| n["text"].as_str().unwrap().contains("cannot lock-check")),
        "{v}"
    );
}

/// The JavaScript cooldowns hold a change only to what it broke, as uv's: a setting the base
/// already lacked is the project's setup; a setting the change weakened, or a file it created
/// without it, is a finding; the whole project (`--all`) reports everything.
#[test]
fn the_js_cooldowns_block_only_what_the_change_broke() {
    let rule = ["typescript/npm/release-age"];
    let r = Repo::new(&files(&[("package.json", "{\"name\": \"shop\"}\n")]));
    write(
        r.path(),
        &files(&[(
            "package.json",
            "{\"name\": \"shop\", \"dependencies\": {\"zod\": \"4.1.12\"}}\n",
        )]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 0, "{v}");
    let (code, v) = r.check(&["--all"], &rule, PATH);
    assert_eq!(code, 1, "{v}");
    assert_eq!(findings_of(&v, rule[0]).len(), 2, "{v}");
    // a change that weakens the cooldown the project had
    let r = Repo::new(&files(&[
        (
            "package.json",
            "{\"name\": \"shop\", \"packageManager\": \"npm@11.12.0\"}\n",
        ),
        (".npmrc", "min-release-age=7\n"),
    ]));
    write(r.path(), &files(&[(".npmrc", "min-release-age=1\n")]));
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, rule[0]);
    assert_eq!(f.len(), 1, "{v}");
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains(".npmrc:1 min-release-age is 1"),
        "{v}"
    );
    // pnpm: a pnpm-workspace.yaml the change created without the setting
    let rule = ["typescript/pnpm/release-age"];
    let r = Repo::new(&files(&[("package.json", "{\"name\": \"shop\"}\n")]));
    write(
        r.path(),
        &files(&[("pnpm-workspace.yaml", "packages:\n  - apps/*\n")]),
    );
    let (code, v) = r.turn(&rule);
    assert_eq!(code, 1, "{v}");
    assert!(
        findings_of(&v, rule[0])[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains(
                "pnpm-workspace.yaml minimumReleaseAge is unset; set minimumReleaseAge: 4320"
            ),
        "{v}"
    );
}

/// The minimal PATH, then the directories holding `bun`, `uv` and `uvx` on the caller's PATH.
fn path_with_runners() -> String {
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(PATH).collect();
    for tool in ["bun", "node", "uv", "uvx"] {
        let found = std::env::var_os("PATH")
            .into_iter()
            .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
            .find(|d| d.join(tool).is_file());
        if let Some(d) = found.filter(|d| !dirs.contains(d)) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap().into_string().unwrap()
}

/// Every built-in rule example behaves as declared, through `forge test --builtin` (the guard,
/// the ast-grep and grep patterns, the check stages on fixtures): a `match` example is caught, a
/// `no_match` example passes. Examples whose tool or builtin is not available are skipped, as
/// the results' structure says. Bun, Node and uv, which CI installs for the pack examples'
/// checks, are kept from the caller's PATH: without them those examples never run.
#[test]
fn check_examples() {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(exe())
        .args(["test", "--builtin", "--json"])
        .current_dir(home.path())
        .env("PATH", path_with_runners())
        .env("FORGE_HOME", home.path())
        .env("FORGE_NO_DOWNLOAD", "1")
        .env_remove("VIRTUAL_ENV")
        .env_remove("CLAUDECODE")
        .env_remove("DATABASE_URL")
        .output()
        .expect("forge test");
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let (summary, results) = lines.split_last().expect("a summary");
    let mut fail = Vec::new();
    let mut leaks = Vec::new();
    let mut checks_passed = 0;
    for r in results {
        let label = format!("{} {} {} {}", r["rule"], r["target"], r["kind"], r["index"]);
        match r["verdict"].as_str() {
            Some("fail") => fail.push(format!("{label}: {}", r["why"])),
            Some("pass") if r["target"] == "check" => checks_passed += 1,
            Some("skip") => assert!(r["note"]["kind"].is_string(), "{r}"),
            _ => {}
        }
        for t in r["agent_texts"].as_array().into_iter().flatten() {
            let t = t.as_str().unwrap();
            if !forge_core::internals::find(t).is_empty() {
                leaks.push(format!("{label}: {t}"));
            }
        }
    }
    eprintln!("forge test --builtin: {summary}");
    assert!(fail.is_empty(), "{}", fail.join("\n"));
    assert_eq!(out.status.code(), Some(0), "{summary}");
    assert!(
        leaks.is_empty(),
        "agent text names internals:\n{}",
        leaks.join("\n")
    );
    assert!(summary["passed"].as_u64().unwrap() > 2000, "{summary}");
    assert!(
        checks_passed > 20,
        "only {checks_passed} check examples ran"
    );
}

/// §10.6: a failing test fails the check whatever its cause and whether it failed at the start
/// of the turn too: the agent reads the run's own output, nothing is interpreted.
#[test]
fn failing_tests_fail_whatever_their_cause() {
    let pytest = "#!/bin/sh\ncase \"$1\" in --version) echo 'pytest 8.3.0'; exit 0 ;; esac\necho 'E   OSError: connect ECONNREFUSED 127.0.0.1:5432'\necho 'FAILED tests/test_a.py::test_old - OSError'\nif grep -q BROKEN a.py; then echo 'FAILED tests/test_a.py::test_new - assert 1 == 2'; fi\nexit 1\n";
    let head = files(&[
        ("a.py", "x = 1\n"),
        ("tests/test_a.py", "def test_old():\n    pass\n"),
        (".venv/bin/pytest", pytest),
    ]);
    let r = Repo::new(&head);
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/pytest"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let id = "python/pytest/run";
    for (a, failing) in [
        ("x = 2\n", &["test_old"][..]),
        ("x = 2  # BROKEN\n", &["test_old", "test_new"][..]),
    ] {
        write(r.path(), &files(&[("a.py", a)]));
        let (code, v) = r.turn(&[id]);
        assert_eq!(code, 1, "{v}");
        let text: String = findings_of(&v, id)
            .iter()
            .map(|f| f["agent_text"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        for t in failing {
            assert!(text.contains(t), "{t}: {text}");
        }
        assert!(text.contains("ECONNREFUSED 127.0.0.1:5432"), "{text}");
        assert!(
            !text.contains("start of the turn") && !text.contains("Postgres"),
            "{text}"
        );
        assert!(v.get("unverified").is_none(), "{v}");
    }
}

/// §6.4 `forge_related` (the builtin data `related`): pytest runs the changed test files, the
/// tests named after the changed modules anywhere under tests/, and at Stop the test files
/// edited during the turn; not an `__init__.py`'s or a `conftest.py`'s.
#[test]
fn pytest_runs_the_related_tests() {
    let pytest = "#!/bin/sh\ncase \"$1\" in --version) echo 'pytest 8.3.0'; exit 0 ;; esac\necho \"FAILED ran: $*\"\nexit 1\n";
    let head = files(&[
        ("app/a.py", "x = 1\n"),
        ("app/__init__.py", ""),
        ("conftest.py", ""),
        ("tests/unit/test_a.py", "def test_a():\n    pass\n"),
        ("tests/test___init__.py", ""),
        ("tests/test_b.py", "def test_b():\n    pass\n"),
        ("tests/test_c.py", "def test_c():\n    pass\n"),
        ("tests/test_d.py", "def test_d():\n    pass\n"),
        (".venv/bin/pytest", pytest),
    ]);
    let r = Repo::new(&head);
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        r.path().join(".venv/bin/pytest"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    write(
        r.path(),
        &files(&[
            ("app/a.py", "x = 2\n"),
            ("app/__init__.py", "X = 1\n"),
            ("conftest.py", "Y = 1\n"),
            ("tests/test_b.py", "def test_b():\n    assert 1\n"),
        ]),
    );
    // edited during the turn, then reverted
    std::fs::write(r.snap.path().join("touched"), "tests/test_c.py\n").unwrap();
    let id = "python/pytest/run";
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 1, "{v}");
    let text: String = findings_of(&v, id)
        .iter()
        .map(|f| f["agent_text"].as_str().unwrap().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let ran = text
        .lines()
        .find(|l| l.contains("ran:"))
        .unwrap_or_default();
    for f in ["tests/unit/test_a.py", "tests/test_b.py", "tests/test_c.py"] {
        assert!(ran.contains(f), "{f}: {text}");
    }
    for f in ["test___init__", "test_d.py", "conftest"] {
        assert!(!ran.contains(f), "{f}: {text}");
    }
}

/// Advice (§10.7) is given once per turn and never fails the run alone (exit 4).
#[test]
fn advice_once_per_turn() {
    let r = Repo::new(&files(&[("app/a.py", "def f():\n    return 1\n")]));
    write(
        r.path(),
        &files(&[("app/a.py", "def f():\n    return 2\n")]),
    );
    let id = "python/pytest/untested-change";
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 4, "{v}");
    let f = findings_of(&v, id);
    assert_eq!(f[0]["severity"], "advice", "{v}");
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .starts_with("Advice: You changed behaviour in app/a.py"),
        "{v}"
    );
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 0, "reported once: {v}");
}

impl Repo {
    /// Commits what is in the tree, on the current branch.
    fn commit(&self, msg: &str) {
        git(self.path(), &["add", "-A"]);
        git(self.path(), &["commit", "-qm", msg]);
    }

    /// A turn starting now: the snapshot's head is HEAD, nothing uncommitted.
    fn start_turn(&self) {
        let rev = Command::new("git")
            .current_dir(self.path())
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        std::fs::write(self.snap.path().join("head"), &rev.stdout).unwrap();
        std::fs::write(self.snap.path().join("dirty"), "").unwrap();
    }
}

/// `base: branch` (§6.2): a chart bumped once on the branch needs no second bump when the turn
/// changes it again; a chart the branch changes without a bump is still reported.
#[test]
fn a_chart_is_bumped_once_per_branch() {
    let id = "kubernetes/helm/version-bump";
    let chart = |v: &str| format!("apiVersion: v2\nname: web\nversion: {v}\n");
    let r = Repo::new(&files(&[
        ("ct.yaml", "target-branch: main\n"),
        ("charts/web/Chart.yaml", &chart("1.2.0")),
        ("charts/web/values.yaml", "replicas: 1\n"),
    ]));
    git(r.path(), &["checkout", "-qb", "feat"]);
    write(
        r.path(),
        &files(&[
            ("charts/web/Chart.yaml", &chart("1.2.1")),
            ("charts/web/values.yaml", "replicas: 2\n"),
        ]),
    );
    r.commit("bump web");
    r.start_turn();
    write(
        r.path(),
        &files(&[("charts/web/values.yaml", "replicas: 3\n")]),
    );
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, id).is_empty(), "{v}");
    // the commit-time check agrees
    let (code, v) = r.check(&["--changed"], &[id], PATH);
    assert_eq!(code, 0, "{v}");
    // on a branch that never bumped it, the turn's change is reported
    git(r.path(), &["reset", "-q", "--hard"]);
    git(r.path(), &["checkout", "-qb", "other", "main"]);
    r.start_turn();
    write(
        r.path(),
        &files(&[("charts/web/values.yaml", "replicas: 3\n")]),
    );
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, id);
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .contains("chart charts/web changed but its Chart.yaml version is still 1.2.0"),
        "{v}"
    );
}

/// `base: branch`: a migration this branch added and that is not merged yet may be edited; one
/// already on the default branch may not.
#[test]
fn a_migration_the_branch_added_may_be_edited() {
    let id = "sql/applied-migrations";
    let init = "supabase/migrations/20260101000000_init.sql";
    let paid = "supabase/migrations/20260102000000_paid.sql";
    let r = Repo::new(&files(&[
        ("supabase/config.toml", "project_id = \"shop\"\n"),
        (init, "CREATE TABLE orders (id bigint PRIMARY KEY);\n"),
    ]));
    git(r.path(), &["checkout", "-qb", "feat"]);
    write(
        r.path(),
        &files(&[(paid, "ALTER TABLE orders ADD COLUMN paid boolean;\n")]),
    );
    r.commit("add paid");
    r.start_turn();
    write(
        r.path(),
        &files(&[(
            paid,
            "ALTER TABLE orders ADD COLUMN paid boolean NOT NULL DEFAULT false;\n",
        )]),
    );
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 0, "{v}");
    assert!(findings_of(&v, id).is_empty(), "{v}");
    let (code, v) = r.check(&["--changed"], &[id], PATH);
    assert_eq!(code, 0, "{v}");
    // the default branch's migration, edited in the turn
    write(
        r.path(),
        &files(&[(
            init,
            "CREATE TABLE orders (id bigint PRIMARY KEY, total int);\n",
        )]),
    );
    let (code, v) = r.turn(&[id]);
    assert_eq!(code, 1, "{v}");
    let f = findings_of(&v, id);
    assert_eq!(f.len(), 1, "{v}");
    assert!(
        f[0]["agent_text"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{init} an existing migration was modified")),
        "{v}"
    );
    let (code, _) = r.check(&["--changed"], &[id], PATH);
    assert_eq!(code, 1);
}

/// §10.5: `accept:` holds for any rule's finding, by rule and file; a commit the check refuses
/// tells the person the entry to add (their output only: `--json` and the agent never get it).
#[test]
fn a_refused_commit_names_the_accept_entry() {
    let id = "python/no-swallowed-cancel";
    let r = Repo::new(&files(&[("app/a.py", "x = 1\n")]));
    let swallow = "import asyncio\n\n\nasync def a(q):\n    try:\n        await q.get()\n    except asyncio.CancelledError:\n        pass\n";
    write(r.path(), &files(&[("app/a.py", swallow)]));
    git(r.path(), &["add", "-A"]);
    let person = || {
        let out = Command::new(exe())
            .current_dir(r.path())
            .args(["check", "--changed", &format!("--rules={id}")])
            .env("PATH", PATH)
            .env("FORGE_HOME", r.home.path())
            .env("FORGE_NO_DOWNLOAD", "1")
            .env_remove("VIRTUAL_ENV")
            .env_remove("CLAUDECODE")
            .output()
            .expect("forge check");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let (code, text) = person();
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains(
            "accept:\n  - {rule: python/no-swallowed-cancel, file: \"app/a.py\", reason: \"<why>\"}"
        ),
        "{text}"
    );
    let (_, v) = r.check(&["--changed"], &[id], PATH);
    assert!(!v.to_string().contains("<why>"), "{v}");
    write(
        r.path(),
        &files(&[(
            "forge.yaml",
            "forge: \"0.6\"\naccept:\n  - {rule: python/no-swallowed-cancel, file: \"app/a.py\", reason: \"a shutdown path\"}\n",
        )]),
    );
    let (code, text) = person();
    assert_eq!(code, Some(0), "{text}");
}

/// Every example of a built-in rule with a type constraint, `no_match` ones included, through the
/// checker and the types engine (`forge test --builtin --engine`): a `match` example is reported,
/// a `no_match` one is not, and the engine decides each. Opt-in (`FORGE_TEST_ENGINE=1`): it
/// installs the examples' dependencies with Forge's Bun and uv, which needs the network once.
#[test]
fn engine_examples() {
    if std::env::var_os("FORGE_TEST_ENGINE").is_none() {
        eprintln!("skipped: set FORGE_TEST_ENGINE=1 to run the typed examples through the engine");
        return;
    }
    let home = std::env::var_os("FORGE_ENGINE_TEST_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("engine-examples")
        });
    std::fs::create_dir_all(&home).unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let out = Command::new(exe())
        .args(["test", "--builtin", "--engine", "--json"])
        .current_dir(cwd.path())
        .env("FORGE_HOME", &home)
        .env_remove("VIRTUAL_ENV")
        .env_remove("CLAUDECODE")
        .env_remove("DATABASE_URL")
        .output()
        .expect("forge test");
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let (summary, results) = lines.split_last().expect("a summary");
    let fail: Vec<String> = results
        .iter()
        .filter(|r| r["verdict"] == "fail" && r["target"] == "ast-grep")
        .map(|r| format!("{} {} {}: {}", r["rule"], r["kind"], r["index"], r["why"]))
        .collect();
    eprintln!("forge test --builtin --engine: {summary}");
    assert!(fail.is_empty(), "{}", fail.join("\n"));
}

/// File targets (§6.2): with `--all` there is no change, so pairs and immutable files assert
/// nothing, while forbidden files are every project file of their set; a forbidden file the
/// person accepted is dropped, and one a later target would place again is placed once.
#[test]
fn file_targets_with_all_and_accepted() {
    let r = Repo::new(&files(&[
        ("ct.yaml", "target-branch: main\n"),
        (
            "charts/web/Chart.yaml",
            "apiVersion: v2\nname: web\nversion: 1.2.0\n",
        ),
        ("alembic.ini", "[alembic]\nscript_location = alembic\n"),
        ("alembic/versions/0001_init.py", "revision = \"0001\"\n"),
        (".env", "A=1\n"),
        ("api/.env", "B=2\n"),
        ("venv/pyvenv.cfg", "home = /usr/bin\n"),
        ("venv/lib/node_modules/x.js", "1\n"),
    ]));
    let ids = [
        "kubernetes/helm/version-bump",
        "python/sqlalchemy/alembic/applied-migrations",
        "secrets/env-not-committed",
        "git/no-build-artifacts",
    ];
    let (code, v) = r.check(&["--all"], &ids, PATH);
    assert_eq!(code, 1, "{v}");
    assert!(findings_of(&v, ids[0]).is_empty(), "{v}");
    assert!(findings_of(&v, ids[1]).is_empty(), "{v}");
    let env: Vec<&str> = findings_of(&v, ids[2])
        .iter()
        .map(|f| f["path"].as_str().unwrap_or("-"))
        .collect();
    assert_eq!(env, [".env", "api/.env"], "{v}");
    // the virtualenv's marker and node_modules/ under it: one finding, the shallowest directory
    let out: Vec<&str> = findings_of(&v, ids[3])
        .iter()
        .map(|f| f["agent_text"].as_str().unwrap().split(' ').next().unwrap())
        .collect();
    assert_eq!(out, ["venv/"], "{v}");
    std::fs::write(
        r.path().join("forge.yaml"),
        "forge: \"0.6\"\naccept:\n  - {rule: secrets/env-not-committed, file: \"api/.env\", reason: a fixture}\n",
    )
    .unwrap();
    let (_, v) = r.check(&["--all"], &[ids[2]], PATH);
    let env: Vec<&str> = findings_of(&v, ids[2])
        .iter()
        .map(|f| f["path"].as_str().unwrap_or("-"))
        .collect();
    assert_eq!(env, [".env"], "{v}");
}
