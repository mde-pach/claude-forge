//! 10 "Tool configs", "Tool servers and plugins", "The reviewer definition" and "The commit-time check":
//! 10.30–10.44.

use std::fs;
use std::process::Command;

use forge_tests::Project;

use super::*;

fn python(pyproject: Option<&str>) -> Project {
    let p = Project::new();
    match pyproject {
        Some(text) => {
            p.file("pyproject.toml", text);
        }
        None => {
            // the project uses ruff (06.61): its config is created
            p.file("requirements.txt", "requests==2.32.5\nruff==0.8.0\n");
        }
    }
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.commit("init");
    p
}

const PYPROJECT_RUFF: &str = "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n";

#[test]
fn s10_30_apply_writes_the_owned_tool_config() {
    let p = python(Some(PYPROJECT_RUFF));
    p.apply();
    assert!(recorded_files(&p.path("forge.lock")).contains(&".forge/tools/ruff.settings.toml".to_string()));
    p.assert_file_has(".forge/tools/ruff.settings.toml", "RUF063");
}

#[test]
fn s10_31_the_projects_config_includes_forges() {
    let p = python(Some(PYPROJECT_RUFF));
    p.apply();
    p.assert_file_has("pyproject.toml", "extend = \"./.forge/tools/ruff.settings.toml\"");
    p.assert_file_has("pyproject.toml", "line-length = 100");
    let includes = record_table(&p.path("forge.lock"), "includes");
    let ruff = includes.iter().find(|i| text_of(i, "tool") == Some("ruff")).expect("a ruff include");
    assert_eq!(text_of(ruff, "file"), Some("pyproject.toml"));
    let created = |p: &Project, file: &str| {
        let edited = record_table(&p.path("forge.lock"), "edited");
        let of = edited.iter().find(|e| text_of(e, "file") == Some(file)).expect("the file's edits");
        of.get("created").and_then(|c| c.as_bool())
    };
    assert_eq!(created(&p, "pyproject.toml"), Some(false));

    let p = python(None);
    p.apply();
    let includes = record_table(&p.path("forge.lock"), "includes");
    let ruff = includes.iter().find(|i| text_of(i, "tool") == Some("ruff")).expect("a ruff include");
    let file = text_of(ruff, "file").expect("file");
    assert_eq!(created(&p, file), Some(true));
    p.assert_file_has(file, ".forge/tools/ruff.settings.toml");
}

#[test]
fn s10_32_a_server_is_added_to_mcp_json_and_allowed() {
    let p = served();
    p.apply();
    let entry = &json_at(&p, ".mcp.json")["mcpServers"]["serena"];
    let line = entry["args"][1].as_str().unwrap_or_default();
    let forge = "command -v claude-forge >/dev/null 2>&1 && exec claude-forge serve mcp serena; exec uvx --python ";
    assert!(line.starts_with(forge), "{entry}");
    // without Forge, the same pinned Serena, whole command
    let teammate = format!(
        "3.12 --from serena-agent=={} serena start-mcp-server --project-from-cwd --context claude-code \
         --agent-interface tools --enable-web-dashboard false --open-web-dashboard false --enable-gui-log-window false \
         --log-level WARNING",
        bundled_pin("serena")
    );
    assert_eq!(line.strip_prefix(forge), Some(&*teammate), "{entry}");
    let s = settings(&p);
    assert!(strings_at(&s, "enabledMcpjsonServers").contains(&"serena".to_string()));
    assert!(strings_at(&s, "permissions.allow").contains(&"mcp__serena".to_string()));
    let entries = record_table(&p.path("forge.lock"), "entries");
    assert!(entries.iter().any(|e| text_of(e, "file") == Some(".mcp.json")), "{entries:?}");
    // the server status names is the one apply set up (06.119)
    p.forge(["status"]).success().stdout_has("mcp-serena");
}

#[test]
fn s10_33_server_files_are_owned_and_its_state_is_runtime() {
    let p = served();
    p.apply();
    assert!(recorded_files(&p.path("forge.lock")).contains(&".serena/project.yml".to_string()));
    let runtime = record_table(&p.machine_record(), "runtime");
    assert!(runtime.iter().any(|r| text_of(r, "path") == Some(".serena/cache")), "{runtime:?}");
}

#[test]
fn s10_33_d_a_servers_file_never_holds_this_clones_directory() {
    let name = |p: &Project| {
        let text = p.read(".serena/project.yml");
        let line = text.lines().find_map(|l| l.strip_prefix("project_name: ")).unwrap_or_default().to_owned();
        line.trim_matches('"').to_owned()
    };
    // the name the file has stays, whatever the directory
    let p = served();
    p.apply();
    let was = p.read(".serena/project.yml");
    p.file(".serena/project.yml", &was.replace(&format!("project_name: \"{}\"", name(&p)), "project_name: \"ours\""));
    p.apply();
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");
    p.assert_file_has(".serena/project.yml", "project_name: \"ours\"");

    // the first is the repository's: its remote's
    let p = served();
    p.git(["remote", "add", "origin", "git@example.com:team/store.git"]);
    p.apply();
    assert_eq!(name(&p), "store");
}

#[test]
fn s10_33_b_the_bundled_policy_reads_the_languages_in_the_file_apply_wrote() {
    let p = served();
    p.apply();
    let s = p.session();
    // the third read of code in a row is refused once: the role `code/serena-code` holds Python's files here
    s.pre_tool(&s.read("shop.py")).not_refused();
    s.pre_tool(&s.read("shop.py")).not_refused();
    s.pre_tool(&s.read("shop.py")).denies("Serena");
}

#[test]
fn s10_33_c_the_bundled_policy_counts_the_code_a_command_reads_not_what_it_writes() {
    let p = served();
    p.apply();
    let s = p.session();
    for line in ["cat notes.md > shop.py", "cat > shop.py <<'EOF'\nx = 1\nEOF", "grep x notes.md > shop.py"] {
        for _ in 0..4 {
            s.pre_tool(&s.bash(line)).not_refused();
        }
    }
    s.pre_tool(&s.bash("cat < shop.py")).not_refused();
    s.pre_tool(&s.bash("cat < shop.py")).not_refused();
    s.pre_tool(&s.bash("cat < shop.py")).denies("Serena");
}

#[test]
fn s10_34_settings_local_sets_up_no_server() {
    let p = served();
    let run = p.forge(["apply", "--yes", "--settings-local"]);
    run.success();
    p.assert_absent(".mcp.json");
    assert!(run.output().contains("serena"), "apply did not say the server is not set up: {run:?}");
}

#[test]
fn s10_35_a_conflicting_user_plugin_is_switched_off_here() {
    let p = served();
    p.file(
        &p.user_claude_dir().join("settings.json").display().to_string(),
        "{\"enabledPlugins\": {\"serena@claude-plugins-official\": true}}\n",
    );
    p.apply();
    assert_eq!(json_at(&p, ".claude/settings.local.json")["enabledPlugins"]["serena@claude-plugins-official"], false);
    let machine = record_table(&p.machine_record(), "entries");
    assert!(machine.iter().any(|e| key_path(e).is_some_and(|p| p.starts_with("enabledPlugins."))), "{machine:?}");
}

#[test]
fn s10_36_a_plugin_entry_goes_when_the_plugin_does_but_never_the_persons() {
    let p = served();
    let user = p.user_claude_dir().join("settings.json").display().to_string();
    p.file(&user, "{\"enabledPlugins\": {\"serena@claude-plugins-official\": true}}\n");
    p.file(".claude/settings.local.json", "{\"enabledPlugins\": {\"serena@other\": false}}\n");
    p.apply();
    p.file(&user, "{}\n");
    p.apply();
    let local = json_at(&p, ".claude/settings.local.json");
    assert!(local["enabledPlugins"].get("serena@claude-plugins-official").is_none(), "{local}");
    assert_eq!(local["enabledPlugins"]["serena@other"], false);
}

/// The reviewer's definition file.
fn reviewer(p: &Project) -> std::path::PathBuf {
    p.user_claude_dir().join("agents/quality-reviewer.md")
}

#[test]
fn s10_37_apply_writes_the_reviewer_definition() {
    let p = fresh();
    p.apply();
    let text = fs::read_to_string(reviewer(&p)).expect("the reviewer definition");
    for want in ["model: inherit", "effort: medium", "background: false"] {
        assert!(text.lines().any(|l| l.trim() == want), "lacks {want}:\n{text}");
    }
    assert!(!text.lines().any(|l| l.trim_start().starts_with("tools:")), "{text}");
    let machine = recorded_files(&p.machine_record());
    assert!(machine.iter().any(|f| f.ends_with("agents/quality-reviewer.md")), "{machine:?}");

    let p = fresh();
    p.forge_cmd()
        .args(["apply", "--yes"])
        .env("FORGE_REVIEW_MODEL", "opus")
        .env("FORGE_REVIEW_EFFORT", "high")
        .run()
        .success();
    let text = fs::read_to_string(reviewer(&p)).expect("the reviewer definition");
    assert!(
        text.lines().any(|l| l.trim() == "model: opus") && text.lines().any(|l| l.trim() == "effort: high"),
        "{text}"
    );
}

#[test]
fn s10_38_a_reviewer_definition_forge_did_not_write_stops_apply() {
    let p = fresh();
    p.file(&reviewer(&p).display().to_string(), "---\nname: quality-reviewer\n---\nmine\n");
    p.forge(["apply", "--yes"]).exit(1).stderr_has(STOPPED);
    assert_eq!(fs::read_to_string(reviewer(&p)).expect("file"), "---\nname: quality-reviewer\n---\nmine\n");
}

#[test]
fn s10_39_remove_keeps_the_definition_another_level_records() {
    let p = fresh();
    p.apply();
    p.apply_user();
    p.forge(["remove", "--yes"]).success();
    assert!(reviewer(&p).exists(), "removed while the user level records it");
    p.forge(["remove", "--user", "--yes"]).success();
    assert!(!reviewer(&p).exists(), "left after the last level was removed");
}

const GIT_HOOK: &str = "#!/bin/sh\n# Generated by forge. Remove with claude-forge remove.\n[ -z \"$CLAUDECODE\" ] || exit 0\ncommand -v claude-forge >/dev/null 2>&1 || { echo \"forge: claude-forge is not installed, so this commit is not checked\" >&2; exit 0; }\nexec claude-forge check --changed\n";

#[test]
fn s10_40_apply_proposes_the_commit_check_where_commits_are_hooked() {
    let p = fresh();
    p.apply();
    p.assert_file_eq(".git/hooks/pre-commit", GIT_HOOK);

    let p = hooked();
    p.assert_file_has(".pre-commit-config.yaml", "claude-forge check --changed");
    p.assert_absent(".git/hooks/pre-commit");
}

#[test]
fn s10_41_the_git_hook_is_created_only_when_absent() {
    let p = fresh();
    p.file(".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");
    p.apply();
    p.assert_file_eq(".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");
    let p = fresh();
    p.apply();
    assert!(recorded_files(&p.machine_record()).contains(&".git/hooks/pre-commit".to_string()));
}

#[test]
fn s10_42_a_block_is_marked_and_the_rest_of_the_file_kept() {
    let p = hooked();
    let text = p.read(".pre-commit-config.yaml");
    let lines: Vec<&str> = text.lines().collect();
    let at = |marker: &str| {
        let found: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].trim() == marker).collect();
        let [one] = found.as_slice() else { panic!("{marker:?} is on lines {found:?} of:\n{text}") };
        *one
    };
    let (begin, end) = (at(BLOCK_BEGIN), at(BLOCK_END));
    assert!(begin < end, "{text}");
    let outside: String = [&lines[..begin], &lines[end + 1..]].concat().iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(outside, PRE_COMMIT_CONFIG);
    let blocks = record_table(&p.path("forge.lock"), "blocks");
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert_eq!(text_of(&blocks[0], "manager"), Some("pre-commit"));
    assert!(text_of(&blocks[0], "hash").is_some_and(|h| h.len() == 64));
}

#[test]
fn s10_43_when_nothing_is_proposed() {
    let p = fresh();
    let runs = "repos:\n  - repo: local\n    hooks:\n      - id: check\n        name: check\n        entry: claude-forge check --changed\n        language: system\n";
    p.file(".pre-commit-config.yaml", runs).commit("pre-commit");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    p.assert_file_eq(".pre-commit-config.yaml", runs);

    // by its other name, and in a list Forge cannot add to
    for text in [&runs.replace("claude-forge", "forge"), "repos: [{repo: local, hooks: []}]\n"] {
        let p = fresh();
        p.file(".pre-commit-config.yaml", text).commit("pre-commit");
        let run = p.forge(["apply", "--yes", "--pre-commit"]);
        run.success();
        assert_eq!(run.stderr.contains("by hand"), text.contains("[{"), "a list on one line is said: {run:?}");
        p.assert_file_eq(".pre-commit-config.yaml", text);
    }

    let p = fresh();
    p.file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG).commit("pre-commit");
    p.apply();
    p.assert_file_eq(".pre-commit-config.yaml", PRE_COMMIT_CONFIG);

    let p = fresh();
    let outside = p.sandbox().join("hooks");
    p.git(["config", "core.hooksPath", &outside.display().to_string()]);
    p.apply();
    assert!(!outside.join("pre-commit").exists());
    p.assert_absent(".git/hooks/pre-commit");

    let p = fresh();
    p.forge(["apply", "--settings-local"]).success();
    p.assert_absent(".git/hooks/pre-commit");
}

#[test]
fn s10_44_commits_by_claude_or_without_forge_pass_through() {
    let p = fresh();
    p.apply();
    let hook = p.path(".git/hooks/pre-commit");
    let run = |envs: &[(&str, &str)]| {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(&hook).current_dir(p.root()).env_clear();
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.output().expect("hook")
    };
    let claude = run(&[("PATH", &format!("{}:/usr/bin:/bin", p.sandbox_bin().display())), ("CLAUDECODE", "1")]);
    assert_eq!(claude.status.code(), Some(0));
    assert!(claude.stdout.is_empty() && claude.stderr.is_empty());
    let missing = run(&[("PATH", "/usr/bin:/bin")]);
    assert_eq!(missing.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&missing.stderr),
        "forge: claude-forge is not installed, so this commit is not checked\n"
    );

    let p = hooked();
    let text = p.read(".pre-commit-config.yaml");
    assert!(
        text.contains("[ -z \"$CLAUDECODE\" ] || exit 0") || text.contains("[ -z \\\"$CLAUDECODE\\\" ] || exit 0"),
        "{text}"
    );
    assert!(text.contains("command -v claude-forge >/dev/null 2>&1 || exit 0"), "{text}");
}
