//! §16.5 Reading findings: an operation whose adapter declares `findings` is read into findings
//! by `forge_do`, on a stand-in tool (a shell script) and local adapters (`.forge/adapters/`).
//! The built-in readers are proven by their rules' examples (`forge test --builtin`, and the
//! domain crates' pack example tests with stand-ins of the real tools).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use forge_check::builtins::CheckCtx;
use forge_check::readers::{Call, ReadEnv, forge_do, read};
use forge_check::scope::Roles;
use forge_check::tools::{ToolCmd, ToolResolver};
use forge_core::builtin::{BuiltinCtx, Scope};
use forge_core::{NoteKind, Report};

fn forge_home() {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        // SAFETY: set once, before any test of this file reads it, to the same value.
        unsafe { std::env::set_var("FORGE_HOME", d.path()) };
        d
    });
}

/// Every tool is the stand-in script.
struct Stand {
    bin: PathBuf,
}

impl ToolResolver for Stand {
    fn project(&self, _: &Path, _: &Path, _: &str) -> Option<ToolCmd> {
        Some(ToolCmd::exe(self.bin.clone()))
    }
    fn pinned(&self, _: &str, _: &str) -> Result<ToolCmd, String> {
        Ok(ToolCmd::exe(self.bin.clone()))
    }
}

struct Absent;

impl ToolResolver for Absent {
    fn pinned(&self, name: &str, _: &str) -> Result<ToolCmd, String> {
        Err(format!("{name} is not installed"))
    }
}

/// A repository with `files`, the adapter `acme` (its `ops` and `findings`), and the stand-in
/// tool, which says it is 1.0.0 and runs `body` (`$@` its arguments).
struct Repo {
    dir: tempfile::TempDir,
    stand: Stand,
}

impl Repo {
    fn new(ops: &str, findings: &str, body: &str, files: &[(&str, &str)]) -> Repo {
        forge_home();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |a: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .args(a)
                    .current_dir(root)
                    .output()
                    .unwrap()
                    .status
                    .success()
            )
        };
        git(&["init", "-q"]);
        for (p, t) in files {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        }
        git(&["add", "-A"]);
        let adapter = format!(
            "tool: \"acme\"\nverified: \"1.0.0\"\nusage: {{exit: [64], pattern: \"^usage: \"}}\nranges:\n  - from: \"1.0.0\"\n    source: \"acme 1.0.0\"\n    ops:\n{ops}findings:\n{findings}"
        );
        std::fs::create_dir_all(root.join(".forge/adapters")).unwrap();
        std::fs::write(root.join(".forge/adapters/acme.yaml"), adapter).unwrap();
        let bin = dir.path().join(".bin-acme");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\ncase \"$*\" in --version) echo 'acme 1.0.0'; exit 0 ;; esac\n{body}\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        Repo {
            dir,
            stand: Stand { bin },
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    /// A change of `changed` (the check's files), or `--all` when None.
    fn ctx(&self, changed: Option<&[&str]>) -> BuiltinCtx {
        BuiltinCtx {
            root: self.root().to_path_buf(),
            base: changed.map(|_| self.root().join(".base")),
            changed: changed
                .unwrap_or_default()
                .iter()
                .map(|s| s.to_string())
                .collect(),
            rule: "acme/rule".into(),
            scope: if changed.is_some() {
                Scope::Changed
            } else {
                Scope::All
            },
            accepted: vec![],
            notes_file: None,
        }
    }

    fn run(&self, changed: Option<&[&str]>, args: &[&str]) -> Report {
        self.run_with(changed, args, &CheckCtx::default())
    }

    fn run_with(&self, changed: Option<&[&str]>, args: &[&str], check: &CheckCtx) -> Report {
        let ctx = self.ctx(changed);
        let mut check = check.clone();
        if check.files.is_empty() {
            check.files = ctx.changed.clone();
        }
        let env = ReadEnv {
            ctx: &ctx,
            check: &check,
            tools: &self.stand,
        };
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        forge_do("acme", "lint", &args, &env).expect("acme lint has a reader")
    }
}

fn texts(r: &Report) -> Vec<String> {
    r.findings.iter().map(|f| f.agent_text()).collect()
}

const GCC: &str = "    read:\n      - pattern: '^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<code>[A-Z0-9]+) (?P<message>.*)$'\n        says: \"{code}: {message}\"\n";

/// The caller's arguments are files, or codes; the run's files come from the check; the
/// findings keep the codes asked, and a line without a code whatever they are.
#[test]
fn codes_and_files() {
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        &format!("  lint:\n    args: codes\n    files: scope\n    names: [\"*.py\"]\n{GCC}"),
        "for f in \"$@\"; do case $f in *.py) echo \"$f:1: E1 bad\"; echo \"$f:2: W2 meh\";; esac; done",
        &[("a.py", "x\n"), ("b.txt", "y\n")],
    );
    let rep = r.run(Some(&["a.py", "b.txt"]), &["E1"]);
    assert_eq!(texts(&rep), ["a.py:1 E1: bad"]);
    // no code asked: every finding
    let rep = r.run(Some(&["a.py"]), &[]);
    assert_eq!(texts(&rep), ["a.py:1 E1: bad", "a.py:2 W2: meh"]);
    // codes before `--`, files after
    let rep = r.run(None, &["W2", "--", "a.py"]);
    assert_eq!(texts(&rep), ["a.py:2 W2: meh"]);
    // no file of its own: nothing runs
    let rep = r.run(Some(&["b.txt"]), &[]);
    assert!(rep.findings.is_empty() && rep.notes.is_empty(), "{rep:?}");
}

/// Exit statuses: `ok` is read and may hold nothing; `found` with nothing read, and any other
/// status, is a note that it could not run, never a finding.
#[test]
fn exit_statuses_and_notes() {
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        &format!("  lint:\n    exit: {{ok: [0], found: [1]}}\n{GCC}"),
        "case \"$*\" in *bad*) echo \"oops: cannot read\" >&2; exit 1;; *odd*) exit 3;; *) echo \"a.py:1: E1 bad\"; exit 1;; esac",
        &[("a.py", "x\n"), ("bad.py", "x\n"), ("odd.py", "x\n")],
    );
    assert_eq!(texts(&r.run(None, &["a.py"])), ["a.py:1 E1: bad"]);
    for (f, why) in [("bad.py", "oops: cannot read"), ("odd.py", "")] {
        let rep = r.run(None, &[f]);
        assert!(rep.findings.is_empty(), "{rep:?}");
        assert_eq!(rep.notes.len(), 1, "{rep:?}");
        assert_eq!(rep.notes[0].kind, NoteKind::ForgeFailure);
        assert_eq!(rep.notes[0].text, format!("acme could not run ({why})"));
    }
    // a usage error is the adapters' note
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        &format!("  lint:\n    exit: {{ok: [0], found: [1]}}\n{GCC}"),
        "echo 'usage: acme check'; exit 64",
        &[("a.py", "x\n")],
    );
    let rep = r.run(None, &["a.py"]);
    assert!(rep.findings.is_empty());
    assert_eq!(rep.notes[0].kind, NoteKind::NotEnforced);
    // a missing tool
    let ctx = r.ctx(None);
    let check = CheckCtx::default();
    let env = ReadEnv {
        ctx: &ctx,
        check: &check,
        tools: &Absent,
    };
    let rep = forge_do("acme", "lint", &["a.py".into()], &env).unwrap();
    assert!(rep.findings.is_empty());
    assert_eq!(rep.notes[0].kind, NoteKind::MissingTool);
    assert_eq!(rep.notes[0].text, "skipped: acme is not installed");
}

/// Forge's own files (`writes`: a `{code}` line per code), a block of findings (`start`,
/// `adds`, `end`), a finding about the run's file, and a hint.
#[test]
fn written_files_blocks_and_hints() {
    let r = Repo::new(
        "      \"lint\": \"--config {config} --path {file}\"\n",
        "  lint:\n    args: codes\n    files: scope\n    each: file\n    on_file: true\n    writes:\n      config: {file: acme.yaml, text: \"checks:\\n  - {code}\\n\"}\n    exit: {ok: [0], found: [1]}\n    read:\n      - {pattern: '^problem (?P<message>.*)$', start: true, says: \"{message} (want {want})\"}\n      - {pattern: '^  want: (?P<want>.*)$', adds: true}\n      - {pattern: '^end', end: true}\n    hint: \"Fix it.\"\n",
        "cat \"$2\" | sed 's/^/config: /'; echo 'problem first'; echo '  want: a'; echo 'end'; echo '  want: b'; echo 'problem second'; exit 1",
        &[("x.lock", "{}\n")],
    );
    let rep = r.run(Some(&["x.lock"]), &["c1", "c2"]);
    assert_eq!(
        texts(&rep),
        [
            "x.lock:0 first (want a). Fix it.",
            "x.lock:0 second (want ). Fix it."
        ]
    );
}

/// GitHub annotations: the level kept, the message refined by a pattern, the title as the code.
#[test]
fn annotations() {
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        "  lint:\n    args: codes\n    format: annotations\n    severity: {error: [error]}\n    read:\n      - pattern: '^(?:[^:]*:[0-9]+: )?(?P<message>.*)$'\n        says: \"{code}: {message}\"\n",
        "echo '::group::x'; echo '::error file=./a.yml,line=3,title=pinning::a.yml:3: not pinned'; echo '::warning file=a.yml,line=4,title=pinning::a.yml:4: meh'",
        &[("a.yml", "on: push\n")],
    );
    assert_eq!(
        texts(&r.run(None, &["pinning", "--", "a.yml"])),
        ["a.yml:3 pinning: not pinned"]
    );
}

/// Copies with the project's suppressions neutralised, run from the copies' directory; lines
/// and columns from 0; codes kept from builtin data; a builtin giving the copies' text.
#[test]
fn copies_and_zero_based_lines() {
    let r = Repo::new(
        "      \"lint\": \"{files}\"\n",
        "  lint:\n    copies: {neutralise: {acme-ignore: acme-IGNORE}}\n    zero_based: true\n    read:\n      - pattern: '^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<column>[0-9]+): (?P<code>\\S+) (?P<message>.*)$'\n        says: \"{code}: {message} (column {column})\"\n",
        "for f in \"$@\"; do if grep -q acme-ignore \"$f\"; then :; else echo \"$PWD/$f:0:4: rename renames\"; fi; done",
        &[("m/1.sql", "-- acme-ignore\nALTER;\n")],
    );
    assert_eq!(
        texts(&r.run(None, &["m/1.sql"])),
        ["m/1.sql:1 rename: renames (column 5)"]
    );
    let ctx = r.ctx(None);
    let check = CheckCtx::default();
    let env = ReadEnv {
        ctx: &ctx,
        check: &check,
        tools: &r.stand,
    };
    let got = read(
        "acme",
        "lint",
        &Call {
            texts: vec![("alembic/versions/2.py".into(), "ALTER;\n".into())],
            ..Call::default()
        },
        &env,
    );
    assert_eq!(got.hits.len(), 1, "{got:?}");
    assert_eq!(got.hits[0].path.as_deref(), Some("alembic/versions/2.py"));
    assert_eq!(got.hits[0].fields["line"], "1");
}

/// Per directory, from it: paths it prints are joined with it; output saying it cannot judge
/// here is an environment note; a finding without a path names the directory.
#[test]
fn per_directory_runs_and_skips() {
    let r = Repo::new(
        "      \"lint\": \"validate\"\n",
        "  lint:\n    files: scope\n    names: [\"*.tf\"]\n    each: dir\n    exit: {ok: [0], found: [1]}\n    skips:\n      - {pattern: 'acme init', says: \"{dir} is not initialised ({tool} init)\"}\n    read:\n      - {pattern: '^Error: (?P<message>.*)$', start: true, says: \"Error: {message}\"}\n      - {pattern: '^  on (?P<path>\\S+) line (?P<line>[0-9]+)', adds: true}\n",
        "case $PWD in */a) echo 'Error: bad'; echo '  on main.tf line 2'; echo 'Error: worse'; exit 1;; */b) echo 'run acme init'; exit 1;; esac; exit 0",
        &[
            ("a/main.tf", "x\n"),
            ("b/main.tf", "x\n"),
            ("c/main.tf", "x\n"),
        ],
    );
    let rep = r.run(None, &[]);
    assert_eq!(texts(&rep), ["a/main.tf:2 Error: bad", "a: Error: worse"]);
    assert_eq!(rep.notes.len(), 1, "{rep:?}");
    assert_eq!(rep.notes[0].kind, NoteKind::Environment);
    assert_eq!(rep.notes[0].text, "b is not initialised (acme init)");
}

/// The base copy (`{base}`): only on a change, a file the base did not have is skipped; Forge's
/// directories are taken off what the tool prints.
#[test]
fn the_base_copy() {
    let r = Repo::new(
        "      \"lint\": \"{base}/{file} {file}\"\n",
        "  lint:\n    each: file\n    base: {files: [\"*.yaml\"]}\n    exit: {ok: [0], found: [1]}\n    read:\n      - pattern: '^(?P<message>error at .*)$'\n",
        "cmp -s \"$1\" \"$2\" && exit 0; echo \"error at $1: changed\"; exit 1",
        &[("api.yaml", "v: 2\n"), ("new.yaml", "v: 1\n")],
    );
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/api.yaml"), "v: 1\n").unwrap();
    let rep = r.run(Some(&["api.yaml", "new.yaml"]), &["api.yaml", "new.yaml"]);
    assert_eq!(texts(&rep), ["error at api.yaml: changed"]);
    assert!(rep.notes.is_empty(), "{rep:?}");
    // --all: no base to compare with
    assert!(r.run(None, &["api.yaml"]).findings.is_empty());
}

/// One run per check run (`shared`): the next check reads the kept output, and a `once` finding
/// is reported by the first check only; `requires` and `first`.
#[test]
fn shared_runs_requires_and_first() {
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n      \"prepare\": \"prepare\"\n",
        "  lint:\n    args: codes\n    files: scope\n    requires: [{exists: [acme.toml]}]\n    shared: true\n    read:\n      - {pattern: '^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<column>[0-9]+) (?P<message>.*)$', says: \"does not parse: {message}\", once: true}\n      - {pattern: '^(?P<path>[^:]+):(?P<line>[0-9]+) (?P<code>\\S+) (?P<message>.*)$', says: \"{code}: {message}\"}\n",
        "echo run >> \"$(dirname \"$0\")/runs\"; echo 'a.py:1:2 broken'; echo 'a.py:3 E1 bad'; echo 'a.py:4 E2 bad'",
        &[("a.py", "x\n")],
    );
    let tmp = tempfile::tempdir().unwrap();
    let check = CheckCtx {
        tmp: Some(tmp.path().to_path_buf()),
        ..CheckCtx::default()
    };
    // not configured: nothing runs
    assert!(r.run_with(None, &[], &check).findings.is_empty());
    std::fs::write(r.root().join("acme.toml"), "").unwrap();
    let first = r.run_with(None, &["E1"], &check);
    assert_eq!(
        texts(&first),
        ["a.py:1 does not parse: broken", "a.py:3 E1: bad"]
    );
    let second = r.run_with(None, &["E2"], &check);
    assert_eq!(texts(&second), ["a.py:4 E2: bad"]);
    let runs = std::fs::read_to_string(r.root().join("runs")).unwrap();
    assert_eq!(runs.lines().count(), 1, "one run for both checks");

    // `first` must exit 0, else an environment note and nothing else
    let r = Repo::new(
        "      \"lint\": \"check {1}\"\n      \"migrate\": \"migrate {1}\"\n",
        "  lint:\n    files: none\n    first: {op: migrate, says: \"not checked: {tool} migrate {1} failed ({why})\"}\n    exit: {ok: [0], found: [1]}\n    read:\n      - {pattern: 'Unexpected changes', says: \"{1} changed\", output: true}\n",
        "case $1 in migrate) [ -f ok ] || { echo 'no database' >&2; exit 1; };; check) echo 'Unexpected changes:'; echo 'ALTER x'; exit 1;; esac",
        &[],
    );
    let rep = r.run(None, &["ds.ts"]);
    assert!(rep.findings.is_empty());
    assert_eq!(rep.notes[0].kind, NoteKind::Environment);
    assert_eq!(
        rep.notes[0].text,
        "not checked: acme migrate ds.ts failed (no database)"
    );
    std::fs::write(r.root().join("ok"), "").unwrap();
    let rep = r.run(None, &["ds.ts"]);
    assert_eq!(
        texts(&rep),
        ["ds.ts changed\n  Unexpected changes:\n  ALTER x"]
    );
}

/// The check's own files: findings on the others the run read are dropped; a role filters the
/// files; a line no pattern matches is a finding of its own (`unmatched`).
#[test]
fn own_files_roles_and_unmatched_lines() {
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        "  lint:\n    own_files: true\n    role: \"@manifests\"\n    read:\n      - pattern: '^(?P<path>[^:]+): (?P<message>.*)$'\n",
        "for f in \"$@\"; do echo \"$f: wrong\"; done; echo 'something else'",
        &[
            ("k/a.yaml", "x\n"),
            ("k/b.yaml", "x\n"),
            ("other.yaml", "x\n"),
        ],
    );
    let check = CheckCtx {
        roles: Roles::from_map([("manifests".to_string(), vec!["k/**".to_string()])].into()),
        ..CheckCtx::default()
    };
    let rep = r.run_with(
        Some(&["k/a.yaml"]),
        &["k/a.yaml", "k/b.yaml", "other.yaml"],
        &check,
    );
    assert_eq!(texts(&rep), ["k/a.yaml:0 wrong"]);
    let r = Repo::new(
        "      \"lint\": \"check {files}\"\n",
        "  lint:\n    unmatched: true\n    read:\n      - pattern: '^(?P<path>[^:]+): (?P<message>.*)$'\n",
        "echo 'a.yaml: wrong'; echo; echo 'something else'",
        &[("a.yaml", "x\n")],
    );
    assert_eq!(
        texts(&r.run(None, &["a.yaml"])),
        ["a.yaml:0 wrong", "something else"]
    );
}

/// A stand-in whole-project tool: a JSON report, after a progress line, of every `unused <name>`
/// a `.ts` file of the directory it runs in holds that no other file `uses`; `warn` in the file
/// makes it minor, `info` a level the reader drops.
const WHOLE: &str = r#"printf 'scanning\n['; sep=''
for f in *.ts; do
  [ -f "$f" ] || continue
  for w in $(grep -o 'unused [a-z]*' "$f" | cut -d' ' -f2); do
    grep -l "uses $w" *.ts | grep -qv "^$f$" && continue
    sev=major; grep -q warn "$f" && sev=minor; grep -q info "$f" && sev=info
    printf '%s{"file":"%s","what":"%s","sev":"%s"}' "$sep" "$f" "$w" "$sev"; sep=','
  done
done
printf ']\n'"#;

const WHOLE_READER: &str = "  lint:\n    files: none\n    format: json\n    json:\n      items: \"[]\"\n      fields: {path: file, what: what, level: sev}\n    severity: {error: [major], advice: [minor]}\n    base: {files: [\"*.ts\"]}\n    attribute:\n      key: \"{what}\"\n      rerun: true\n    read:\n      - {on: \"{what}\", pattern: '', says: \"{what} is unused\"}\n";

/// §16.5 `format: json`, `severity` and `attribute`: a whole-project tool's findings in a touched
/// file count, and elsewhere those a run on the base copy did not have; with `--all` every one.
/// The findings are marked as the change's.
#[test]
fn whole_project_json_findings_are_attributed_to_the_change() {
    let r = Repo::new(
        "      \"lint\": \"run\"\n",
        WHOLE_READER,
        WHOLE,
        &[
            ("a.ts", "unused f\n"),
            ("b.ts", "unused g\n"),
            ("c.ts", "unused h\n"),
            ("d.ts", "unused i info\n"),
        ],
    );
    // the base: a.ts used h
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/a.ts"), "uses h\nunused f\n").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let check = CheckCtx {
        attributed: Some(tmp.path().join("attributed")),
        ..CheckCtx::default()
    };
    let rep = r.run_with(Some(&["a.ts"]), &[], &check);
    // a.ts touched; c.ts's is new (the change removed its use); b.ts's was there
    assert_eq!(texts(&rep), ["a.ts f is unused", "c.ts h is unused"]);
    assert!(rep.notes.is_empty(), "{rep:?}");
    assert!(tmp.path().join("attributed").exists());
    // --all: every finding of a level the reader keeps
    let rep = r.run(None, &[]);
    assert_eq!(
        texts(&rep),
        ["a.ts f is unused", "b.ts g is unused", "c.ts h is unused"]
    );
}

/// Advice: a minor finding alone is advice, which only a turn reports (once); an error drops it.
#[test]
fn whole_project_advice() {
    let r = Repo::new(
        "      \"lint\": \"run\"\n",
        WHOLE_READER,
        WHOLE,
        &[("a.ts", "unused f warn\n")],
    );
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/a.ts"), "\n").unwrap();
    // a commit-time check: advice is not reported
    assert!(r.run(Some(&["a.ts"]), &[]).findings.is_empty());
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("snapshot")).unwrap();
    let check = CheckCtx {
        mode: forge_check::builtins::RunMode::Turn,
        snapshot: Some(tmp.path().join("snapshot")),
        ..CheckCtx::default()
    };
    let rep = r.run_with(Some(&["a.ts"]), &[], &check);
    assert_eq!(texts(&rep), ["a.ts Advice: f is unused"]);
}

/// A finding about two places is at the one the change touched (`swap`), read from a report
/// file in a directory of Forge's (`report: <name>`).
#[test]
fn a_pair_is_reported_at_its_touched_side() {
    let r = Repo::new(
        "      \"lint\": \"--out {report}\"\n",
        "  lint:\n    files: none\n    report: rep.json\n    format: json\n    json:\n      items: \"pairs[]\"\n      fields: {path: a.name, line: a.at, other: {at: [b.name], except: path}, other_line: b.at}\n    attribute:\n      key: \"{other}\"\n      about: [other]\n      swap: {path: other, line: other_line}\n    read:\n      - {on: \"{other}\", pattern: '^$', says: \"line {line} repeats line {other_line}\"}\n      - {on: \"{other}\", pattern: '', says: \"line {line} repeats {other}:{other_line}\"}\n",
        r#"echo '{"pairs":[{"a":{"name":"x.ts","at":1},"b":{"name":"y.ts","at":7}},{"a":{"name":"z.ts","at":2},"b":{"name":"z.ts","at":9}},{"a":{"name":"q.ts","at":1},"b":{"name":"w.ts","at":1}}]}' > "$2/rep.json""#,
        &[("x.ts", "\n"), ("y.ts", "\n"), ("z.ts", "\n")],
    );
    let rep = r.run(Some(&["y.ts", "z.ts"]), &[]);
    assert_eq!(
        texts(&rep),
        [
            "y.ts:7 line 7 repeats x.ts:1",
            "z.ts:2 line 2 repeats line 9"
        ]
    );
}

/// `files: top`: the top-level directories and the root's files of `names` git sees, hidden
/// ones left out; `cannot`: a file the tool cannot read is a note, not a run.
#[test]
fn top_level_paths_and_files_it_cannot_read() {
    let r = Repo::new(
        "      \"lint\": \"{files}\"\n",
        "  lint:\n    files: top\n    names: [\"*.ts\"]\n    read:\n      - pattern: '^(?P<message>.+)$'\n",
        "for a in \"$@\"; do echo \"saw $a\"; done",
        &[
            ("src/a.ts", "\n"),
            ("lib/deep/b.ts", "\n"),
            ("main.ts", "\n"),
            ("README.md", "\n"),
            (".github/x.yml", "\n"),
        ],
    );
    assert_eq!(
        texts(&r.run(Some(&["src/a.ts"]), &[])),
        ["saw lib", "saw main.ts", "saw src"]
    );
    let r = Repo::new(
        "      \"lint\": \"{file}\"\n",
        "  lint:\n    files: change\n    each: file\n    cannot:\n      - {names: [\"*.lockb\"], says: \"{file} is binary\"}\n    read:\n      - pattern: '^(?P<message>.+)$'\n",
        "echo \"read $1\"",
        &[("bun.lockb", "\n"), ("bun.lock", "\n")],
    );
    let rep = r.run(Some(&["bun.lockb", "bun.lock"]), &[]);
    assert_eq!(texts(&rep), ["read bun.lock"]);
    assert_eq!(rep.notes.len(), 1);
    assert_eq!(rep.notes[0].kind, NoteKind::NotEnforced);
    assert_eq!(rep.notes[0].text, "bun.lockb is binary");
}

/// A comparison with the base by key alone, in the touched files too (`touched: false`): a lock
/// file's advisory the base copy had is not new; with `--all` (the audit) each is advice.
#[test]
fn new_since_the_base_in_the_touched_file() {
    let r = Repo::new(
        "      \"lint\": \"{file}\"\n",
        "  lint:\n    files: change\n    each: file\n    on_file: true\n    base: {}\n    attribute:\n      key: \"{id}\"\n      rerun: true\n      touched: false\n      all: false\n    read:\n      - pattern: '^(?P<id>[A-Z]+-[0-9]+)$'\n        says: \"advisory {id}\"\n",
        "cat \"$1\"",
        &[("a.lock", "GHSA-1\nGHSA-2\n"), ("b.lock", "GHSA-3\n")],
    );
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/a.lock"), "GHSA-1\n").unwrap();
    // b.lock is new: everything in it is
    let rep = r.run(Some(&["a.lock", "b.lock"]), &[]);
    assert_eq!(
        texts(&rep),
        ["a.lock:0 advisory GHSA-2", "b.lock:0 advisory GHSA-3"]
    );
    let all = r.run(None, &[]);
    assert_eq!(all.findings.len(), 3, "{all:?}");
    assert!(
        all.findings
            .iter()
            .all(|f| f.severity == forge_core::Severity::Advice),
        "{all:?}"
    );
}

/// `no_base: advice`: a file the base did not have has nothing to compare with, so its findings
/// are advice (a lock file the change adds); one the base had keeps blocking what is new.
#[test]
fn a_file_without_a_base_gives_advice() {
    let r = Repo::new(
        "      \"lint\": \"{file}\"\n",
        "  lint:\n    files: change\n    each: file\n    on_file: true\n    base: {}\n    attribute:\n      key: \"{id}\"\n      rerun: true\n      touched: false\n      all: false\n      no_base: advice\n    read:\n      - pattern: '^(?P<id>[A-Z]+-[0-9]+)$'\n        says: \"advisory {id}\"\n",
        "cat \"$1\"",
        &[("a.lock", "GHSA-1\nGHSA-2\n"), ("b.lock", "GHSA-3\n")],
    );
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/a.lock"), "GHSA-1\n").unwrap();
    let rep = r.run(Some(&["a.lock", "b.lock"]), &[]);
    assert_eq!(texts(&rep), ["a.lock:0 advisory GHSA-2"], "{rep:?}");
    // the new lock alone: advice, which never fails the check (given at Stop once per turn)
    let rep = r.run(Some(&["b.lock"]), &[]);
    assert!(
        rep.findings
            .iter()
            .all(|f| f.severity == forge_core::Severity::Advice),
        "{rep:?}"
    );
    // a commit shows it to the person (advice, never refusing it); CI does not report it
    let at = |mode| forge_check::builtins::CheckCtx {
        mode,
        ..Default::default()
    };
    let rep = r.run_with(
        Some(&["b.lock"]),
        &[],
        &at(forge_check::builtins::RunMode::Changed),
    );
    assert_eq!(texts(&rep), ["b.lock:0 Advice: advisory GHSA-3"], "{rep:?}");
    let rep = r.run_with(
        Some(&["b.lock"]),
        &[],
        &at(forge_check::builtins::RunMode::Since),
    );
    assert!(rep.findings.is_empty(), "{rep:?}");
}

/// The base copy as the whole tree (`base: {tree: true}`, §10.1's base tree): the same
/// comparison.
#[test]
fn whole_project_findings_against_the_base_tree() {
    let reader = WHOLE_READER.replace("base: {files: [\"*.ts\"]}", "base: {tree: true}");
    let r = Repo::new(
        "      \"lint\": \"run\"\n",
        &reader,
        WHOLE,
        &[
            ("a.ts", "unused f\n"),
            ("b.ts", "unused g\n"),
            ("c.ts", "unused h\n"),
        ],
    );
    std::fs::create_dir_all(r.root().join(".base")).unwrap();
    std::fs::write(r.root().join(".base/a.ts"), "uses h\nunused f\n").unwrap();
    let rep = r.run(Some(&["a.ts"]), &[]);
    assert_eq!(texts(&rep), ["a.ts f is unused", "c.ts h is unused"]);
    assert!(rep.notes.is_empty(), "{rep:?}");
}
