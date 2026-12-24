//! 12 "The cache, state and config roots": 12.41–12.49.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::Project;

use super::*;

/// Applies `p` with `envs` over its environment; the machine record shows where the state root is.
fn apply_with(p: &Project, envs: &[(&str, &str)], remove: &[&str]) -> Run {
    let mut cmd = p.forge_cmd().args(["apply", "--yes"]);
    for (k, v) in envs {
        cmd = cmd.env(k, *v);
    }
    for k in remove {
        cmd = cmd.env_remove(k);
    }
    cmd.run()
}

fn project() -> Project {
    let p = Project::new();
    p.file("README.txt", "x\n").pack(&todo_pack()).commit("init");
    p
}

#[test]
fn s12_41_the_cache_root() {
    let p = project();
    let home = p.sandbox().join("forge-home");
    apply_with(&p, &[("FORGE_HOME", &home.display().to_string())], &[]).success();
    // Witness: the tools apply provisions, the cache root's `tools/` (12 Formats).
    assert!(home.join("tools").is_dir(), "the tool cache is not under FORGE_HOME");

    let p = project();
    apply_with(&p, &[], &["XDG_CACHE_HOME"]).success();
    assert!(p.home().join(".cache/forge/tools").is_dir(), "the tool cache is not under ~/.cache/forge");
}

#[test]
fn s12_42_the_state_root() {
    let p = project();
    let home = p.sandbox().join("forge-home");
    apply_with(&p, &[("FORGE_HOME", &home.display().to_string())], &[]).success();
    assert!(p.machine_record_under(&home.join("state")).is_file());

    let p = project();
    p.apply();
    assert!(p.machine_record_under(&p.state_root()).is_file());

    let p = project();
    apply_with(&p, &[], &["XDG_STATE_HOME"]).success();
    assert!(p.machine_record_under(&p.home().join(".local/state/forge")).is_file());
}

#[test]
fn s12_43_relative_values_are_ignored_and_no_root_fails() {
    let p = project();
    apply_with(&p, &[("XDG_STATE_HOME", "relative/state"), ("FORGE_HOME", "")], &[]).success();
    assert!(p.machine_record_under(&p.home().join(".local/state/forge")).is_file());
    p.assert_absent("relative");

    let p = project();
    let none: &[&str] = &["HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "FORGE_HOME"];
    let run = apply_with(&p, &[], none);
    run.exit(2);
    assert_eq!(run.stderr, "forge: cannot find a home directory: set HOME or FORGE_HOME to an absolute path\n");
    let mut hook = p.forge_cmd().args(["hook", "pre-tool"]).stdin("{}");
    for k in none {
        hook = hook.env_remove(k);
    }
    let hook = hook.run();
    hook.success().stdout_empty().stderr_empty();
}

#[test]
fn s12_43_b_the_user_level_without_claude_codes_directory_says_so() {
    let p = project();
    for args in [&["status", "--user"][..], &["apply", "--user", "--yes"]] {
        let mut cmd =
            p.forge_cmd().args(args.iter().copied()).env("FORGE_HOME", p.tmp().join("forge").to_string_lossy());
        for k in ["HOME", "CLAUDE_CONFIG_DIR"] {
            cmd = cmd.env_remove(k);
        }
        let run = cmd.run();
        run.exit(2);
        let want = "forge: cannot find Claude Code's directory: set HOME or CLAUDE_CONFIG_DIR to an absolute path";
        assert_eq!(run.stderr.lines().last(), Some(want), "{args:?}");
    }
}

#[test]
fn s12_44_what_forge_writes_under_the_state_root_is_private() {
    let p = project();
    p.apply();
    let s = p.session();
    s.session_start("startup");
    s.prompt("write");
    s.write_through("a.txt", "TODO\n");
    p.with_broken_index(|| s.stop());
    let mut seen = Vec::new();
    let mut dirs = vec![p.state_root()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).expect("a state directory").flatten() {
            let meta = entry.metadata().expect("metadata");
            let mode = meta.permissions().mode() & 0o777;
            let path = entry.path();
            if meta.is_dir() {
                assert_eq!(mode, 0o700, "{} has mode {mode:o}", path.display());
                dirs.push(path);
            } else {
                assert!(mode == 0o600 || mode == 0o700, "{} has mode {mode:o}", path.display());
                seen.push(path);
            }
        }
    }
    for name in ["record.toml", "hooks.json", ".hooks.json.lock", "turn.json"] {
        assert!(seen.iter().any(|f| f.ends_with(name)), "no {name} under the state root: {seen:#?}");
    }
}

#[test]
fn s12_45_state_lives_under_the_physical_paths_repo_id() {
    let a = project();
    a.apply();
    assert!(a.machine_record_under(&a.state_root()).is_file());
    let id = a.repo_id();
    assert_eq!(id.len(), 16);
    assert!(id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));

    let link = a.sandbox().join("repo-link");
    std::os::unix::fs::symlink(a.root(), &link).expect("link");
    a.forge_cmd().args(["status"]).in_dir(&link).run().success();
    let dirs: Vec<String> = fs::read_dir(a.state_root())
        .expect("state")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.len() == 16 && n.chars().all(|c| c.is_ascii_hexdigit()))
        .collect();
    assert_eq!(dirs, vec![id], "a symlinked path got its own state");

    let b = project();
    b.apply();
    assert_ne!(b.repo_id(), a.repo_id());
    assert!(b.machine_record_under(&b.state_root()).is_file());
}

#[test]
fn s12_46_outside_path_components_cannot_leave_their_directory() {
    let p = pinned("0.0.1");
    pin_version(&p, "../../escape");
    write_launcher_stub(&p.cache_root().join("escape"));
    let run = p.forge(["status"]);
    assert!(!run.stdout.starts_with("launched"), "{run:?}");

    let s = p.session().unattended().with_id("../../up");
    s.prompt("go");
    assert!(p.session_store("______up").is_dir(), "no store of the session");
    assert!(!p.state_root().join("up").exists() && !p.sandbox().join("up").exists());
}

#[test]
fn s12_47_the_read_only_tool_cache_is_looked_up_first_and_never_written() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let ro = p.sandbox().join("ro-cache");
    write_launcher_stub(&ro.join("bin/forge-0.0.1"));
    let before = tree(&ro, &[]);
    let run = p.forge_cmd().args(["status"]).env("FORGE_TOOL_CACHE", ro.display().to_string()).run();
    assert!(run.stdout.starts_with("launched 0.0.1"), "{run:?}");
    assert_eq!(tree(&ro, &[]), before);
}

#[test]
fn s12_48_deleting_the_cache_root_loses_only_time() {
    let p = project();
    p.private_cache();
    p.apply();
    p.file("a.txt", "TODO\n");
    p.forge(["check", "--all"]).exit(1);
    fs::remove_dir_all(p.cache_root()).expect("delete cache");
    p.forge(["check", "--all"]).exit(1).stdout_has("acme/no-todo (1)").stdout_has("- a.txt:1");
    p.apply();
}

#[test]
fn s12_49_forge_never_writes_the_config_root() {
    let p = project();
    let before = tree(&p.sandbox().join("config"), &[]);
    p.apply();
    p.apply_user();
    p.session().session_start("startup");
    assert_eq!(tree(&p.sandbox().join("config"), &[]), before, "Forge wrote into the config root");
    assert!(!p.home().join(".config/forge").exists());
}
