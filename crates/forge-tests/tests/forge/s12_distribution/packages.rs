//! 12 "npm and PyPI" (12.15, 12.16, 12.18, 12.19): the packages as their builders lay them out, around a stand-in
//! binary that prints its arguments and its input.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use forge_tests::Project;
use forge_tests::paths::{machine_path, workspace_root};
use forge_tests::release::archive;
use serde_json::{Value, json};

use super::*;

const BINARY: &str = "#!/bin/sh\necho \"ran $*\"\ncat\nexit 7\n";

const TARGETS: [(&str, &str, &str); 4] = [
    ("aarch64-apple-darwin", "darwin", "arm64"),
    ("x86_64-apple-darwin", "darwin", "x64"),
    ("aarch64-unknown-linux-musl", "linux", "arm64"),
    ("x86_64-unknown-linux-musl", "linux", "x64"),
];

fn node(p: &Project, args: &[&str]) -> Run {
    let args: Vec<&str> = ["node"].iter().chain(args).copied().collect();
    p.program("/usr/bin/env").args(args).env("PATH", machine_path()).stdin("typed\n").run()
}

/// The packages `npm/stage.mjs` builds from a release's archives, laid out as npm installs them: the scope's
/// directory.
fn npm_installed(p: &Project) -> PathBuf {
    let payload = p.sandbox().join("payload");
    fs::write(&payload, BINARY).expect("payload");
    let dist = p.sandbox().join("dist");
    for (triple, ..) in TARGETS {
        archive(p, &dist, ("9.9.9", triple), &payload);
    }
    let out = p.sandbox().join("out");
    let stage = workspace_root().join("npm/stage.mjs");
    node(p, &[&stage.display().to_string(), "9.9.9", &dist.display().to_string(), &out.display().to_string()])
        .success();
    let scope = p.sandbox().join("node_modules/@maximedepachtere");
    fs::create_dir_all(&scope).expect("scope");
    fs::rename(out.join("claude-forge"), scope.join("claude-forge")).expect("main package");
    for (_, os, cpu) in TARGETS {
        fs::rename(out.join(format!("{os}-{cpu}")), scope.join(format!("claude-forge-{os}-{cpu}"))).expect("package");
    }
    scope
}

fn manifest(package: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(package.join("package.json")).expect("package.json")).expect("JSON")
}

#[test]
fn s12_15_the_npm_commands_run_the_platform_packages_binary() {
    let p = Project::without_git();
    let scope = npm_installed(&p);
    let main = manifest(&scope.join("claude-forge"));
    for (_, os, cpu) in TARGETS {
        let package = manifest(&scope.join(format!("claude-forge-{os}-{cpu}")));
        assert_eq!((&package["os"], &package["cpu"]), (&json!([os]), &json!([cpu])));
        assert_eq!(main["optionalDependencies"][format!("@maximedepachtere/claude-forge-{os}-{cpu}")], "9.9.9");
    }
    for name in ["claude-forge", "forge"] {
        let script = scope.join("claude-forge").join(main["bin"][name].as_str().expect("a command"));
        let run = node(&p, &[&script.display().to_string(), "check", "--all"]);
        run.exit(7);
        assert_eq!(run.stdout, "ran check --all\ntyped\n");
    }
}

#[test]
fn s12_16_an_npm_install_without_its_platform_package_names_the_fix() {
    let p = Project::without_git();
    let scope = npm_installed(&p);
    for (_, os, cpu) in TARGETS {
        fs::remove_dir_all(scope.join(format!("claude-forge-{os}-{cpu}"))).expect("omitted");
    }
    let run = node(&p, &[&scope.join("claude-forge/bin/claude-forge.js").display().to_string(), "status"]);
    run.exit(1).stderr_has("optional dependencies").stderr_has("install.sh | sh");
    assert_eq!(run.stderr.lines().count(), 1, "{run:?}");
}

#[test]
fn s12_18_the_wheels_forge_runs_the_claude_forge_beside_it() {
    let p = Project::without_git();
    // The wheel's scripts in the tool's environment, linked onto the PATH one by one, as uv and pipx do.
    let (env, bin) = (p.sandbox().join("tools/claude-forge/bin"), p.sandbox().join("on-path"));
    fs::create_dir_all(&env).expect("env");
    fs::create_dir_all(&bin).expect("bin");
    fs::write(env.join("claude-forge"), BINARY).expect("binary");
    fs::copy(workspace_root().join("python/claude_forge.data/scripts/forge"), env.join("forge")).expect("forge");
    for name in ["claude-forge", "forge"] {
        fs::set_permissions(env.join(name), fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    symlink(env.join("forge"), bin.join("forge")).expect("link");
    let run = p.program(bin.join("forge")).args(["check", "a b"]).stdin("typed\n").run();
    run.exit(7);
    assert_eq!(run.stdout, "ran check a b\ntyped\n");
}

#[test]
fn s12_15_b_a_signal_to_the_npm_command_reaches_the_binary() {
    use forge_tests::Signal;
    use forge_tests::process::{process_alive, send_signal};
    let p = Project::without_git();
    let scope = npm_installed(&p);
    let (os, cpu) = TARGETS.iter().find(|(t, ..)| *t == triple()).map(|(_, o, c)| (o, c)).expect("a target");
    let at = p.sandbox().join("pid");
    let binary = scope.join(format!("claude-forge-{os}-{cpu}/bin/claude-forge"));
    let script = scope.join("claude-forge/bin/claude-forge.js").display().to_string();
    for (signal, ends, code) in [
        // the binary's own answer to the signal is the command's
        (Signal::Term, "trap 'exit 9' TERM; while :; do sleep 0.1; done", 9),
        (Signal::Int, "exec sleep 60", 130),
        (Signal::Hup, "exec sleep 60", 129),
    ] {
        // the trap is set before the test hears of the process
        let (trap, waits) = ends.split_once("; ").unwrap_or(("", ends));
        fs::write(&binary, format!("#!/bin/sh\n{trap}\necho $$ > {}\n{waits}\n", at.display())).expect("binary");
        let mut running = p.program("/usr/bin/env").args(["node", &script]).env("PATH", machine_path()).spawn();
        running.wait_for("the binary starting", 30, || fs::read_to_string(&at).is_ok_and(|t| t.ends_with('\n')));
        let pid: u32 = fs::read_to_string(&at).expect("pid").trim().parse().expect("a pid");
        running.signal(signal);
        let ended = running.exited_within(std::time::Duration::from_secs(10));
        let alive = process_alive(pid);
        if alive {
            send_signal(pid, Signal::Kill);
        }
        assert!(ended && !alive, "SIG{}: the binary is left running", signal.name());
        running.finish().exit(code);
        fs::remove_file(&at).expect("pid");
    }
}
