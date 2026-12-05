//! 06.114–06.143: servers, through `forge serve types` and its socket protocol (06 Formats, "Type service
//! requests"). The language is Python, served by the bundled ty.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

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
            }}]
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

/// `forge serve types`, running in the background; killed on drop.
struct ServeTypes {
    child: Child,
}

impl ServeTypes {
    fn start(p: &Project) -> Self {
        let mut cmd = Command::new(p.sandbox_bin().join("claude-forge"));
        cmd.args(["serve", "types"])
            .current_dir(p.root())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in p.base_env() {
            cmd.env(k, v);
        }
        cmd.env("CLAUDE_PROJECT_DIR", p.root());
        ServeTypes {
            child: cmd.spawn().expect("forge serve types starts"),
        }
    }

    fn exited_within(&mut self, wait: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < wait {
            if self.child.try_wait().ok().flatten().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for ServeTypes {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The root unit's type service socket, where 06.124 puts it: `<cache>/types/<repo-id>-<unit id>.sock`, or
/// `$TMPDIR/forge-<16 hex>.sock` when that path is longer than 103 bytes.
fn find_socket(p: &Project) -> Option<PathBuf> {
    let id = repo_id(p);
    let in_cache = fs::read_dir(p.cache_root().join("types"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("{id}-")) && n.ends_with(".sock"))
        });
    in_cache.or_else(|| {
        let re = regex::Regex::new(r"^forge-[0-9a-f]{16}\.sock$").expect("test setup");
        fs::read_dir(p.tmp())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| re.is_match(n))
            })
    })
}

/// Waits up to the start wait (60 s, 06.117) for the socket to answer.
fn wait_for_socket(p: &Project) -> PathBuf {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if let Some(sock) = find_socket(p)
            && UnixStream::connect(&sock).is_ok()
        {
            return sock;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("no type service socket answered within 60 s")
}

/// Sends `lines` on one connection and reads one answer line per request.
fn ask(sock: &PathBuf, lines: &[&str]) -> Vec<Value> {
    let stream = UnixStream::connect(sock).expect("the type service accepts");
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .expect("test setup");
    let mut writer = stream.try_clone().expect("test setup");
    let mut reader = BufReader::new(stream);
    lines
        .iter()
        .map(|line| {
            writer.write_all(line.as_bytes()).expect("test setup");
            writer.write_all(b"\n").expect("test setup");
            let mut answer = String::new();
            reader.read_line(&mut answer).expect("one answer line");
            serde_json::from_str(answer.trim())
                .unwrap_or_else(|e| panic!("not JSON ({e}): {answer}"))
        })
        .collect()
}

#[test]
fn s06_119_servers_off_starts_no_server_and_status_says_disabled() {
    let p = typed_project();
    p.env("FORGE_SERVERS", "off");
    p.forge(["apply", "--yes"]).success();

    p.session().session_start("startup");
    let status = p.forge(["status"]);

    assert!(find_socket(&p).is_none(), "no type service was started");
    status.success().stdout_has("disabled");
}

#[test]
fn s06_122_a_server_logs_under_the_state_root_and_writes_nothing_in_the_repository() {
    let p = typed_project();
    let _serve = ServeTypes::start(&p);
    wait_for_socket(&p);

    let logs: Vec<PathBuf> = fs::read_dir(repo_state(&p))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.extension().is_some_and(|x| x == "log"))
        .collect();
    assert!(!logs.is_empty(), "a log under {}", repo_state(&p).display());
    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), "");
}

#[test]
fn s06_124_the_type_service_listens_on_its_units_socket() {
    let p = typed_project();
    let _serve = ServeTypes::start(&p);

    let sock = wait_for_socket(&p);

    let in_cache = p.cache_root().join("types");
    let name = sock
        .file_name()
        .expect("test setup")
        .to_string_lossy()
        .into_owned();
    if sock.starts_with(&in_cache) {
        let re = regex::Regex::new(&format!(r"^{}-[0-9a-f]{{8}}\.sock$", repo_id(&p)))
            .expect("test setup");
        assert!(re.is_match(&name), "{name}");
        assert!(
            sock.display().to_string().len() <= 103,
            "{}",
            sock.display()
        );
    } else {
        let long = format!("{}/{}-00000000.sock", in_cache.display(), repo_id(&p));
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
    let _serve = ServeTypes::start(&p);
    let sock = wait_for_socket(&p);

    let answers = ask(&sock, &["this is not json", r#"{"op":"ping"}"#]);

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
    let mut serve = ServeTypes::start(&p);
    let sock = wait_for_socket(&p);

    let answers = ask(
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
