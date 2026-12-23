//! 06.114–06.143: servers, through `forge serve types` and its socket protocol (06 Formats, "Type service
//! requests"). The language is Python, served by the bundled ty.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use forge_tests::report::{finding_tuples, note_texts};
use forge_tests::serve::ask_socket;
use forge_tests::{Pack, Project, json};

/// A Python project whose active rule asks the type service a code question (an ast-grep `where`).
fn typed_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-str-upper",
        json!({
            "description": "No upper() on strings.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": {
                "rule": {"pattern": "$S.upper()"},
                "where": {"S": {"type": {"name": "str"}}}
            }}],
            "tests": {
                "match": [{"files": {"app.py": "x = 'a'.upper()\n"}}],
                "no_match": [{"files": {"app.py": "x = 1\n"}}]
            }
        }),
    ));
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    p.file("app.py", "x = 'a'.upper()\n");
    p.commit("init");
    p
}

#[test]
fn s06_123_b_a_type_server_whose_package_is_not_installed_says_so_once_for_its_rules() {
    // the lock gives TypeScript's version; nothing is installed here
    let p = Project::new();
    let typed = |name: &str| {
        json!({
            "description": format!("No {name}() on strings."),
            "scope": {"language": "typescript"},
            "enforce": [{"ast-grep": {"rule": {"pattern": format!("$S.{name}()")}, "where": {"S": {"type": {"name": "string"}}}}}],
            "tests": {"match": [{"files": {"a.ts": format!("export const x = 'a'.{name}();\n")}}], "no_match": [{"files": {"a.ts": "export const x = 1;\n"}}]}
        })
    };
    p.pack(&Pack::new("t").rule("no-upper", typed("toUpperCase")).rule("no-lower", typed("toLowerCase")));
    p.file("package.json", r#"{"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}"#);
    p.file(
        "package-lock.json",
        r#"{"name": "app", "version": "0.0.0", "lockfileVersion": 3, "requires": true, "packages": {"": {"name": "app", "version": "0.0.0", "devDependencies": {"typescript": "7.0.2"}}, "node_modules/typescript": {"version": "7.0.2", "dev": true}}}"#,
    );
    p.file("tsconfig.json", r#"{"compilerOptions": {"strict": true, "noEmit": true}}"#);
    p.file("a.ts", "export const x = 'a'.toUpperCase();\nexport const y = 'a'.toLowerCase();\n");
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
        typed[0].contains("node_modules/typescript") && typed[0].contains("checked: t/no-lower, t/no-upper"),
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

/// The repository's type service sockets, in the cache or, for a path too long, in the test's temporary directory
/// (06.124).
fn type_sockets(p: &Project) -> Vec<PathBuf> {
    let own = format!("{}.sock", p.repo_id());
    let in_cache = fs::read_dir(p.cache_root().join("types")).into_iter().flatten().flatten().map(|e| e.path());
    let in_tmp = fs::read_dir(p.tmp()).into_iter().flatten().flatten().map(|e| e.path());
    let mut all: Vec<PathBuf> = in_cache
        .filter(|f| f.file_name().and_then(|n| n.to_str()) == Some(own.as_str()))
        .chain(in_tmp.filter(|f| f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("forge-"))))
        .filter(|f| f.extension().is_some_and(|x| x == "sock"))
        .collect();
    all.sort();
    all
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
        p.file(&format!("pkgs/{m}/pyproject.toml"), &format!("[project]\nname = \"{m}\"\nversion = \"0\"\n"));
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

    let sockets = type_sockets(&p);
    assert_eq!(sockets.len(), 1, "one service for the repository: {sockets:?}");
    // the root and both members run ty in the workspace's one environment: one instance, on the root's folder
    // the instances start side by side: ruff's may be up before ty's
    let mut servers = Vec::new();
    forge_tests::files::wait_until(30, || {
        servers = running_servers(&sockets[0]);
        servers.iter().any(|s| s.starts_with("python"))
    });
    let tys: Vec<&String> = servers.iter().filter(|s| s.starts_with("python")).collect();
    assert_eq!(tys, ["python"], "{servers:?}");
}

#[test]
fn s06_124_e_projects_of_their_own_each_run_ty_and_the_repository_runs_one_ruff() {
    // two projects with environments of their own: ty runs once for each, on its folder; ruff, which finds each
    // file's configuration itself, runs once for the repository (`root: repository`)
    let p = typed_project();
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/pyproject.toml"), &format!("[project]\nname = \"{unit}\"\nversion = \"0\"\n"));
        p.file(&format!("{unit}/app.py"), "x = 'a'.upper()\n");
    }
    p.commit("two projects");
    p.apply();

    p.session().session_start("startup");

    let sockets = type_sockets(&p);
    assert_eq!(sockets.len(), 1, "one service for the repository: {sockets:?}");
    let mut servers = Vec::new();
    forge_tests::files::wait_until(60, || {
        servers = running_servers(&sockets[0]);
        servers.iter().filter(|s| s.starts_with("python")).count() == 3 && servers.iter().any(|s| s == "ruff")
    });
    assert_eq!(servers, ["python", "python (a)", "python (b)", "ruff"], "{servers:?}");
}

#[test]
fn s06_126_b_a_check_leaves_no_type_service_running_that_no_session_uses() {
    let p = workspace_project();

    p.check_all();

    let services = type_sockets(&p);
    let answering = |s: &PathBuf| std::os::unix::net::UnixStream::connect(s).is_ok();
    // the service stops once the check leaves; its socket goes with it
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while services.iter().any(answering) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(!services.iter().any(answering), "{services:?}");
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
    p.pack(&Pack::new("t").rule("waits", forge_tests::gg::shell_rule("lint", &forge_tests::gg::or_broken(&action))));
    p.file("a.txt", "ok\n");
    p.commit("init");

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&started, 120);
    let sockets = type_sockets(&p);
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
    let started = p.sandbox().join("started");
    let writing = p.sandbox().join("started.tmp");
    // a rule whose action says it started, then waits: the check is killed meanwhile
    let action = format!("echo $$ > {w} && mv {w} {s} && exec sleep 300", w = writing.display(), s = started.display());
    p.pack(&Pack::new("slow").rule("waits", forge_tests::gg::shell_rule("lint", &forge_tests::gg::or_broken(&action))));
    p.apply();

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&started, 120);
    let services = type_sockets(&p);
    assert!(!services.is_empty(), "the check started its type service");
    running.signal(forge_tests::Signal::Kill);
    let _ = running.finish_within(Duration::from_secs(30));

    let answering = |s: &PathBuf| std::os::unix::net::UnixStream::connect(s).is_ok();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while services.iter().any(answering) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(!services.iter().any(answering), "{services:?}");
    let pid: u32 = fs::read_to_string(&started).unwrap_or_default().trim().parse().unwrap_or_default();
    // SIGKILL leaves Forge no moment to stop its action: the test stops it
    forge_tests::process::send_signal(pid, forge_tests::Signal::Kill);
}

#[test]
fn s06_126_c_a_check_leaves_running_a_type_service_a_session_uses() {
    let p = workspace_project();
    p.session().session_start("startup");

    p.check_all();

    let services = type_sockets(&p);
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

#[test]
fn s06_128_a_file_that_is_gone_is_closed_so_no_question_sees_it_any_more() {
    let p = typed_project();
    p.file("lib.py", "def f() -> int:\n    return 1\n").file("b.py", "from lib import f\n\nx = f()\n").commit("lib");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let errors = |path: &str| format!(r#"{{"op":"diagnostics","lang":"python","files":[{{"path":"{path}"}}]}}"#);
    // the question shows lib.py to the server
    let before = ask_socket(&sock, &[&errors("lib.py"), &errors("b.py")]);
    assert_eq!(before[1]["diagnostics"], json!([]), "{before:#?}");

    fs::remove_file(p.path("lib.py")).expect("lib.py goes");
    let after = ask_socket(&sock, &[r#"{"op":"changed","paths":["lib.py"]}"#, &errors("b.py")]);

    assert_eq!(after[1]["diagnostics"][0]["code"], "import-not-found", "{after:#?}");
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

/// A project whose active rule runs ty's `typecheck`, an operation ty's server serves (06.155), over `files`.
fn served_project(files: &[(&str, &str)]) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("types", forge_tests::fixtures::ty_rule()));
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    for (path, text) in files {
        p.file(path, text);
    }
    p.commit("init");
    p
}

#[test]
fn s06_155_a_the_service_answers_every_files_diagnostics_with_files_read_as_other_texts() {
    let p =
        served_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let broken = r#"{"op":"served","slot":"python","by":"ty server","asked":{"overlay":[{"path":"a.py","text":"def f() -> str:\n    return ''\n"}]}}"#;
    let plain = r#"{"op":"served","slot":"python","by":"ty server"}"#;

    let answers = ask_socket(&sock, &[broken, plain]);

    let of = |a: &serde_json::Value| -> Vec<String> {
        a["served"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|f| {
                let path = f["path"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
                f["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(move |d| format!("{path} {}", d["code"].as_str().unwrap_or_default()))
            })
            .collect()
    };
    assert_eq!(of(&answers[0]), ["b.py invalid-assignment"], "{answers:#?}");
    assert!(of(&answers[1]).is_empty(), "the files are as they are again after: {answers:#?}");
}

#[test]
fn s06_155_c_the_server_and_the_command_line_give_the_same_findings_levels_included() {
    let p = served_project(&[(
        "a.py",
        "x: int = \"one\"\n\ndef f() -> int:\n    return \"s\"\n\ndef g() -> None:\n    unused = 1\n",
    )]);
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

/// A rule running ruff's `lint` on the whole project (`ruff check .`) or on the files given.
fn ruff_lint_rule() -> serde_json::Value {
    json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "ruff", "op": "lint", "args": ["."]},
            "files": {"tool": "ruff", "op": "lint"}}}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]},
    })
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
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    p.file("a.py", "X = 1\n").file("b.py", "Y = 2\n").commit("init");
    p.apply();
    p.commit("apply");
    p
}

#[test]
fn s06_155_b_a_run_given_files_asks_its_server_of_those_files_beside_the_type_checker_s() {
    let p = ruff_project(&[]);
    p.file("a.py", "import os\n").file("b.py", "import sys\n").stage(&["b.py"]);

    let run = p.check_changed();

    let found: Vec<(String, u64, String)> = finding_tuples(&run, "t/lint");
    assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["b.py"], "{run:?}");
    assert!(found[0].2.contains("`sys` imported but unused"), "{run:?}");
}

#[test]
fn s06_155_d_a_whole_run_given_its_folder_asks_its_server_of_the_files_the_tool_names() {
    // the rule's whole run is `ruff check .`: the path selects the files, the server answers them
    let p = ruff_project(&[]);
    p.file("a.py", "import os\n").commit("unused import");
    let log = p.tmp().join("forge-debug.log");
    p.env("FORGE_DEBUG", &log.display().to_string());

    let run = p.check_all();

    let found = finding_tuples(&run, "t/lint");
    assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["a.py"], "{run:?}");
    assert!(found[0].2.contains("`os` imported but unused"), "{run:?}");
    let text = fs::read_to_string(&log).unwrap_or_default();
    let lint_runs: Vec<&str> =
        text.lines().filter(|l| l.contains("\"ran\"") && l.contains("\"--no-fix\",\"--output-format\"")).collect();
    assert!(lint_runs.is_empty(), "ruff check ran beside its server: {lint_runs:?}");
}

#[test]
fn s06_155_e_an_option_given_to_an_operation_its_server_answers_is_refused_at_load() {
    let p = Project::new();
    let lint = json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "ruff", "op": "lint", "args": [".", "--select", "F"]}}}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]},
    });
    p.pack(&Pack::new("t").rule("lint", lint));

    let issue = p.assert_refused_at("t/rules/lint.yaml", "/enforce/0/run/whole/args/1");

    assert!(issue["message"].as_str().is_some_and(|m| m.contains("takes no option (--select)")), "{issue:?}");
}

#[test]
fn s06_51_a_a_shell_command_naming_an_operation_its_server_answers_is_refused_at_load() {
    let p = Project::new();
    let lint = json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"shell": "{op:ruff/lint} .", "tools": ["ruff"]}}}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]},
    });
    p.pack(&Pack::new("t").rule("lint", lint));

    let issue = p.assert_refused_at("t/rules/lint.yaml", "/enforce/0/run/whole/shell");

    assert!(issue["message"].as_str().is_some_and(|m| m.contains("{op:ruff/lint}")), "{issue:?}");
}

#[test]
fn s06_126_e_a_check_of_a_tool_enforcement_alone_starts_the_server_of_the_run_it_is_lent() {
    // t/ruff switches S307 on and runs the ruff run t/lint lends it (04.43): checked alone, its unit's service starts
    // and ruff's server answers it
    let p = ruff_project(&[("ruff", super::support::ruff_rule(&["S307"], json!({})))]);
    p.file("calc.py", "def run(text):\n    return eval(text)\n").commit("calc");
    let log = p.tmp().join("forge-debug.log");
    p.env("FORGE_DEBUG", &log.display().to_string());

    let run = p.forge(["check", "--all", "--json", "--rules", "t/ruff"]);

    let found = finding_tuples(&run, "t/ruff");
    assert_eq!(found.iter().map(|f| (f.0.as_str(), f.1)).collect::<Vec<_>>(), [("calc.py", 2)], "{run:?}");
    let text = fs::read_to_string(&log).unwrap_or_default();
    let lint_runs: Vec<&str> =
        text.lines().filter(|l| l.contains("\"ran\"") && l.contains("\"--no-fix\",\"--output-format\"")).collect();
    assert!(lint_runs.is_empty(), "ruff check ran, no server was started for it: {lint_runs:?}");
}

#[test]
fn s06_155_f_formatting_is_asked_of_the_server() {
    // python/format: the whole run checks every file's formatting (format-check), a commit run formats the staged
    // files (format-files) and the base copies it compares with (format_stdin); ruff's server formats each text
    let p = ruff_project(&[]);
    p.file("b.py", "Y=2\n").commit("unformatted");
    let log = p.tmp().join("forge-debug.log");
    p.env("FORGE_DEBUG", &log.display().to_string());

    let all = p.check_all();
    p.file("b.py", "Y=3\n").file("c.py", "Z = 3\n").stage(&["b.py", "c.py"]);
    let changed = p.check_changed();

    assert_eq!(all.finding_paths("python/format"), ["b.py"], "{all:?}");
    assert!(note_texts(&changed, "not-enforced").iter().any(|n| n == "ok: only warnings"), "{changed:?}");
    let text = fs::read_to_string(&log).unwrap_or_default();
    let formats: Vec<&str> =
        text.lines().filter(|l| l.contains("\"ran\"") && l.contains("\"args\":[\"format\"")).collect();
    assert!(formats.is_empty(), "ruff format ran beside its server: {formats:?}");
}

#[test]
fn s06_155_g_a_file_s_formatting_is_its_text_as_the_server_formats_it() {
    // the server's edits applied give what `ruff format` writes; a formatted file gives no text
    let p = ruff_project(&[]);
    p.file("b.py", "x={'é':\"😀\",  'b':1}\ny=   2\n").commit("b");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let ask = r#"{"op":"served","slot":"ruff","by":"ruff server","asked":{"ask":"textDocument/formatting","files":["b.py","a.py"]}}"#;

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
    p.file(".forge/personal/tools/ruff.toml", "extend = \"../../../ruff.toml\"\n[lint]\nextend-select = [\"N801\"]\n");
    p.file("b.py", "class bad:\n    pass\n").stage(&["b.py"]);

    let run = p.check_changed();

    let messages: Vec<String> = finding_tuples(&run, "t/lint").into_iter().map(|f| f.2).collect();
    assert!(messages.iter().any(|m| m.contains("CapWords")), "the personal layer's N801 is found: {run:?}");
}

#[test]
fn s06_156_a_an_unchanged_file_a_change_breaks_is_found_against_the_base_its_server_is_shown() {
    let p =
        served_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    p.file("a.py", "def f() -> str:\n    return ''\n").stage(&["a.py"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at("t/types", "b.py");
}

#[test]
fn s06_156_b_a_file_the_change_deletes_runs_at_a_copy_of_the_base_tree() {
    let p =
        served_project(&[("a.py", "def f() -> int:\n    return 1\n"), ("b.py", "from a import f\n\nx: int = f()\n")]);
    p.remove("a.py").stage(&["a.py"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at("t/types", "b.py");
}

#[test]
fn s06_156_c_what_an_unchanged_file_already_had_is_not_the_changes() {
    let p = served_project(&[("old.py", "x: int = \"a\"\n"), ("app.py", "y = 1\n")]);
    p.file("app.py", "y = 2\n").stage(&["app.py"]);

    let run = p.check_changed();

    run.success().no_finding("t/types");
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
    lsp.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "python", "version": 1, "text": "x: int = 'a'\n"}}),
    );
    let report = lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    assert!(init["result"]["capabilities"].is_object(), "{init}");
    let codes: Vec<&str> =
        report["result"]["items"].as_array().into_iter().flatten().filter_map(|d| d["code"].as_str()).collect();
    assert!(codes.contains(&"invalid-assignment"), "the text in memory is checked: {report}");
    assert!(serve.running().is_running(), "the running type service served it");
    let status = ask_socket(&sock, &[r#"{"op": "ping"}"#]);
    let servers = status[0]["status"]["servers"].as_object().cloned().unwrap_or_default();
    let ty = servers.values().filter(|v| v.as_str().is_some_and(|v| v.starts_with("ty "))).count();
    assert_eq!(ty, 1, "one ty: {servers:?}");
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
    lsp.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "python", "version": 1, "text": "x: int = 'a'\n"}}),
    );
    lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    ask_socket(&sock, &[r#"{"op": "restart"}"#]);
    let report = lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri}}), 60);

    let codes: Vec<&str> =
        report["result"]["items"].as_array().into_iter().flatten().filter_map(|d| d["code"].as_str()).collect();
    assert!(codes.contains(&"invalid-assignment"), "the open text, not the file on disk: {report}");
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
    let p = served_project(&[("a.py", "x: int = 1\n")]);
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();
    let ask = r#"{"op":"served","slot":"python","by":"ty server"}"#;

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
    p.pack(&Pack::new("t").rule(
        "no-str-upper",
        json!({
            "description": "No upper() on strings.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": {"rule": {"pattern": "$S.upper()"}, "where": {"S": {"type": {"name": "str"}}}}}],
            "tests": {"match": [{"files": {"app.py": "x = 'a'.upper()\n"}}], "no_match": [{"files": {"app.py": "x = 1\n"}}]}
        }),
    ));
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/pyproject.toml"), &format!("[project]\nname = \"{unit}\"\nversion = \"0\"\n"));
        p.file(&format!("{unit}/app.py"), "x = 'a'.upper()\n");
    }
    p.commit("init");

    let mut serve = p.serve(["types"]);
    serve.loaded();
    let logs = p.state_root().join(p.repo_id());
    let mut log = String::new();
    let indexed = forge_tests::files::wait_until(30, || {
        log = fs::read_dir(&logs)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("types"))
            .map(|e| fs::read_to_string(e.path()).unwrap_or_default())
            .collect();
        log.matches("Indexed ").count() == 2
    });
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
    let ask =
        |matches: Vec<serde_json::Value>| json!({"op": "types", "lang": "python", "matches": matches}).to_string();
    let answered = || ask_socket(&sock, &[r#"{"op": "ping"}"#])[0]["status"]["answered"].as_u64().unwrap_or_default();
    assert_eq!(ask_socket(&sock, &[&ask(vec![one("m0.py", 0)])])[0]["verdicts"][0]["verdict"], "holds");
    let before = answered();

    // every file's 100 matches asked, and the asker leaves at once
    let all = (0..files).flat_map(|i| (0..100).map(move |n| (i, n))).map(|(i, n)| one(&format!("m{i}.py"), n));
    let mut left = UnixStream::connect(&sock).expect("the service accepts a connection");
    left.write_all(format!("{}\n", ask(all.collect())).as_bytes()).expect("the question is sent");
    std::thread::sleep(Duration::from_millis(300));
    drop(left);

    std::thread::sleep(Duration::from_secs(1));
    let stopped = answered() - before;
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(answered() - before, stopped, "the service kept answering a question nobody waits for");
    assert!(stopped < files as u64, "every file was answered: {stopped}");
    let t = std::time::Instant::now();
    assert_eq!(ask_socket(&sock, &[&ask(vec![one("m1.py", 0)])])[0]["verdicts"][0]["verdict"], "holds");
    assert!(t.elapsed() < Duration::from_secs(2), "the next question waited {:?}", t.elapsed());
    serve.stop();
}

#[test]
fn s06_163_a_an_expression_python_cannot_bind_in_place_is_asked_through_a_probe_name() {
    // a comprehension's iterable and an annotation's argument: no assignment expression there; both are Boxes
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
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    p.file(
        "app.py",
        "from typing import Annotated\n\n\nclass Box:\n    def __iter__(self):\n        return iter([1])\n\n\n\
         def make() -> Box:\n    return Box()\n\n\nxs = [a for a in make()]\n\n\n\
         def f(x: Annotated[int, make()]) -> None: ...\n",
    );
    p.commit("init");

    let run = p.check_all();

    assert!(!run.stdout.contains("not an expression"), "{}", run.stdout);
    let lines: Vec<u64> = run.findings_of("t/no-box").iter().filter_map(|f| f["line"].as_u64()).collect();
    assert_eq!(lines, [10, 13, 16], "{}", run.stdout);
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
        let q = json!({"op": "types", "lang": "python", "matches": matches}).to_string();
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
    // 300 comprehension iterables in one file against 300 plain calls: the syntax errors their in-place bindings
    // add say which they are, in one round trip, not one each
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    let head =
        "class Box:\n    def __iter__(self):\n        return iter([1])\n\n\ndef make() -> Box:\n    return Box()\n\n\n";
    let lines = |line: &str| format!("{head}{}", line.repeat(300));
    p.file("plain.py", &lines("x = make()\n"));
    p.file("iterated.py", &lines("x = [a for a in make()]\n"));
    p.commit("init");
    let mut serve = p.serve(["types"]);
    let sock = serve.loaded();
    let ask = |file: &str, line: &str| {
        let at = line.find("make()").expect("a call");
        let matches: Vec<serde_json::Value> = (0..300)
            .map(|n| {
                let start = head.len() + n * line.len() + at;
                json!({"file": file, "rule": "t/no-box", "line": n + 10,
                       "bindings": {"C": {"start": start, "end": start + 6, "text": "make()"}},
                       "where": {"C": {"type": {"name": "Box"}}}})
            })
            .collect();
        let q = json!({"op": "types", "lang": "python", "matches": matches}).to_string();
        let t = std::time::Instant::now();
        let answer = ask_socket(&sock, &[&q]).remove(0);
        (answer, t.elapsed())
    };

    let (_, plain) = ask("plain.py", "x = make()\n");
    let (answer, iterated) = ask("iterated.py", "x = [a for a in make()]\n");
    serve.stop();

    let verdicts = answer["verdicts"].as_array().cloned().unwrap_or_default();
    assert_eq!(verdicts.len(), 300, "{answer}");
    assert!(verdicts.iter().all(|v| v["verdict"] == "holds"), "{answer}");
    assert!(iterated < plain * 4, "300 comprehension iterables took {iterated:?}, 300 plain calls {plain:?}");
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
    p.commit("two projects");
    p.apply();
    p.commit("forge");
    p.session().session_start("startup");
    let sock = p.types_socket().expect("the session started the type service");
    forge_tests::files::wait_until(60, || running_servers(&sock).iter().any(|s| s == "ruff"));
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/app.py"), "import os\n\nx = 1\n").stage(&[&format!("{unit}/app.py")]);
    }

    let run = p.check_changed();

    assert_eq!(run.finding_paths("python/lint"), ["a/app.py"], "{run:?}");
    let log = fs::read_to_string(p.repo_state().join("types.log")).unwrap_or_default();
    assert!(log.contains("ruff served by ruff server"), "ruff was not asked through its server:\n{log}");
}
