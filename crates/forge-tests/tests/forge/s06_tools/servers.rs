//! 06.114–06.143: servers, through `forge serve types` and its socket protocol (06 Formats, "Type service
//! requests"). The language is Python, served by the bundled ty.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use forge_tests::files::{files_below, wait_until, write_exe};
use forge_tests::fixtures::{
    PYPROJECT, bundled_for_a_project, bundled_off, on_path, pyproject, ruff_lint_rule, ruff_rule, str_upper_rule,
    ty_project,
};
use forge_tests::gg::{or_broken, shell_rule};
use forge_tests::lsp::Lsp;
use forge_tests::pinned::pinned;
use forge_tests::process::{Signal, child_of, process_alive, send_signal};
use forge_tests::report::{finding_tuples, note_texts};
use forge_tests::serve::ask_socket;
use forge_tests::{LoadIssues, Pack, Project, json};

/// A Python project whose active rule asks the type service a code question (an ast-grep `where`).
fn typed_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-str-upper", str_upper_rule()));
    p.file("pyproject.toml", PYPROJECT);
    p.file("app.py", "x = 'a'.upper()\n");
    p.commit("init");
    p
}

/// A TypeScript rule asking the type service whether what `name()` is called on is a `Date`.
fn no_date_method(name: &str) -> serde_json::Value {
    json!({
        "description": format!("No {name}() on dates."),
        "scope": {"language": "typescript"},
        "enforce": [{"ast-grep": {"rule": {"pattern": format!("$S.{name}()")}, "where": {"S": {"type": {"name": "Date"}}}}}],
        "tests": {"match": [{"files": {"a.ts": format!("export const x = new Date().{name}();\n")}}], "no_match": [{"files": {"a.ts": "export const x = 1;\n"}}]}
    })
}

#[test]
fn s06_123_b_a_type_server_whose_package_is_not_installed_says_so_once_for_its_rules() {
    // the lock gives TypeScript's version; nothing is installed here
    let p = Project::new();
    p.pack(
        &Pack::new("t").rule("no-get-year", no_date_method("getYear")).rule("no-set-year", no_date_method("setYear")),
    );
    p.file("package.json", r#"{"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}"#);
    p.file(
        "package-lock.json",
        r#"{"name": "app", "version": "0.0.0", "lockfileVersion": 3, "requires": true, "packages": {"": {"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}, "node_modules/typescript": {"version": "7.0.2", "dev": true}}}"#,
    );
    p.file("tsconfig.json", r#"{"compilerOptions": {"strict": true, "noEmit": true}}"#);
    p.file("a.ts", "export const x = new Date().getYear();\nexport const y = new Date().setYear();\n");
    p.commit("init");

    let run = p.check_all();

    let notes = run.notes();
    let typed: Vec<&str> = notes
        .iter()
        .filter_map(|n| n["text"].as_str())
        .filter(|t| t.contains("type service is not available"))
        .collect();
    assert_eq!(typed.len(), 1, "{notes:#?}");
    assert!(
        typed[0].contains("node_modules/typescript") && typed[0].contains("checked: t/no-get-year, t/no-set-year"),
        "{}",
        typed[0]
    );
    assert!(!notes.iter().any(|n| n["text"].as_str().is_some_and(|t| t.contains("JavaScript runtime"))), "{notes:#?}");
}

#[test]
fn s06_119_servers_off_starts_no_server_and_status_says_disabled() {
    let p = typed_project();
    p.env("FORGE_SERVERS", "off");
    p.apply();

    p.session().session_start("startup");
    let status = p.forge(["status"]);

    assert!(p.types_socket().is_none(), "no type service was started");
    status.success().stdout_has("disabled");
}

#[test]
fn s06_119_b_a_run_with_servers_off_leaves_the_later_ones_theirs() {
    let p = typed_project();

    let off = p.forge_cmd().args(["check", "--all", "--json"]).env("FORGE_SERVERS", "off").run();
    let on = p.check_all();
    let status = p.forge(["status"]);

    assert_eq!(off.findings_of("t/no-str-upper"), Vec::<serde_json::Value>::new(), "{off:?}");
    on.has_finding_at("t/no-str-upper", "app.py");
    status.stdout_lacks("disabled");
}

#[test]
fn s06_122_a_server_logs_under_the_state_root_and_writes_nothing_in_the_repository() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    serve.types_socket();

    let logs: Vec<PathBuf> = fs::read_dir(p.repo_state())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.extension().is_some_and(|x| x == "log"))
        .collect();
    assert!(!logs.is_empty(), "a log under {}", p.repo_state().display());
    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), "");
}

/// The socket `forge serve types` listens on with `$XDG_CACHE_HOME` at `cache` (the tools still come from the shared
/// cache, read-only).
fn socket_with_cache(p: &Project, cache: &std::path::Path) -> PathBuf {
    fs::create_dir_all(cache).expect("test setup");
    p.private_cache().env("XDG_CACHE_HOME", &cache.display().to_string());
    p.serve(["types"]).types_socket()
}

#[test]
fn s06_124_a_the_socket_is_below_the_cache_when_its_path_fits() {
    let p = typed_project();
    let short = tempfile::Builder::new().prefix("fx").tempdir_in("/tmp").expect("test setup");
    let cache = short.path().canonicalize().expect("test setup");
    let sock = socket_with_cache(&p, &cache);
    let name = sock.file_name().expect("test setup").to_string_lossy().into_owned();
    let re = regex::Regex::new(&format!(r"^{}\.sock$", p.repo_id())).expect("test setup");
    assert!(sock.starts_with(cache.join("forge/types")), "{}", sock.display());
    assert!(re.is_match(&name), "{name}");
    assert!(sock.display().to_string().len() <= 103, "{}", sock.display());
}

#[test]
fn s06_124_b_the_socket_is_in_tmpdir_when_the_cache_path_is_too_long() {
    let p = typed_project();
    let cache = p.sandbox().join("c".repeat(110));
    let sock = socket_with_cache(&p, &cache);
    let name = sock.file_name().expect("test setup").to_string_lossy().into_owned();
    assert!(regex::Regex::new(r"^forge-[0-9a-f]{16}\.sock$").expect("test setup").is_match(&name), "{name}");
    assert!(sock.starts_with(p.tmp()), "{}", sock.display());
}

/// The logs of the type service and of the servers it runs (06.122), joined.
fn service_logs(p: &Project) -> String {
    let is_log = |f: &PathBuf| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("types"));
    files_below(&p.repo_state())
        .iter()
        .filter(|f| is_log(f))
        .map(|f| fs::read_to_string(f).unwrap_or_default())
        .collect()
}

/// The servers the type service runs (its `ping` without a unit), by slot and, beside the root's, folder.
fn running_servers(sock: &std::path::Path) -> Vec<String> {
    let status = ask_socket(sock, &[r#"{"op":"ping"}"#]).remove(0);
    status["status"]["servers"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()
}

/// A uv workspace of the root and two members, whose active rule asks the type service.
fn workspace_project() -> Project {
    let p = typed_project();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n\n[tool.uv.workspace]\nmembers = [\"pkgs/a\", \"pkgs/b\"]\n",
    );
    for m in ["a", "b"] {
        p.file(&format!("pkgs/{m}/pyproject.toml"), &pyproject(m));
        p.file(&format!("pkgs/{m}/{m}.py"), "y = 'b'.upper()\n");
    }
    p.commit("workspace");
    p.apply();
    p
}

#[test]
fn s06_124_c_the_members_of_a_workspace_with_one_environment_share_one_server() {
    let p = workspace_project();

    p.session().session_start("startup");

    let sockets = p.types_sockets();
    assert_eq!(sockets.len(), 1, "one service for the repository: {sockets:?}");
    // the root and both members run ty in the workspace's one environment: one instance, on the root's folder
    // the instances start side by side: ruff's may be up before ty's
    let mut servers = Vec::new();
    wait_until(30, || {
        servers = running_servers(&sockets[0]);
        servers.iter().any(|s| s.starts_with("ty"))
    });
    let tys: Vec<&String> = servers.iter().filter(|s| s.starts_with("ty")).collect();
    assert_eq!(tys, ["ty"], "{servers:?}");
}

#[test]
fn s06_124_e_projects_of_their_own_each_run_ty_and_the_repository_runs_one_ruff() {
    // two projects with environments of their own: ty runs once for each, on its folder; ruff, which finds each
    // file's configuration itself, runs once for the repository (`root: repository`)
    let p = typed_project();
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/pyproject.toml"), &pyproject(unit));
        p.file(&format!("{unit}/app.py"), "x = 'a'.upper()\n");
    }
    p.commit("two projects");
    p.apply();

    p.session().session_start("startup");

    let sockets = p.types_sockets();
    assert_eq!(sockets.len(), 1, "one service for the repository: {sockets:?}");
    let mut servers = Vec::new();
    wait_until(60, || {
        servers = running_servers(&sockets[0]);
        servers.iter().filter(|s| s.starts_with("ty")).count() == 3 && servers.iter().any(|s| s == "ruff")
    });
    assert_eq!(servers, ["ruff", "ty", "ty (a)", "ty (b)"], "{servers:?}");
}

#[test]
fn s06_126_b_a_check_leaves_no_type_service_running_that_no_session_uses() {
    let p = workspace_project();

    p.check_all();

    let services = p.types_sockets();
    let answering = |s: &PathBuf| std::os::unix::net::UnixStream::connect(s).is_ok();
    // the service stops once the check leaves; its socket goes with it
    assert!(wait_until(30, || !services.iter().any(answering)), "{services:?}");
}

#[test]
fn s06_126_f_a_check_with_no_typed_rule_starts_no_type_service() {
    // a project of text files whose one rule runs a shell check that says it started, then waits for `go`: no unit
    // has a rule that needs the type service, so none runs while the check does
    let p = Project::new();
    let (started, go) = (p.sandbox().join("started"), p.sandbox().join("go"));
    let action = format!(
        "touch {s}; i=0; while [ ! -e {g} ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i+1)); done",
        s = started.display(),
        g = go.display()
    );
    p.pack(&Pack::new("t").rule("waits", shell_rule("lint", &or_broken(&action))));
    p.file("a.txt", "ok\n");
    p.commit("init");

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&started, 120);
    let sockets = p.types_sockets();
    // every Forge process of this test runs from its own bin directory
    let services = format!("{}/claude-forge serve", p.sandbox_bin().display());
    let serving = std::process::Command::new("pgrep").args(["-f", &services]).output().map(|o| o.stdout);
    fs::write(&go, "").unwrap_or_else(|e| panic!("{e}"));
    let _ = running.finish_within(Duration::from_secs(60));

    assert_eq!(sockets, Vec::<PathBuf>::new());
    assert_eq!(String::from_utf8_lossy(&serving.unwrap_or_default()).trim(), "", "a type service ran");
}

#[test]
fn s06_126_d_a_killed_check_leaves_no_type_service_running_that_no_session_uses() {
    let p = typed_project();
    // a rule whose action says it started, then waits: the check is killed meanwhile
    let sleeper = p.sleeper();
    p.pack(&Pack::new("slow").rule("waits", shell_rule("lint", &or_broken(&sleeper.action))));
    p.apply();

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&sleeper.started, 120);
    let services = p.types_sockets();
    assert!(!services.is_empty(), "the check started its type service");
    running.signal(forge_tests::Signal::KILL);
    let _ = running.finish_within(Duration::from_secs(30));

    let answering = |s: &PathBuf| std::os::unix::net::UnixStream::connect(s).is_ok();
    assert!(wait_until(30, || !services.iter().any(answering)), "{services:?}");
    // SIGKILL leaves Forge no moment to stop its action: the test stops it
    forge_tests::process::send_signal(sleeper.pid(), forge_tests::Signal::KILL);
}

#[test]
fn s06_126_c_a_check_leaves_running_a_type_service_a_session_uses() {
    let p = workspace_project();
    p.session().session_start("startup");

    p.check_all();

    let services = p.types_sockets();
    let answers = ask_socket(&services[0], &[r#"{"op":"ping"}"#]);
    assert!(answers[0].to_string().contains("pid"), "{answers:#?}");
}

#[test]
fn s06_127_the_type_service_answers_one_json_line_per_request() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();

    let answers = ask_socket(&sock, &["this is not json", r#"{"op":"ping"}"#]);

    assert!(answers[0]["error"].as_str().is_some_and(|e| e.starts_with("unreadable request: ")), "{answers:#?}");
    assert!(answers[1].to_string().contains("pid"), "{answers:#?}");
}

/// The diagnostics in a `served` answer: `<file> <code>`, sorted.
fn served_codes(answer: &serde_json::Value) -> Vec<String> {
    let mut found = Vec::new();
    for file in answer["served"].as_array().unwrap_or_else(|| panic!("no answer: {answer:#}")) {
        let name = file["path"].as_str().and_then(|p| p.rsplit('/').next()).unwrap_or_default();
        let items = file["items"].as_array().into_iter().flatten();
        found.extend(items.map(|d| format!("{name} {}", d["code"].as_str().unwrap_or_default())));
    }
    found.sort();
    found
}

#[test]
fn s06_128_b_what_changed_on_disk_is_known_before_each_question() {
    let (good, bad) = ("def f() -> int:\n    return 1\n", "def f() -> int:\n    return ''\n");
    let importer = "from a import f\n\nx: int = f()\n";
    let p = ty_project(&[("a.py", good), ("b.py", importer)]);
    p.commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let found = || served_codes(&ask_socket(&sock, &[r#"{"op":"served","tool":"ty"}"#])[0]);
    assert!(found().is_empty(), "all is right at first");

    p.file("a.py", bad);
    assert_eq!(found(), ["a.py invalid-explicit-return"], "an edited file");
    p.file("a.py", good);
    assert!(found().is_empty(), "the same file, edited again");
    p.file("new.py", bad);
    assert_eq!(found(), ["new.py invalid-explicit-return"], "a new file");
    p.file("staged.py", good).git(["add", "staged.py"]);
    p.file("staged.py", bad);
    assert_eq!(found(), ["new.py invalid-explicit-return", "staged.py invalid-explicit-return"], "a new file, staged");
    p.git(["rm", "-qf", "staged.py"]);
    p.commit("new");
    assert_eq!(found(), ["new.py invalid-explicit-return"], "a commit changes no file");
    p.remove("a.py");
    assert_eq!(found(), ["b.py import-not-found", "new.py invalid-explicit-return"], "a file that is gone");
    p.git(["checkout", "-q", "HEAD~1"]);
    assert_eq!(found(), ["b.py import-not-found"], "another commit, without the new file");
    p.git(["checkout", "-q", "--", "a.py"]);
    assert!(found().is_empty(), "a file that is back");
    serve.stop();
}

#[test]
fn s06_128_a_file_that_is_gone_is_closed_so_no_question_sees_it_any_more() {
    let p = typed_project();
    p.file("lib.py", "def f() -> int:\n    return 1\n").file("b.py", "from lib import f\n\nx = f()\n").commit("lib");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let errors = |path: &str| format!(r#"{{"op":"diagnostics","tool":"ty","files":[{{"path":"{path}"}}]}}"#);
    // the question shows lib.py to the server
    let before = ask_socket(&sock, &[&errors("lib.py"), &errors("b.py")]);
    assert_eq!(before[1]["diagnostics"], json!([]), "{before:#?}");

    fs::remove_file(p.path("lib.py")).expect("lib.py goes");
    let after = ask_socket(&sock, &[&errors("b.py")]);

    assert_eq!(after[0]["diagnostics"][0]["code"], "import-not-found", "{after:#?}");
    serve.stop();
}

#[test]
fn s06_129_the_last_session_to_leave_stops_the_type_service() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();

    let answers = ask_socket(
        &sock,
        &[r#"{"op":"register","session":"test-session-a"}"#, r#"{"op":"unregister","session":"test-session-a"}"#],
    );

    assert_eq!(answers[1]["stopping"], true, "{answers:#?}");
    assert!(serve.exited_within(Duration::from_secs(30)), "the service exits");
}

#[test]
fn s06_155_a_the_service_answers_every_files_diagnostics_with_files_read_as_other_texts() {
    let p = ty_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    p.commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let broken = r#"{"op":"served","tool":"ty","asked":{"overlay":[{"path":"a.py","text":"def f() -> str:\n    return ''\n"}]}}"#;
    let plain = r#"{"op":"served","tool":"ty"}"#;

    let answers = ask_socket(&sock, &[broken, plain]);

    assert_eq!(served_codes(&answers[0]), ["b.py invalid-assignment"], "{answers:#?}");
    assert!(served_codes(&answers[1]).is_empty(), "the files are as they are again after: {answers:#?}");
}

#[test]
fn s06_155_c_the_server_and_the_command_line_give_the_same_findings_levels_included() {
    let p = ty_project(&[(
        "a.py",
        "x: int = \"one\"\n\ndef f() -> int:\n    return \"s\"\n\ndef g() -> None:\n    unused = 1\n",
    )]);
    p.commit("init");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n\n[tool.ty.rules]\ninvalid-explicit-return = \"warn\"\n",
    )
    .commit("a warning");
    let found = |run: &forge_tests::Run| {
        let mut out: Vec<String> = run
            .findings_of("t/types")
            .iter()
            .map(|f| format!("{} {} {} {}", f["path"], f["line"], f["code"], f["severity"]))
            .collect();
        out.sort();
        out
    };

    let served = p.check_all();
    p.env("FORGE_SERVERS", "off");
    let command_line = p.check_all();

    // an error is an error, a warning advice, the server's hints no finding: as the command line reads them
    assert_eq!(
        found(&served),
        ["\"a.py\" 1 \"invalid-assignment\" \"error\"", "\"a.py\" 4 \"invalid-explicit-return\" \"advice\""],
        "{served:?}"
    );
    assert_eq!(found(&served), found(&command_line), "{command_line:?}");
}

/// A Python project whose rule runs ruff's `lint` (`ruff check`), which ruff server serves file by file (06.155) in
/// its own slot beside ty's (06.157), with `rules` beside it; `a.py` and `b.py` committed clean, and Forge's layers
/// applied.
fn ruff_project(rules: &[(&str, serde_json::Value)]) -> Project {
    let mut pack = Pack::new("t").rule("lint", ruff_lint_rule());
    for (name, rule) in rules {
        pack = pack.rule(name, rule.clone());
    }
    let p = Project::new();
    p.pack(&pack);
    p.file("pyproject.toml", PYPROJECT);
    p.file("a.py", "X = 1\n").file("b.py", "Y = 2\n").commit_applied();
    p
}

#[test]
fn s06_155_b_a_run_given_files_asks_its_server_of_those_files_beside_the_type_checker_s() {
    let p = ruff_project(&[]);
    p.file("a.py", "import os\n").file("b.py", "import sys\n").stage(&["b.py"]);

    let run = p.check_changed();

    let found = finding_tuples(&run, "t/lint");
    assert_eq!(run.finding_paths("t/lint"), ["b.py"], "{run:?}");
    assert!(found[0].2.contains("`sys` imported but unused"), "{run:?}");
}

#[test]
fn s06_155_d_a_whole_run_given_its_folder_asks_its_server_of_the_files_the_tool_names() {
    // the rule's whole run is `ruff check .`: the path selects the files, the server answers them
    let p = ruff_project(&[]);
    p.file("a.py", "import os\n").commit("unused import");
    let log = p.debug_log();

    let run = p.check_all();

    let found = finding_tuples(&run, "t/lint");
    assert_eq!(run.finding_paths("t/lint"), ["a.py"], "{run:?}");
    assert!(found[0].2.contains("`os` imported but unused"), "{run:?}");
    let lint_runs = log.take_runs(&["--no-fix", "--output-format"]);
    assert!(lint_runs.is_empty(), "ruff check ran beside its server: {lint_runs:?}");
}

#[test]
fn s06_155_e_an_option_given_to_an_operation_its_server_answers_is_refused_at_load() {
    let p = Project::new();
    let lint = json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": "ruff/lint", "args": [".", "--select", "F"], "phase": "lint"}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]},
    });
    p.pack(&Pack::new("t").rule("lint", lint));

    let issue = p.assert_refused_at("t/rules/lint.yaml", "/enforce/0/args/1");

    assert!(issue["message"].as_str().is_some_and(|m| m.contains("takes no option (--select)")), "{issue:?}");
}

#[test]
fn s06_51_a_a_shell_command_naming_an_operation_its_server_answers_is_refused_at_load() {
    let p = Project::new();
    let lint = json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"shell": "{op:ruff/lint} .", "phase": "lint"}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]},
    });
    p.pack(&Pack::new("t").rule("lint", lint));

    let issue = p.assert_refused_at("t/rules/lint.yaml", "/enforce/0/shell");

    assert!(issue["message"].as_str().is_some_and(|m| m.contains("{op:ruff/lint}")), "{issue:?}");
}

#[test]
fn s06_126_e_a_check_of_a_tool_enforcement_alone_starts_the_server_of_the_run_it_is_lent() {
    // t/ruff switches S307 on and runs the ruff run t/lint lends it (04.43): checked alone, its unit's service starts
    // and ruff's server answers it
    let p = ruff_project(&[("ruff", ruff_rule(&["S307"], json!({})))]);
    p.file("calc.py", "def run(text):\n    return eval(text)\n").commit("calc");
    let log = p.debug_log();

    let run = p.forge(["check", "--all", "--json", "--rules", "t/ruff"]);

    let found = finding_tuples(&run, "t/ruff");
    assert_eq!(found.iter().map(|f| (f.0.as_str(), f.1)).collect::<Vec<_>>(), [("calc.py", 2)], "{run:?}");
    let lint_runs = log.take_runs(&["--no-fix", "--output-format"]);
    assert!(lint_runs.is_empty(), "ruff check ran, no server was started for it: {lint_runs:?}");
}

#[test]
fn s06_155_f_formatting_is_asked_of_the_server() {
    // python/format: the whole run checks every file's formatting (format-check), a commit run formats the staged
    // files (format-files) and the base copies it compares with (format); ruff's server formats each text
    let p = ruff_project(&[]);
    p.file("b.py", "Y=2\n").commit("unformatted");
    let log = p.debug_log();

    let all = p.check_all();
    p.file("b.py", "Y=3\n").file("c.py", "Z = 3\n").stage(&["b.py", "c.py"]);
    let changed = p.check_changed();

    assert_eq!(all.finding_paths("python/format"), ["b.py"], "{all:?}");
    assert!(note_texts(&changed, "not-applicable").iter().any(|n| n == "ok: only warnings"), "{changed:?}");
    let formats: Vec<_> = log.take_runs(&["ruff"]).into_iter().filter(|r| r["args"][0] == "format").collect();
    assert!(formats.is_empty(), "ruff format ran beside its server: {formats:?}");
}

#[test]
fn s06_155_g_a_file_s_formatting_is_its_text_as_the_server_formats_it() {
    // the server's edits applied give what `ruff format` writes; a formatted file gives no text
    let p = ruff_project(&[]);
    p.file("b.py", "x={'é':\"😀\",  'b':1}\ny=   2\n").commit("b");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let ask = r#"{"op":"served","tool":"ruff","asked":{"ask":"textDocument/formatting","files":["b.py","a.py"]}}"#;

    let answers = ask_socket(&sock, &[ask]);

    let files = answers[0]["served"].as_array().cloned().unwrap_or_default();
    let formatted: Vec<(String, Option<&str>)> = files
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned(),
                f["formatted"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        formatted,
        [("b.py".to_owned(), Some("x = {\"é\": \"😀\", \"b\": 1}\ny = 2\n")), ("a.py".to_owned(), None)],
        "{answers:#?}"
    );
}

#[test]
fn s06_152_a_a_server_is_given_the_personal_layer_its_command_line_is() {
    let p = ruff_project(&[]);
    p.file(
        ".forge/personal/tools/ruff.settings.toml",
        "extend = \"../../../ruff.toml\"\n[lint]\nextend-select = [\"N801\"]\n",
    );
    p.file("b.py", "class bad:\n    pass\n").stage(&["b.py"]);

    let run = p.check_changed();

    let messages = run.finding_messages("t/lint");
    assert!(messages.iter().any(|m| m.contains("CapWords")), "the personal layer's N801 is found: {run:?}");
}

#[test]
fn s06_156_a_an_unchanged_file_a_change_breaks_is_found_against_the_base_its_server_is_shown() {
    let p = ty_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    p.commit("init");
    p.file("a.py", "def f() -> str:\n    return ''\n").stage(&["a.py"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at("t/types", "b.py");
}

#[test]
fn s06_156_b_a_file_the_change_deletes_runs_at_a_copy_of_the_base_tree() {
    let p = ty_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    p.commit("init");
    p.remove("a.py").stage(&["a.py"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at("t/types", "b.py");
}

#[test]
fn s06_156_c_what_an_unchanged_file_already_had_is_not_the_changes() {
    let p = ty_project(&[("old.py", "x: int = \"a\"\n"), ("app.py", "y = 1\n")]);
    p.commit("init");
    p.file("app.py", "y = 2\n").stage(&["app.py"]);

    let run = p.check_changed();

    run.success().no_finding("t/types");
}

/// Opens `uri` in memory with a text whose one error is an `invalid-assignment`, which the file on disk does not have.
fn open_with_an_error(lsp: &mut Lsp, uri: &str) {
    let document = json!({"uri": uri, "languageId": "python", "version": 1, "text": "x: int = 'a'\n"});
    lsp.notify("textDocument/didOpen", json!({"textDocument": document}));
}

/// Whether a diagnostic report holds the error of [`open_with_an_error`]'s text.
fn says_the_error(report: &serde_json::Value) -> bool {
    report["result"]["items"].as_array().into_iter().flatten().any(|d| d["code"] == "invalid-assignment")
}

#[test]
fn s06_133_a_an_lsp_client_is_answered_by_the_server_the_type_service_runs_for_the_rules() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/app.py", root.display());

    let mut lsp = p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp();
    let init = lsp.initialize(&root);
    open_with_an_error(&mut lsp, &uri);
    let report = lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    assert!(init["result"]["capabilities"].is_object(), "{init}");
    assert!(says_the_error(&report), "the text in memory is checked: {report}");
    assert!(serve.running().is_running(), "the running type service served it");
    let status = ask_socket(&sock, &[r#"{"op": "ping"}"#]);
    let servers = status[0]["status"]["servers"].as_object().cloned().unwrap_or_default();
    let ty = servers.values().filter(|v| v.as_str().is_some_and(|v| v.starts_with("ty "))).count();
    assert_eq!(ty, 1, "one ty: {servers:?}");
}

#[test]
fn s06_133_d_an_lsp_client_that_leaves_ends_its_relay_whatever_the_service_is_doing() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");
    let mut lsp = p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp();
    lsp.initialize(&root);
    let service = serve.running().pid();

    // a service that answers nobody now
    assert!(send_signal(service, Signal::STOP), "the service runs");
    let ended = lsp.ends_once_closed(5);
    send_signal(service, Signal::CONT);

    assert!(ended, "the relay outlived its client");
}

#[test]
fn s06_128_d_a_document_a_client_has_open_stays_as_it_has_it_when_the_file_changes() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");
    let uri = |name: &str| format!("file://{}/{name}", root.display());
    let mut lsp = p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp();
    lsp.initialize(&root);
    open_with_an_error(&mut lsp, &uri("app.py"));
    let mut ask = |name: &str| {
        let report = lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(name)}}), 60);
        says_the_error(&report)
    };
    assert!(ask("app.py"));

    p.file("app.py", "x: int = 2\n").file("other.py", "x: int = 'a'\n");

    assert!(wait_until(5, || ask("other.py")), "a client is answered with the files as they are a second later");
    assert!(ask("app.py"), "the client's text, not the file's");
}

#[test]
fn s06_137_a_restarted_server_is_shown_the_documents_its_clients_have_open() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/app.py", root.display());
    let mut lsp = p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp();
    lsp.initialize(&root);
    open_with_an_error(&mut lsp, &uri);
    lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    ask_socket(&sock, &[r#"{"op": "restart"}"#]);
    let report = lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    assert!(says_the_error(&report), "the open text, not the file on disk: {report}");
}

#[test]
fn s06_133_b_an_lsp_client_starts_the_root_unit_s_type_service_when_none_answers() {
    let p = typed_project();
    let root = p.root().canonicalize().expect("test setup");

    let mut lsp = p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp();
    let init = lsp.initialize(&root);

    assert_eq!(init["result"]["serverInfo"]["name"], "ty", "{init}");
    assert!(p.types_socket().is_some(), "the type service was started");
}

#[test]
fn s06_124_g_the_type_service_runs_only_the_units_a_starter_hands_it_never_reading_the_project() {
    let p = ty_project(&[("a.py", "x: int = 1\n")]);
    p.commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();
    let ask = r#"{"op":"served","tool":"ty"}"#;

    let before = ask_socket(&sock, &[ask]);
    serve.loaded();
    let after = ask_socket(&sock, &[ask]);
    serve.stop();

    assert!(before[0]["error"].as_str().is_some_and(|e| e.contains("is not loaded")), "{before:?}");
    assert!(after[0]["served"].is_array(), "{after:?}");
}

#[test]
fn s06_124_d_a_projects_servers_open_its_folder_not_the_repository() {
    // two projects side by side: a's ty opens a/, so it indexes a's one file, not b's too; b's likewise
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-str-upper", str_upper_rule()));
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/pyproject.toml"), &pyproject(unit));
        p.file(&format!("{unit}/app.py"), "x = 'a'.upper()\n");
    }
    p.commit("init");

    let mut serve = p.serve(["types"]);
    serve.loaded();
    let indexed = wait_until(30, || service_logs(&p).matches("Indexed ").count() == 2);
    let log = service_logs(&p);
    serve.stop();

    assert!(indexed, "ty did not index both projects:\n{log}");
    assert_eq!(log.matches("Indexed 1 file(s)").count(), 2, "a ty opened more than its project:\n{log}");
}

#[test]
fn s06_162_a_a_question_its_asker_left_stops_before_its_next_file_and_the_next_question_is_answered() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let p = typed_project();
    let line = "x = 'a'.upper()\n";
    let files = 600;
    for i in 0..files {
        p.file(&format!("m{i}.py"), &line.repeat(100));
    }
    p.commit("files");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let one = |file: &str, n: usize| {
        let start = line.len() * n + 4;
        json!({"file": file, "rule": "t/no-str-upper", "line": n + 1,
               "bindings": {"S": {"start": start, "end": start + 3, "text": "'a'"}}, "where": {"S": {"type": {"name": "str"}}}})
    };
    let ask = |matches: Vec<serde_json::Value>| json!({"op": "types", "tool": "ty", "matches": matches}).to_string();
    let answered = || ask_socket(&sock, &[r#"{"op": "ping"}"#])[0]["status"]["answered"].as_u64().unwrap_or_default();
    assert_eq!(ask_socket(&sock, &[&ask(vec![one("m0.py", 0)])])[0]["verdicts"][0]["verdict"], "holds");
    let before = answered();

    // every file's 100 matches asked, and the asker leaves at once
    let all = (0..files).flat_map(|i| (0..100).map(move |n| (i, n))).map(|(i, n)| one(&format!("m{i}.py"), n));
    let mut left = UnixStream::connect(&sock).expect("the service accepts a connection");
    left.write_all(format!("{}\n", ask(all.collect())).as_bytes()).expect("the question is sent");
    assert!(wait_until(60, || answered() > before), "the question was not begun");
    drop(left);

    // the file being answered is finished, whatever time it takes
    let (mut last, mut since) = (answered(), std::time::Instant::now());
    let stopped = wait_until(120, || {
        let now = answered();
        if now != last {
            (last, since) = (now, std::time::Instant::now());
        }
        since.elapsed() > Duration::from_secs(1)
    });
    assert!(stopped, "the service kept answering a question nobody waits for");
    assert!(last - before < files as u64, "every file was answered: {}", last - before);
    assert_eq!(ask_socket(&sock, &[&ask(vec![one("m1.py", 0)])])[0]["verdicts"][0]["verdict"], "holds");
    serve.stop();
}

#[test]
fn s06_163_a_an_expression_python_cannot_bind_in_place_is_asked_through_a_probe_name() {
    // a comprehension's iterable and an annotation's argument: no assignment expression there; unpacked arguments,
    // whose star is no part of the expression; all are Boxes
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-box",
        json!({
            "description": "No Box made.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": {"rule": {"kind": "call", "pattern": "$C"}, "where": {"C": {"type": {"name": "Box"}}}}}],
            "tests": {"match": [{"files": {"app.py": "class Box: ...\n\n\nb = Box()\n"}}], "no_match": [{"files": {"app.py": "b = len([])\n"}}]}
        }),
    ));
    p.file("pyproject.toml", PYPROJECT);
    p.file(
        "app.py",
        "from typing import Annotated\n\n\nclass Box:\n    def __iter__(self):\n        return iter([1])\n\n\n\
         def make() -> Box:\n    return Box()\n\n\nxs = [a for a in make()]\n\n\n\
         def f(x: Annotated[int, make()]) -> None: ...\n\n\nprint(*make())\nprint(1, * make())\n",
    );
    p.commit("init");

    let run = p.check_all();

    assert!(!run.stdout.contains("not an expression"), "{}", run.stdout);
    let lines: Vec<u64> = run.findings_of("t/no-box").iter().filter_map(|f| f["line"].as_u64()).collect();
    assert_eq!(lines, [10, 13, 16, 19, 20], "{}", run.stdout);
}

#[test]
fn s06_164_a_a_file_that_cannot_see_a_package_is_not_asked_its_types_and_costs_next_to_nothing() {
    // forgelib-b requires forgelib-a; the project's files see forgelib_a's Engine through forgelib_b (a requirement)
    // or through a project module importing it, and the rest of its files cannot see it at all
    let p = Project::new();
    p.file(".gitignore", ".venv/\n");
    let lib = |name: &str, deps: &str, code: &str| {
        p.file(
            &format!("libs/{name}/pyproject.toml"),
            &format!(
                "[project]\nname = \"{name}\"\nversion = \"1\"\ndependencies = [{deps}]\n\n[build-system]\n\
                 requires = [\"setuptools>=64\"]\nbuild-backend = \"setuptools.build_meta\"\n"
            ),
        );
        p.file(&format!("libs/{name}/{}/__init__.py", name.replace('-', "_")), code);
    };
    lib("forgelib-a", "", "class Engine: ...\n");
    lib(
        "forgelib-b",
        "\"forgelib-a\"",
        "from forgelib_a import Engine\n\n\ndef make() -> Engine:\n    return Engine()\n",
    );
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n\
         dependencies = [\"forgelib-a\", \"forgelib-b\"]\n\n[tool.uv.sources]\n\
         forgelib-a = { path = \"libs/forgelib-a\", editable = false }\n\
         forgelib-b = { path = \"libs/forgelib-b\", editable = false }\n",
    );
    p.file("via_dep.py", "import forgelib_b\n\nx = forgelib_b.make()\n");
    p.file("shop/__init__.py", "");
    p.file("shop/helper.py", "from forgelib_a import Engine\n\n\ndef get() -> Engine:\n    return Engine()\n");
    p.file("via_project.py", "from shop import helper\n\nx = helper.get()\n");
    // the same 200 files twice: those that cannot see forgelib_a, and those that can through forgelib_b
    const BLIND: &str = "import json\n";
    const SEEING: &str = "import forgelib_b\n";
    let body = "x = str(1)\n".repeat(100);
    for i in 0..200 {
        p.file(&format!("blind/m{i}.py"), &format!("{BLIND}{body}"));
        p.file(&format!("seeing/m{i}.py"), &format!("{SEEING}{body}"));
    }
    p.uv(["sync", "--quiet", "--python", "3.12"]).run().success();
    p.commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let engine = json!({"E": {"type": {"package": "forgelib_a", "name": "Engine"}}});
    let at = |file: &str, line: usize, text: &str| {
        let body = fs::read_to_string(p.path(file)).expect("the file is there");
        let start = body.find(text).expect("the expression is there");
        json!({"file": file, "rule": "t/no-engine", "line": line,
               "bindings": {"E": {"start": start, "end": start + text.len(), "text": text}}, "where": engine})
    };
    let many = |dir: &str, head: &str| -> Vec<serde_json::Value> {
        let head = head.len();
        (0..200)
            .flat_map(|i| (0..100).map(move |n| (i, n)))
            .map(|(i, n)| {
                let start = head + n * "x = str(1)\n".len() + 4;
                json!({"file": format!("{dir}/m{i}.py"), "rule": "t/no-engine", "line": n + 2,
                       "bindings": {"E": {"start": start, "end": start + 6, "text": "str(1)"}}, "where": engine})
            })
            .collect()
    };
    let ask = |matches: Vec<serde_json::Value>| {
        let q = json!({"op": "types", "tool": "ty", "matches": matches}).to_string();
        let t = std::time::Instant::now();
        let answer = ask_socket(&sock, &[&q]).remove(0);
        (answer, t.elapsed())
    };

    let (seen, _) = ask(vec![at("via_dep.py", 3, "forgelib_b.make()"), at("via_project.py", 3, "helper.get()")]);
    let (_, seeing) = ask(many("seeing", SEEING));
    let (blind_answer, blind) = ask(many("blind", BLIND));
    serve.stop();

    let verdicts: Vec<&str> =
        seen["verdicts"].as_array().into_iter().flatten().filter_map(|v| v["verdict"].as_str()).collect();
    assert_eq!(verdicts, ["holds", "holds"], "{seen}");
    let blind_verdicts = blind_answer["verdicts"].as_array().cloned().unwrap_or_default();
    assert_eq!(blind_verdicts.len(), 20_000, "{blind_answer}");
    assert!(blind_verdicts.iter().all(|v| v["verdict"] == "fails"), "{blind_answer}");
    // each file that can see the package is asked; one that cannot is answered from its imports
    assert!(blind * 3 < seeing, "the files that cannot see forgelib_a took {blind:?}, those that can {seeing:?}");
}

#[test]
fn s06_164_b_a_package_the_server_cannot_import_is_not_checked_said_once_never_answered_no() {
    // no environment: forgelib_a cannot be imported where ty type-checks, so whether make() returns its Engine is
    // not known; the rule is not checked, said once for its three matches, and finds nothing
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-engine",
        json!({
            "description": "No engine left open.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": {
                "rule": {"pattern": "$E.start()"},
                "where": {"E": {"type": {"package": "forgelib_a", "name": "Engine"}}}
            }}],
            "tests": {"match": [{"files": {"app.py": "x = 1\n"}}], "no_match": [{"files": {"app.py": "x = 1\n"}}]}
        }),
    ));
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"forgelib-a\"]\n");
    p.file("app.py", "import forgelib_a\n\nforgelib_a.make().start()\nforgelib_a.make().start()\n");
    p.file("other.py", "from forgelib_a import make\n\nmake().start()\n");
    p.commit("init");

    let run = p.check_all();

    assert!(run.findings_of("t/no-engine").is_empty(), "{run:?}");
    let said: Vec<String> = run
        .notes()
        .iter()
        .filter(|n| n["about"] == "t/no-engine")
        .filter_map(|n| n["text"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        said,
        [
            "not checked: forgelib_a cannot be imported where Forge type-checks this code (no environment of it was found)"
        ],
        "{run:?}"
    );
}

#[test]
fn s06_163_b_many_expressions_bound_nowhere_in_place_cost_a_few_round_trips_not_one_each() {
    // 300 comprehension iterables in one file: the syntax errors their in-place bindings add say which they are, so
    // the server is shown a few copies of the file, not one each
    let p = Project::new();
    let declares = format!("{PYPROJECT}\n[dependency-groups]\ndev = [\"ty==1.4.0\"]\n");
    p.file("pyproject.toml", &declares).file(".gitignore", ".venv/\n");
    let head =
        "class Box:\n    def __iter__(self):\n        return iter([1])\n\n\ndef make() -> Box:\n    return Box()\n\n\n";
    let line = "x = [a for a in make()]\n";
    p.file("iterated.py", &format!("{head}{}", line.repeat(300)));
    p.commit("init");
    // the project's own ty, what Forge writes to its server kept too
    p.venv(".venv").uv(["pip", "install", "--quiet", "--python", ".venv", "ty==1.4.0"]).run().success();
    let (ty, real, said) = (p.path(".venv/bin/ty"), p.path(".venv/bin/ty-itself"), p.sandbox().join("said"));
    fs::rename(&ty, &real).expect("ty is installed");
    let (real, log) = (real.display(), said.display());
    write_exe(&ty, &format!("#!/bin/sh\n[ \"$1\" = server ] || exec {real} \"$@\"\ntee {log} | {real} \"$@\"\n"));
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let matches: Vec<serde_json::Value> = (0..300)
        .map(|n| {
            let start = head.len() + n * line.len() + line.find("make()").expect("a call");
            json!({"file": "iterated.py", "rule": "t/no-box", "line": n + 10,
                   "bindings": {"C": {"start": start, "end": start + 6, "text": "make()"}},
                   "where": {"C": {"type": {"name": "Box"}}}})
        })
        .collect();

    let answer = ask_socket(&sock, &[&json!({"op": "types", "tool": "ty", "matches": matches}).to_string()]).remove(0);
    serve.stop();

    let verdicts = answer["verdicts"].as_array().cloned().unwrap_or_default();
    assert_eq!(verdicts.len(), 300, "{answer}");
    assert!(verdicts.iter().all(|v| v["verdict"] == "holds"), "{answer}");
    let shown = fs::read_to_string(&said).expect("what the server was told").matches("textDocument/didChange").count();
    assert!((1..=6).contains(&shown), "the server was shown {shown} copies of the file");
}

#[test]
fn s06_124_f_the_repositorys_one_ruff_reads_each_projects_own_configuration() {
    // a's ruff configuration selects the unused import; b's ignores it: the one ruff the service runs for the
    // repository judges each file by its own project's configuration, as each project's command line does
    let p = Project::new();
    for (unit, ignore) in [("a", ""), ("b", "ignore = [\"F401\"]\n")] {
        p.file(
            &format!("{unit}/pyproject.toml"),
            &format!("[project]\nname = \"{unit}\"\nversion = \"0\"\n\n[tool.ruff.lint]\n{ignore}"),
        );
        p.file(&format!("{unit}/app.py"), "x = 1\n");
    }
    p.commit_applied();
    p.session().session_start("startup");
    let sock = p.types_socket().expect("the session started the type service");
    wait_until(60, || running_servers(&sock).iter().any(|s| s == "ruff"));
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/app.py"), "import os\n\nx = 1\n").stage(&[&format!("{unit}/app.py")]);
    }

    let run = p.check_changed();

    assert_eq!(run.finding_paths("python/lint"), ["a/app.py"], "{run:?}");
    let log = service_logs(&p);
    assert!(log.contains("answered ruff served"), "ruff was not asked through its server:\n{log}");
}

#[test]
fn s06_179_pyright_answers_for_the_whole_project_with_its_environment() {
    // Pyright's server is a program of an npm package: it is told the Python project's interpreter all the same, whose
    // packages hold `dep`; and it streams what it finds, holding its answer
    let p = Project::new();
    on_path(&p, "bun", "bun", &pinned("bun"));
    p.file(".gitignore", ".venv/\n");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n\n[tool.setuptools]\npy-modules = []\n\n[tool.pyright]\n",
    );
    p.file("app.py", "from dep import n\n\nx: str = n\n");
    p.venv_with_project(".venv").file(".venv/lib/python3.12/site-packages/dep.py", "n = 1\n");
    p.commit_applied();
    p.session().session_start("startup");
    let sock = p.types_socket().expect("the session started the type service");
    wait_until(60, || running_servers(&sock).iter().any(|s| s == "pyright"));

    let answer = &ask_socket(&sock, &[r#"{"op":"served","tool":"pyright"}"#])[0];

    assert_eq!(served_codes(answer), ["app.py reportAssignmentType"], "{answer:#}");
}

#[test]
fn s06_118_b_status_prints_a_server_s_note_with_its_next_step() {
    use std::io::{BufRead, BufReader, Write};

    let p = typed_project();
    // a type service whose answer to a ping holds a note with a next step
    let sock = p.types_socket_path();
    fs::create_dir_all(sock.parent().expect("a directory")).expect("test setup");
    let listener = std::os::unix::net::UnixListener::bind(&sock).expect("test setup");
    let note = json!({"kind": "missing-tool", "about": "ty", "text": "ty is missing", "next": {"by": "person", "say": "make tools"}});
    let answer = json!({"status": {"pid": 1, "fingerprint": "a-forge", "notes": [note]}});
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut out = stream.try_clone().expect("test setup");
            for _ in BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = writeln!(out, "{answer}");
            }
        }
    });

    let text = p.status_text();

    assert!(text.contains("  types: ready\n    ty: ty is missing\n      next: run make tools\n"), "{text}");
}

/// Sends SIGKILL to `pid`: a server's crash.
fn kill(pid: u32) {
    assert!(send_signal(pid, Signal::KILL), "no process {pid}");
}

/// What `forge status` says of the type service (06.118): its notes.
fn service_notes(p: &Project) -> Vec<String> {
    let status = p.status_json();
    let servers = status["servers"].as_array().cloned().unwrap_or_default();
    let types = servers.iter().find(|s| s["name"] == "types").unwrap_or_else(|| panic!("no type service: {status:#}"));
    types["notes"].as_array().into_iter().flatten().filter_map(|n| n["text"].as_str().map(str::to_owned)).collect()
}

#[test]
fn s06_114_a_language_server_that_crashes_is_started_again_until_it_gives_up_and_status_says_both() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let service = serve.running().pid();
    let answered = || {
        let ask = r#"{"op":"diagnostics","tool":"ty","files":[{"path":"app.py"}]}"#;
        ask_socket(&sock, &[ask])[0]["diagnostics"].is_array()
    };
    assert!(answered(), "the server answers before it crashes");

    // five restarts within five minutes, then none (06.117)
    let mut dead = Vec::new();
    for crash in 1..=5 {
        let ty = child_of(service, "ty server").unwrap_or_else(|| panic!("no ty before crash {crash}"));
        kill(ty);
        assert!(wait_until(20, &answered), "ty answers again after crash {crash}: {:?}", service_notes(&p));
        dead.push(ty);
    }
    let restarted = service_notes(&p);
    kill(child_of(service, "ty server").expect("ty runs after its fifth restart"));
    let gave_up = wait_until(20, || !answered());
    let answers_again = answered();
    let notes = service_notes(&p);

    assert!(gave_up && !answers_again, "it is not started again: {notes:?}");
    assert!(child_of(service, "ty server").is_none(), "a ty runs");
    let again = |n: &String| n.contains(" stopped (") && n.ends_with(") and was started again");
    assert!(restarted.iter().any(again), "{restarted:?}");
    let last = |n: &String| {
        n.contains(" stopped 6 times within 5 minutes (") && n.ends_with("it is not started again in this session")
    };
    assert_eq!(notes.iter().filter(|n| last(n)).count(), 1, "{notes:?}");
}

#[test]
fn s06_118_a_type_service_that_crashed_is_started_again_by_the_next_starter_and_status_says_so() {
    let p = typed_project();
    p.commit_applied();
    let start = || p.session().session_start("startup");
    let pid = || {
        let sock = p.types_socket()?;
        ask_socket(&sock, &[r#"{"op":"ping"}"#])[0]["status"]["pid"].as_u64().and_then(|n| u32::try_from(n).ok())
    };
    start();
    let first = pid().expect("the session started the type service");
    assert_eq!(service_notes(&p), Vec::<String>::new());

    kill(first);
    assert!(wait_until(10, || !process_alive(first)), "{first} still runs");
    start();

    let second = pid().expect("the next session started it again");
    assert_ne!(first, second);
    let notes = service_notes(&p);
    assert!(notes.iter().any(|n| n.ends_with(") and was started again")), "{notes:?}");
}

#[test]
fn s06_116_a_server_another_forge_left_is_stopped_and_replaced() {
    use std::io::{BufRead, BufReader, Write};

    let p = typed_project();
    // another Forge's type service: it answers with its own fingerprint, and leaves when asked to stop
    let sock = p.types_socket_path();
    fs::create_dir_all(sock.parent().expect("a directory")).expect("test setup");
    let listener = std::os::unix::net::UnixListener::bind(&sock).expect("test setup");
    let (left, at) = (std::sync::Arc::new(std::sync::Mutex::new(false)), sock.clone());
    let stopped = left.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut out = stream.try_clone().expect("test setup");
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let stop = line.contains("\"stop\"");
                let answer = if stop {
                    json!({"stopping": true})
                } else {
                    json!({"status": {"pid": 1, "fingerprint": "another-forge", "notes": []}})
                };
                let _ = writeln!(out, "{answer}");
                if stop {
                    *stopped.lock().expect("one thread writes") = true;
                    let _ = fs::remove_file(&at);
                    return;
                }
            }
        }
    });

    p.forge_cmd()
        .args(["serve", "start", "types"])
        .env("CLAUDE_PROJECT_DIR", p.root().display().to_string())
        .run()
        .success();

    assert!(*left.lock().expect("one thread writes"), "it was asked to stop");
    let status = ask_socket(&sock, &[r#"{"op":"ping"}"#]).remove(0);
    let fingerprint = status["status"]["fingerprint"].as_str().unwrap_or_default();
    assert!(!fingerprint.is_empty() && fingerprint != "another-forge", "{status}");

    // a second server where one answers refuses to start
    let mut second = p.serve(["types"]);
    assert!(second.exited_within(Duration::from_secs(20)), "two services on one socket");
    assert_ne!(second.stop().code, 0);
    let now = ask_socket(&sock, &[r#"{"op":"ping"}"#]).remove(0);
    assert_eq!(now["status"]["pid"], status["status"]["pid"], "the first still serves");
}

/// A client of the Python language server (`forge serve lsp python_ty`), not initialized yet.
fn python_client(p: &Project) -> Lsp {
    p.forge_cmd().args(["serve", "lsp", "python_ty"]).lsp()
}

/// What the server says of `uri`'s first name: its type; asked again, as clients do, when the document changed
/// meanwhile (LSP's `ContentModified`).
fn hover(lsp: &mut Lsp, uri: &str) -> String {
    let at = json!({"textDocument": {"uri": uri}, "position": {"line": 0, "character": 0}});
    let answer = loop {
        let answer = lsp.request("textDocument/hover", at.clone(), 60);
        if answer["error"]["code"] != -32801 {
            break answer;
        }
    };
    answer["result"]["contents"]["value"].as_str().unwrap_or_else(|| panic!("no type: {answer}")).to_owned()
}

/// What [`hover`] says of `x = 1` and of `x = b''`.
const INT: &str = "Literal[1]";
const BYTES: &str = "Literal[b\"\"]";

#[test]
fn s06_134_an_editors_initialize_starts_the_language_server_and_its_exit_leaves_it_to_the_others() {
    // the one rule asks for ruff's server; Serena, which the pack `code` declares, is given the active pack `python`'s
    // language: ty's server is for clients only (06.133)
    let p = Project::new();
    let off = bundled_off().replace("code, ", "").replace("python, ", "");
    p.forge_yaml(off + "decisions: {code: {off: \"a test\"}, python: {off: \"a test\"}}\n");
    p.pack(&Pack::new("t").rule("lint", ruff_lint_rule()));
    p.file("pyproject.toml", PYPROJECT).file("app.py", "x = 1\n").commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/app.py", root.display());
    let (mut one, mut two) = (python_client(&p), python_client(&p));
    wait_until(30, || !running_servers(&sock).is_empty());
    assert_eq!(running_servers(&sock), ["ruff"]);

    let first = one.initialize(&root);
    let running = running_servers(&sock);
    let second = two.initialize(&root);
    let shutdown = one.request("shutdown", json!(null), 60);
    one.notify("exit", json!(null));

    assert_eq!(running, ["ruff", "ty"], "initialize started it");
    assert_eq!(first["result"]["serverInfo"]["name"], "ty", "{first}");
    assert_eq!(first["result"], second["result"], "each gets the server's answer");
    assert_eq!(shutdown["result"], json!(null), "{shutdown}");
    assert!(shutdown.get("error").is_none(), "{shutdown}");
    let answer = hover(&mut two, &uri);
    assert!(answer.contains(INT), "the server still answers the other: {answer}");
}

#[test]
fn s06_133_c_a_client_is_served_a_language_no_rule_asks_and_later_starters_keep_its_server() {
    // the packs are active, their items off: no unit asks a server, and no MCP server is given a language
    let p = Project::new();
    let off = bundled_off().replace("python, ", "");
    p.forge_yaml(off + "decisions: {python: {off: \"a test\"}}\n");
    p.file("pyproject.toml", PYPROJECT).file("app.py", "x = 1\n").commit("init");
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/app.py", root.display());
    let mut lsp = python_client(&p);

    let init = lsp.initialize(&root);
    // a rule now asks for another server of the same unit
    p.pack(&Pack::new("t").rule("lint", ruff_lint_rule()));
    let dir = root.display().to_string();
    p.forge_cmd().args(["serve", "start", "types"]).env("CLAUDE_PROJECT_DIR", dir).run().success();

    assert_eq!(init["result"]["serverInfo"]["name"], "ty", "{init}");
    let answer = hover(&mut lsp, &uri);
    assert!(answer.contains(INT), "its server still answers: {answer}");
}

#[test]
fn s06_125_b_a_server_started_for_a_client_alone_is_the_one_a_rule_added_later_asks() {
    // the pack is active, its items off: no rule asks a server, only the client
    let p = Project::new();
    let off = bundled_off().replace("python, ", "");
    p.forge_yaml(off + "decisions: {python: {off: \"a test\"}}\n");
    p.file("pyproject.toml", PYPROJECT).file("app.py", "x = 1\n").commit("init");
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/app.py", root.display());
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();
    let service = serve.running().pid();
    let mut lsp = python_client(&p);
    lsp.initialize(&root);
    let for_the_client = child_of(service, "ty server");

    p.pack(&Pack::new("t").rule("no-str-upper", str_upper_rule()));
    serve.loaded();
    let ask = r#"{"op":"diagnostics","tool":"ty","files":[{"path":"app.py"}]}"#;
    let answered = ask_socket(&sock, &[ask]).remove(0);

    assert!(for_the_client.is_some(), "no server for the client");
    assert_eq!(child_of(service, "ty server"), for_the_client, "one server, shared");
    assert!(answered["diagnostics"].is_array(), "{answered}");
    let hovered = hover(&mut lsp, &uri);
    assert!(hovered.contains(INT), "it still answers the client: {hovered}");
}

#[test]
fn s06_135_each_client_gets_the_answers_to_its_own_requests() {
    // both number their requests from 1, and ask at once
    let p = typed_project();
    p.file("one.py", "x = 1\n").file("two.py", "x = b''\n").commit("two files");
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");

    let asking = |file: &str| {
        let mut lsp = python_client(&p);
        lsp.initialize(&root);
        let uri = format!("file://{}/{file}", root.display());
        move || (0..20).map(|_| hover(&mut lsp, &uri)).collect::<Vec<_>>()
    };
    let (one, two) = (std::thread::spawn(asking("one.py")), std::thread::spawn(asking("two.py")));
    let (one, two) = (one.join().expect("the first client"), two.join().expect("the second client"));

    assert!(one.iter().all(|a| a.contains(INT)), "{one:?}");
    assert!(two.iter().all(|a| a.contains(BYTES)), "{two:?}");
}

#[test]
fn s06_135_b_a_client_gets_the_servers_error_with_its_code() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let mut lsp = python_client(&p);
    lsp.initialize(&p.root().canonicalize().expect("test setup"));

    let answer = lsp.request("textDocument/noSuchQuestion", json!({}), 60);

    // the protocol's `MethodNotFound`
    assert_eq!(answer["error"]["code"], -32601, "{answer}");
}

#[test]
fn s06_136_the_clients_share_one_text_of_a_document_open_while_one_has_it_open() {
    let p = typed_project();
    p.file("doc.py", "x = 1\n").commit("a document");
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let root = p.root().canonicalize().expect("test setup");
    let uri = format!("file://{}/doc.py", root.display());
    let (mut one, mut two) = (python_client(&p), python_client(&p));
    one.initialize(&root);
    two.initialize(&root);
    let open = |lsp: &mut Lsp| {
        lsp.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "python", "version": 1, "text": "x = 1\n"}}),
        );
    };
    let close = |lsp: &mut Lsp| lsp.notify("textDocument/didClose", json!({"textDocument": {"uri": uri}}));
    open(&mut one);
    open(&mut two);
    // each connection is read on its own: two's answer says its open was taken, before one's change
    hover(&mut two, &uri);

    // one replaces the `1`
    let range = json!({"start": {"line": 0, "character": 4}, "end": {"line": 0, "character": 5}});
    one.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"range": range, "text": "b''"}]}),
    );
    // a client's messages are taken in turn: its own answer says its change was
    let changed = (hover(&mut one, &uri), hover(&mut two, &uri));
    close(&mut one);
    let after_one = (hover(&mut one, &uri), hover(&mut two, &uri));
    close(&mut two);
    let after_both = hover(&mut two, &uri);

    assert!(changed.0.contains(BYTES) && changed.1.contains(BYTES), "both see the change: {changed:?}");
    assert!(after_one.0.contains(BYTES) && after_one.1.contains(BYTES), "two has it open: {after_one:?}");
    assert!(after_both.contains(INT), "nobody has it open, the file on disk counts: {after_both}");
}

/// Serena in the project's own environment: it writes what it was started with and each method it is sent to
/// `heard`, answers with its process id, leaves the tool `slow` unanswered and exits on the tool `crash`.
fn serena_project() -> Project {
    let p = Project::new();
    p.private_cache();
    p.file("app.py", "x = 1\n");
    with_serena(&p);
    p
}

/// Puts the Serena of [`serena_project`] in `p`'s Python environment, and commits.
fn with_serena(p: &Project) {
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", py_modules=[])\n");
    p.file(".gitignore", ".venv/\nnode_modules/\n");
    p.venv_with_project(".venv");
    let script = format!(
        "#!{python}\nimport json, os, sys\n\n\ndef hear(what):\n    with open({heard:?}, \"a\") as f:\n        f.write(json.dumps(what) + \"\\n\")\n\n\n\
         hear({{\"args\": sys.argv[1:], \"home\": os.environ.get(\"SERENA_HOME\"), \"cwd\": os.getcwd()}})\n\
         for line in sys.stdin:\n    m = json.loads(line)\n    tool = m.get(\"params\", {{}}).get(\"name\")\n    hear({{\"method\": m[\"method\"]}})\n    \
         if tool == \"crash\":\n        sys.exit(3)\n    if \"id\" in m and tool != \"slow\":\n        \
         print(json.dumps({{\"jsonrpc\": \"2.0\", \"id\": m[\"id\"], \"result\": {{\"pid\": os.getpid()}}}}), flush=True)\n",
        python = p.path(".venv/bin/python").display(),
        heard = p.sandbox().join("heard").display().to_string(),
    );
    write_exe(&p.path(".venv/bin/serena"), &script);
    p.commit("init");
}

/// What Serena heard so far, one JSON value per line.
fn heard(p: &Project) -> Vec<serde_json::Value> {
    let text = fs::read_to_string(p.sandbox().join("heard")).unwrap_or_default();
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[test]
fn s06_138_serve_mcp_starts_the_declared_server_and_starts_it_again_when_it_exits() {
    let p = serena_project();
    let root = p.root().display().to_string();
    let mut mcp = p.forge_cmd().args(["serve", "mcp", "serena"]).env("CLAUDE_PROJECT_DIR", &root).mcp();
    let call =
        |id: u32, tool: &str| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": tool}});

    mcp.send(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    let first = mcp.next(60);
    mcp.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    mcp.send(&call(2, "slow"));
    mcp.send(&call(3, "crash"));
    let failed = [mcp.next(30), mcp.next(30)];
    mcp.send(&call(4, "find"));
    let again = mcp.next(30);

    // 06.138: its declared arguments, its home below Forge's cache
    let said = heard(&p);
    let args: Vec<&str> = said[0]["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str()).collect();
    assert_eq!(args[0], "start-mcp-server", "{args:?}");
    assert!(args.contains(&"--project-from-cwd"), "{args:?}");
    let real = p.root().canonicalize().expect("test setup");
    assert_eq!(said[0]["cwd"].as_str(), Some(&*real.display().to_string()), "{said:?}");
    let home = p.cache_root().join("servers/serena/home");
    assert_eq!(
        said[0]["home"].as_str().map(|h| h.trim_end_matches('/')),
        Some(&*home.display().to_string()),
        "{said:?}"
    );
    // 06.140: the calls in flight get an error, the new server the handshake, whose answer stays with Forge
    let mut ids: Vec<u64> = failed.iter().filter_map(|m| m["id"].as_u64()).collect();
    ids.sort_unstable();
    assert_eq!(ids, [2, 3], "{failed:?}");
    assert!(failed.iter().all(|m| m["error"]["message"] == "Serena restarted; make the call again."), "{failed:?}");
    assert_eq!(again["id"], 4, "{again}");
    assert!(again["result"]["pid"].is_u64() && again["result"]["pid"] != first["result"]["pid"], "{first} {again}");
    let methods: Vec<&str> = said.iter().filter_map(|h| h["method"].as_str()).collect();
    let handshake = ["initialize", "notifications/initialized"];
    let calls = ["tools/call", "tools/call"];
    assert_eq!(methods, [&handshake[..], &calls[..], &handshake[..], &calls[..1]].concat(), "{said:?}");
}

/// Serena's machine configuration as Forge writes it: `serve mcp serena` started in `p`, up to Serena's first answer.
fn serena_config(p: &Project) -> String {
    let root = p.root().display().to_string();
    let mut mcp = p.forge_cmd().args(["serve", "mcp", "serena"]).env("CLAUDE_PROJECT_DIR", &root).mcp();
    mcp.send(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    mcp.next(180);
    fs::read_to_string(p.cache_root().join("servers/serena/home/serena_config.yml")).expect("Serena's configuration")
}

/// A project with `typescript` installed at this version, on Bun as its Node.
fn typescript_project(typescript: &str) -> Project {
    let p = declaring_typescript(typescript);
    p.install_npm_tools();
    p
}

/// A project that declares `typescript` at this version, and has nothing installed.
fn declaring_typescript(typescript: &str) -> Project {
    let p = Project::new();
    p.file(
        "package.json",
        &json!({"name": "app", "private": true, "devDependencies": {"typescript": typescript}}).to_string(),
    );
    p.file("tsconfig.json", r#"{"compilerOptions": {"strict": true, "noEmit": true}}"#);
    p.file(".gitignore", "node_modules/\n").file("a.ts", "export const x = 1;\n");
    p
}

/// 06.123: a file of a package the project has not is the one of the tool that `pinned_by` names.
#[test]
fn s06_123_e_a_server_is_given_the_file_of_another_tools_pin_where_the_project_has_none() {
    let p = declaring_typescript("5.9.2");
    on_path(&p, "bun", "bun", &pinned("bun"));

    let mut lsp = p.forge_cmd().args(["serve", "lsp", "typescript"]).lsp();
    let init = lsp.initialize(&p.root().canonicalize().expect("test setup"));

    assert!(init["result"]["capabilities"].is_object(), "{init}");
}

#[test]
fn s06_139_b_serena_is_given_forges_typescript_server_for_each_major_version() {
    for (typescript, language) in [("5.9.2", "typescript"), ("7.0.2", "typescript_tsgo")] {
        let p = typescript_project(typescript);
        p.private_cache();
        on_path(&p, "bun", "bun", &pinned("bun"));
        with_serena(&p);

        let config = serena_config(&p);
        let mut lsp = p.forge_cmd().args(["serve", "lsp", language]).lsp();
        let root = p.root().canonicalize().expect("test setup");
        let init = lsp.initialize(&root);
        let document = json!({"uri": format!("file://{}/a.ts", root.display()), "languageId": "typescript", "version": 1, "text": "export const x = 1;\n"});
        lsp.notify("textDocument/didOpen", json!({"textDocument": document}));
        let uri = document["uri"].clone();
        let symbols = lsp.request("textDocument/documentSymbol", json!({"textDocument": {"uri": uri}}), 60);

        let given = [format!("\n  {language}: {{ls_base_cmd: ["), format!(r#""serve","lsp","{language}"]"#)];
        assert!(given.iter().all(|text| config.contains(text)), "{typescript}: {config}");
        assert!(init["result"]["capabilities"].is_object(), "{typescript}: {init}");
        assert_eq!(symbols["result"][0]["name"], "x", "{typescript}: {symbols}");
    }
}

#[test]
fn s06_139_a_serenas_configuration_is_written_whole_with_forges_servers() {
    // Python's server is Forge's
    let p = serena_project();
    let first = serena_config(&p);
    let file = p.cache_root().join("servers/serena/home/serena_config.yml");
    fs::write(&file, "projects: [\"/a\"]\nls_specific_settings:\n  go:\n    x: 1\nlog_level: 20\n")
        .expect("test setup");

    let forge = first.split('"').find(|t| t.ends_with("/claude-forge")).expect("Forge's executable").to_owned();
    let none = "projects: []\ntrusted_project_path_patterns: [\"**\"]\nls_specific_settings: {\n}\n";
    let python = format!("  python_ty: {{ls_base_cmd: [\"{forge}\",\"serve\",\"lsp\",\"python_ty\"], ls_args: []}},\n");
    assert_eq!(first, none.replace("{\n", &format!("{{\n{python}")));
    // what another start, or Serena, left there goes
    assert_eq!(serena_config(&p), first);

    // a language with no server of Forge's
    let p = serena_project();
    p.forge_yaml("packs:\n  remove: [python]\n");
    p.file("go.mod", "module app\n");
    assert_eq!(serena_config(&p), none);

    // the project's own `ty`, which has no server (06.4)
    let p = serena_project();
    p.pack(&Pack::new("t").tool("ty", bundled_for_a_project("ty")));
    assert_eq!(serena_config(&p), none);
}

#[test]
fn s06_141_a_language_holds_by_a_pack_active_anywhere_the_installed_version_and_the_roots_files() {
    let languages = |files: &[(&str, &str)]| {
        let p = Project::new();
        for (path, text) in files {
            p.file(path, text);
        }
        p.commit("init");
        p.apply();
        let text = p.read(".serena/project.yml");
        let line = text.lines().find_map(|l| l.strip_prefix("language_servers: ")).unwrap_or_default().to_owned();
        serde_json::from_str::<Vec<String>>(&line).unwrap_or_else(|e| panic!("{e}: {text}"))
    };
    let declares =
        |range: &str| json!({"name": "app", "private": true, "devDependencies": {"typescript": range}}).to_string();
    let installed = |version: &str| json!({"name": "typescript", "version": version}).to_string();
    const TYPESCRIPT: &str = "node_modules/typescript/package.json";
    let typescript = |range: &str, version: Option<&str>| {
        let (declared, installed) = (declares(range), version.map(installed));
        let mut files = vec![
            ("package.json", declared.as_str()),
            ("a.ts", "export const x = 1;\n"),
            (".gitignore", "node_modules/\n"),
        ];
        files.extend(installed.as_deref().map(|text| (TYPESCRIPT, text)));
        languages(&files)
    };

    // a pack active in a member only
    let member = [
        ("package.json", r#"{"name": "app", "private": true, "workspaces": ["pkgs/*"]}"#),
        ("pkgs/a/package.json", r#"{"name": "a", "version": "0.0.0"}"#),
        ("pkgs/a/pyproject.toml", PYPROJECT),
        ("pkgs/a/app.py", "x = 1\n"),
        ("a.ts", "export const x = 1;\n"),
    ];
    let held = languages(&member);
    assert!(held.contains(&"python_ty".to_owned()), "{held:?}");

    // the installed version, whatever is declared; none installed is not 7
    assert_eq!(typescript("*", Some("7.0.2")), ["typescript_tsgo"]);
    assert_eq!(typescript("*", Some("5.9.2")), ["typescript"]);
    assert_eq!(typescript("^7.0.0", Some("5.9.2")), ["typescript"]);
    assert_eq!(typescript("^5.0.0", Some("7.0.2")), ["typescript_tsgo"]);
    assert_eq!(typescript("^7.0.0", None), ["typescript"]);

    // a file at the root, not one below
    let python = ("app.py", "x = 1\n");
    let held = languages(&[python, ("go.mod", "module app\n"), ("App.csproj", "<Project/>\n")]);
    assert_eq!(held, ["python_ty", "go", "csharp"]);
    let held = languages(&[python, ("svc/go.mod", "module app\n"), ("svc/App.csproj", "<Project/>\n")]);
    assert_eq!(held, ["python_ty"]);
}

#[test]
fn s06_125_c_typescript_7_is_served_without_a_javascript_runtime() {
    let p = typescript_project("7.0.2");
    p.pack(&Pack::new("t").rule("no-get-year", no_date_method("getYear")));
    p.file("a.ts", "export const x = new Date().getYear();\n");
    // the tests' Node is only for the install
    fs::remove_file(p.sandbox_bin().join("node")).expect("test setup");
    p.commit("init");

    let run = p.check_all();

    run.has_finding_at("t/no-get-year", "a.ts");
}

/// Runs `act` beside the type service of `p`, with what its ty finds in the whole project when asked.
fn asked_of_ty(p: &Project, act: impl Fn(&dyn Fn() -> Vec<String>)) {
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    act(&|| served_codes(&ask_socket(&sock, &[r#"{"op":"served","tool":"ty"}"#])[0]));
    serve.stop();
}

const RETURNS_INT: &str = "def f() -> int:\n    return 1\n";
const RETURNS_WRONG: &str = "def f() -> int:\n    return ''\n";
const RETURNS_STR: &str = "def f() -> str:\n    return ''\n";
const IMPORTS_A: &str = "from a import f\n\nx: int = f()\n";

#[test]
fn s06_128_e_servers_start_again_when_the_last_known_history_is_gone() {
    let p = ty_project(&[("a.py", RETURNS_INT), ("b.py", IMPORTS_A)]);
    p.commit("init");
    asked_of_ty(&p, |found| {
        assert!(found().is_empty(), "all is right at first");
        p.remove(".git").git(["init", "-q"]);
        p.file("a.py", RETURNS_WRONG).commit("another history");
        assert_eq!(found(), ["a.py invalid-explicit-return"], "what changed cannot be known");
        p.file("a.py", RETURNS_INT);
        assert!(found().is_empty(), "known again since");
    });
}

#[test]
fn s06_128_f_servers_know_the_files_a_first_commit_brings_from_elsewhere() {
    let p = ty_project(&[("a.py", RETURNS_INT)]);
    p.commit("elsewhere");
    p.git(["branch", "elsewhere"]);
    p.git(["checkout", "-q", "--orphan", "here"]);
    p.git(["rm", "-qf", "--cached", "a.py"]);
    p.remove("a.py").file("b.py", IMPORTS_A);
    asked_of_ty(&p, |found| {
        assert_eq!(found(), ["b.py import-not-found"], "before");
        p.git(["checkout", "-qf", "elsewhere"]);
        assert!(found().is_empty(), "with the files of the first commit");
    });
}

#[test]
fn s06_128_g_a_link_that_leads_elsewhere_is_another_file() {
    let p = ty_project(&[("real.py", RETURNS_INT), ("other.py", RETURNS_STR)]);
    p.file("b.py", &IMPORTS_A.replace(" a ", " link "));
    let lead = |to: &str| {
        let _ = fs::remove_file(p.path("link.py"));
        std::os::unix::fs::symlink(to, p.path("link.py")).expect("a link");
    };
    lead("real.py");
    p.commit("init");
    asked_of_ty(&p, |found| {
        assert!(found().is_empty(), "an int at first");
        lead("other.py");
        assert_eq!(found(), ["b.py invalid-assignment"], "the other file's");
        lead("real.py");
        assert!(found().is_empty(), "as before");
    });
}

#[test]
fn s06_128_h_a_file_renamed_by_case_alone_is_gone_under_its_old_name() {
    let importer = |module: &str| IMPORTS_A.replace(" a ", &format!(" {module} "));
    let p = ty_project(&[("Up.py", RETURNS_INT), ("b.py", &importer("Up")), ("low.py", RETURNS_INT)]);
    p.file("c.py", &importer("Low")).commit("init");
    asked_of_ty(&p, |found| {
        assert_eq!(found(), ["c.py import-not-found"], "one name is wrong at first");
        p.git(["mv", "low.py", "Low.py"]);
        assert!(found().is_empty(), "put right");
        p.git(["mv", "Up.py", "up.py"]);
        assert_eq!(found(), ["b.py import-not-found"], "the other made wrong");
        p.commit("renamed");
        assert_eq!(found(), ["b.py import-not-found"], "committed");
    });
}

#[test]
fn s06_128_i_a_package_that_comes_or_goes_in_the_environment_starts_its_servers_again() {
    let p = ty_project(&[("b.py", "from dep import f\n\nx: int = f()\n"), (".gitignore", ".venv/\n")]);
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\"held\"]\n");
    p.commit("init");
    p.uv(["venv", "-q", ".venv"]).run().success();
    let lib = fs::read_dir(p.path(".venv/lib")).expect("an environment").flatten().next().expect("its Python");
    let site = format!(".venv/lib/{}/site-packages", lib.file_name().to_string_lossy());
    let install = |name: &str, version: &str, text: &str| {
        p.file(&format!("{site}/{name}/__init__.py"), text).file(&format!("{site}/{name}/py.typed"), "");
        let metadata = format!("Name: {name}\nVersion: {version}\n");
        p.file(&format!("{site}/{name}-{version}.dist-info/METADATA"), &metadata);
    };
    let known = |found: &dyn Fn() -> Vec<String>| {
        assert_eq!(found(), ["b.py import-not-found"], "before");
        install("dep", "1", RETURNS_INT);
        assert!(found().is_empty(), "installed");
        p.remove(&format!("{site}/dep-1.dist-info"));
        install("dep", "2", RETURNS_STR);
        assert_eq!(found(), ["b.py invalid-assignment"], "upgraded");
        p.remove(&format!("{site}/dep")).remove(&format!("{site}/dep-2.dist-info"));
        assert_eq!(found(), ["b.py import-not-found"], "removed");
    };
    install("held", "1", "");
    asked_of_ty(&p, known);
}

/// tsserver (5) and the native compiler's server (7).
#[rstest::rstest]
#[case::tsserver("5.9.3")]
#[case::native("7.0.2")]
fn s06_128_c_typescripts_server_knows_what_changed_during_the_session(#[case] typescript: &str) {
    let p = typescript_project(typescript);
    on_path(&p, "bun", "bun", &pinned("bun"));
    p.pack(&Pack::new("t").rule("no-get-year", no_date_method("getYear")));
    p.file("made.ts", "export const made = () => 1;\n");
    p.file("b.ts", "import { made } from './made';\n\nexport const y = made().getYear();\n").commit_applied();
    let s = p.session();
    s.session_start("startup");
    s.prompt("go");
    let found = |when: &str, expected: &[&str]| {
        let run = p.check_all();
        let at: Vec<_> = run.findings_of("t/no-get-year").iter().map(|f| f["path"].clone()).collect();
        assert_eq!(at, expected, "{when}: {run:?}");
    };
    found("a number at first", &[]);

    // the type in b.ts is what another file says
    p.file("made.ts", "export const made = () => new Date();\n");
    found("an edited file", &["b.ts"]);
    p.file("made.ts", "export const made = () => 1;\n");
    found("edited again", &[]);
    p.file("late.ts", "export const late = () => new Date();\n");
    p.file("b.ts", "import { late } from './late';\n\nexport const y = late().getYear();\n");
    found("a new file", &["b.ts"]);
    p.remove("late.ts");
    found("nothing says any more what a file that is gone gave", &[]);
    s.session_end("other");
}

/// A `typescript` of version 7 in `p`, whose compiler packages are those of `platforms`, each one a program that is no
/// language server.
fn native_typescript(p: &Project, platforms: &[&str]) {
    p.file("node_modules/typescript/package.json", r#"{"name": "typescript", "version": "7.0.2"}"#);
    for platform in platforms {
        write_exe(&p.path(&format!("node_modules/@typescript/typescript-{platform}/lib/tsc")), "#!/bin/sh\nexit 3\n");
    }
}

#[test]
fn s06_123_c_the_compilers_of_several_machines_are_not_this_machines() {
    let service = |platforms: &[&str]| {
        let p = Project::new();
        p.pack(&Pack::new("t").rule("no-get-year", no_date_method("getYear")));
        p.file("package.json", r#"{"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}"#);
        p.file("tsconfig.json", r#"{"compilerOptions": {"strict": true, "noEmit": true}}"#);
        p.file(".gitignore", "node_modules/\n").file("a.ts", "export const x = new Date().getYear();\n");
        native_typescript(&p, platforms);
        p.commit("init");
        let run = p.check_all();
        let notes = run.notes();
        let text = notes.iter().filter_map(|n| n["text"].as_str()).find(|t| t.contains("t/no-get-year"));
        text.unwrap_or_else(|| panic!("{notes:#?}")).to_owned()
    };

    // one: it is started; two, or none: which is this machine's is not known
    let one = service(&["linux-x64"]);
    let two = service(&["linux-x64", "win32-x64"]);
    let none = service(&[]);

    let missing = "typescript 7.0.2 is installed without the program for this machine";
    assert!(!one.contains(missing), "{one}");
    assert!(two.contains(missing), "{two}");
    assert!(none.contains(missing), "{none}");
}

#[test]
fn s06_123_d_every_place_is_looked_at_in_the_project_before_forges_copy_of_any() {
    let p = Project::new();
    p.file("package.json", r#"{"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}"#);
    p.file("tsconfig.json", "{}\n").file(".gitignore", "node_modules/\n").file("a.ts", "export const x = 1;\n");
    native_typescript(&p, &[]);
    // the compiler is where the last place says, in the package's own folder
    let started = p.sandbox().join("started");
    write_exe(
        &p.path("node_modules/typescript/node_modules/@typescript/typescript-linux-x64/lib/tsc"),
        &format!("#!/bin/sh\necho \"$@\" > {}\nexit 3\n", started.display()),
    );
    p.commit("init");

    let mut lsp = p.forge_cmd().args(["serve", "lsp", "typescript_tsgo"]).lsp();
    lsp.notify("initialize", json!({}));

    // written after it is created
    let said = || fs::read_to_string(&started).is_ok_and(|text| text.ends_with('\n'));
    assert!(wait_until(60, said), "the project's own compiler was not started");
    assert_eq!(fs::read_to_string(started).expect("its arguments").trim(), "--lsp --stdio");
}

#[test]
fn s06_163_c_a_deprecated_use_is_found_by_the_typescript_server_of_each_version() {
    let text = "/** @deprecated use total */\nfunction sum(a: number): number {\n  return a;\n}\n\nexport const s = sum(1);\n\
                interface Options {\n  /** @deprecated */\n  old?: number;\n}\nexport const o: Options = { old: 1 };\n\
                export function total(a: number): number {\n  return a;\n}\nexport const t = total(1);\n";
    // TypeScript 5.9 marks the word `module` of a declaration too: it is no use of a name
    let module = "module Foo {\n  export const x = 1;\n}\nexport const y = Foo.x;\n";
    for typescript in ["5.9.2", "7.0.2"] {
        let p = typescript_project(typescript);
        on_path(&p, "bun", "bun", &pinned("bun"));
        p.file("a.ts", text);
        if typescript == "5.9.2" {
            p.file("b.ts", module);
        }
        p.commit("init");

        let run = p.forge(["check", "--all", "--rules", "typescript/no-deprecated", "--json"]);

        let lines: Vec<(String, u64)> =
            finding_tuples(&run, "typescript/no-deprecated").into_iter().map(|(f, l, _)| (f, l)).collect();
        assert_eq!(lines, [("a.ts".to_owned(), 6), ("a.ts".to_owned(), 11)], "{typescript}: {run:?}");
    }
}

#[test]
fn s06_125_the_language_server_is_the_one_for_the_projects_version() {
    let server_with = |typescript: &str| {
        let p = Project::new();
        p.pack(&Pack::new("t").rule("no-get-year", no_date_method("getYear")));
        p.file(
            "package.json",
            &json!({"name": "app", "private": true, "devDependencies": {"typescript": typescript}}).to_string(),
        );
        p.file("tsconfig.json", r#"{"compilerOptions": {"strict": true, "noEmit": true}}"#);
        p.file(".gitignore", "node_modules/\n").file("a.ts", "export const x = 1;\n");
        // the JavaScript runtime the servers' scripts run on
        on_path(&p, "bun", "bun", &pinned("bun"));
        p.install_npm_tools().commit("init");
        let mut serve = p.serve(["types"]);
        let sock = serve.loaded();
        let mut server = String::new();
        wait_until(10, || {
            let status = ask_socket(&sock, &[r#"{"op":"ping"}"#]).remove(0);
            server = status["status"]["servers"]["tsc"].as_str().unwrap_or_default().to_owned();
            !server.is_empty()
        });
        server
    };

    let servers = ["5.9.2", "7.0.2"].map(server_with);

    // TypeScript 6 and older are served by tsserver, 7 and later by the compiler itself, which names itself so
    assert_eq!(servers, ["tsserver 5.9.2", "typescript-go 7.0.2"]);
}
