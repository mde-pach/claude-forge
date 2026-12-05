//! 06.114–06.143: servers, through `forge serve types` and its socket protocol (06 Formats, "Type service
//! requests"). The language is Python, served by the bundled ty.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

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
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n",
    );
    p.file("app.py", "x = 'a'.upper()\n");
    p.commit("init");
    p
}

#[test]
fn s06_119_servers_off_starts_no_server_and_status_says_disabled() {
    let p = typed_project();
    p.env("FORGE_SERVERS", "off");
    p.forge(["apply", "--yes"]).success();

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

#[test]
fn s06_124_the_type_service_listens_on_its_units_socket() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);

    let sock = serve.types_socket();

    let in_cache = p.cache_root().join("types");
    let name = sock
        .file_name()
        .expect("test setup")
        .to_string_lossy()
        .into_owned();
    if sock.starts_with(&in_cache) {
        let re = regex::Regex::new(&format!(r"^{}-[0-9a-f]{{8}}\.sock$", p.repo_id()))
            .expect("test setup");
        assert!(re.is_match(&name), "{name}");
        assert!(
            sock.display().to_string().len() <= 103,
            "{}",
            sock.display()
        );
    } else {
        let long = format!("{}/{}-00000000.sock", in_cache.display(), p.repo_id());
        assert!(
            long.len() > 103,
            "the cache path fits, yet the socket is {}",
            sock.display()
        );
        assert!(sock.starts_with(p.tmp()), "{}", sock.display());
    }
}

#[test]
fn s06_127_the_type_service_answers_one_json_line_per_request() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();

    let answers = ask_socket(&sock, &["this is not json", r#"{"op":"ping"}"#]);

    assert!(
        answers[0]["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("unreadable request: ")),
        "{answers:#?}"
    );
    assert!(answers[1].to_string().contains("pid"), "{answers:#?}");
}

#[test]
fn s06_129_the_last_session_to_leave_stops_the_type_service() {
    let p = typed_project();
    let mut serve = p.serve(["types"]);
    let sock = serve.types_socket();

    let answers = ask_socket(
        &sock,
        &[
            r#"{"op":"register","session":"test-session-a"}"#,
            r#"{"op":"unregister","session":"test-session-a"}"#,
        ],
    );

    assert_eq!(answers[1]["stopping"], true, "{answers:#?}");
    assert!(
        serve.exited_within(Duration::from_secs(30)),
        "the service exits"
    );
}
