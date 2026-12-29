//! A person's files through apply and remove (10.15, 10.42, 10.43, 10.61, 10.87): every layout, line ending and empty
//! container a project may hold, given back byte for byte.

use forge_tests::json;

use super::*;

/// What apply does to a hook manager's file.
#[derive(Clone, Copy)]
enum Block {
    /// Its block is written at this indentation.
    At(usize),
    /// It has no place for it, which is said with the file's name.
    Said,
}

/// A project's own files: its settings, its Python manifest, its hook manager's file (its name, text, and Forge's
/// block there).
struct Files {
    of: &'static str,
    settings: &'static str,
    pyproject: &'static str,
    manager: (&'static str, &'static str, Block),
}

pub(super) const PRE_COMMIT: &str = ".pre-commit-config.yaml";
const RUFF: &str = "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n";

const FILES: &[Files] = &[
    Files {
        of: "a comment alone in an object, dashes at the key's column",
        settings: "{\n  // the team's settings go here\n}\n",
        pyproject: RUFF,
        manager: (
            PRE_COMMIT,
            "repos:\n- repo: https://example.com/a\n  rev: v1\n  hooks:\n  - id: black\n",
            Block::At(0),
        ),
    },
    Files {
        of: "empty containers with comments, trailing commas, the layout of `pre-commit sample-config`",
        settings: "{\n  \"permissions\": {\"allow\": [ /* none yet */ ]},\n  \"env\": {},\n  \"hooks\": {\n    // ours\n  },\n}\n",
        pyproject: "[project]\r\nname = \"shop\"\r\nversion = \"0\"\r\ndescription = \"\"\"\r\ntwo\r\nlines\"\"\"\r\n\r\n[tool.ruff]\r\nline-length = 100\r\n",
        manager: (
            PRE_COMMIT,
            "# See https://pre-commit.com\nrepos:\n-   repo: https://example.com/a\n    rev: v3.2.0\n    hooks:\n    -   id: a\n    -   id: b\n",
            Block::At(0),
        ),
    },
    Files {
        of: "an empty file, mixed line endings, deep hooks",
        settings: "",
        pyproject: "[project]\r\nname = \"shop\"\nversion = \"0\"\r\n\n[tool.ruff]\nline-length = 100\r\n",
        manager: (
            PRE_COMMIT,
            "repos:\n    - repo: https://example.com/a\n      rev: v1\n      hooks:\n              - id: a\n# the end\n",
            Block::At(4),
        ),
    },
    Files {
        of: "CRLF without a last line break, a byte order mark, an empty list",
        settings: "{\r\n  \"model\": \"sonnet\"\r\n}",
        pyproject: "\u{feff}[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100",
        manager: (PRE_COMMIT, "default_stages: [pre-commit]\nrepos: []  # none yet\n", Block::At(2)),
    },
    Files {
        of: "a byte order mark in JSON, no list",
        settings: "\u{feff}{}",
        pyproject: "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff.lint]\nselect = [\"E\"]\n",
        manager: (PRE_COMMIT, "default_stages: [pre-commit]", Block::At(2)),
    },
    Files {
        of: "one line of JSON, an empty hook manager's file",
        settings: "{\"permissions\": {\"ask\": [\"Bash(rm:*)\"], \"deny\": []}}\n",
        pyproject: "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff] # ours\n",
        manager: (PRE_COMMIT, "", Block::At(2)),
    },
    Files {
        of: "tabs in JSON, a comment alone in YAML",
        settings: "{\n\t\"permissions\": {\n\t\t\"ask\": [\n\t\t\t\"Bash(rm:*)\", // never\n\t\t],\n\t},\n}\n",
        pyproject: "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nextend-exclude = [\n  \"a\", # b\n]\n",
        manager: (PRE_COMMIT, "# no hook yet\n", Block::At(2)),
    },
    Files {
        of: "CRLF in YAML",
        settings: "{}\n",
        pyproject: RUFF,
        manager: (
            PRE_COMMIT,
            "repos:\r\n  - repo: https://example.com/a\r\n    rev: v1\r\n    hooks:\r\n      - id: a",
            Block::At(2),
        ),
    },
    Files {
        of: "lefthook without commands",
        settings: "{}\n",
        pyproject: RUFF,
        manager: ("lefthook.yml", "pre-commit:\n  parallel: true\n", Block::At(4)),
    },
    Files {
        of: "lefthook with none, an anchor elsewhere",
        settings: "{}\n",
        pyproject: RUFF,
        manager: (
            "lefthook.yml",
            "shared: &shared\n  run: make\npre-commit:\n  commands: {}\npre-push:\n  commands:\n    build: *shared\n",
            Block::At(4),
        ),
    },
    Files {
        of: "lefthook's other form of a hook's tasks",
        settings: "{}\n",
        pyproject: RUFF,
        manager: ("lefthook.yml", "pre-commit:\n  jobs:\n    - run: make\n", Block::Said),
    },
    Files {
        of: "commands named by an anchor",
        settings: "{}\n",
        pyproject: RUFF,
        manager: ("lefthook.yml", "all: &all\n  a:\n    run: make\npre-commit:\n  commands: *all\n", Block::Said),
    },
    Files {
        of: "a list on one line",
        settings: "{}\n",
        pyproject: RUFF,
        manager: (PRE_COMMIT, "repos: [{repo: local, hooks: []}]\n", Block::Said),
    },
];

/// The lines `before` holds that `after` lacks, an item's added comma aside: each with its line ending, so one written
/// with another is lacking. The last line may get the break it lacked, and an empty container's its brackets apart.
fn lost<'t>(before: &'t str, after: &str) -> Vec<&'t str> {
    let mut left: Vec<&str> = after.split_inclusive('\n').collect();
    let mut gone = Vec::new();
    for line in before.split_inclusive('\n') {
        let (text, ending) = line.split_at(line.trim_end_matches(['\r', '\n']).len());
        let same = |l: &&str| {
            *l == line
                || **l == format!("{text},{ending}")
                || (ending.is_empty() && l.trim_end_matches(['\r', '\n', ',']) == text)
        };
        match left.iter().position(same) {
            Some(i) => drop(left.remove(i)),
            None => gone.push(line),
        }
    }
    gone
}

/// Whether every line of `text` ends as its first does.
fn crlf(text: &str) -> bool {
    text.contains("\r\n") && text.split_inclusive('\n').all(|l| l.ends_with("\r\n") || !l.ends_with('\n'))
}

/// What is wrong with `after`, the TOML `before` with Forge's `extend`.
fn toml_problems(before: &str, after: &str) -> Vec<String> {
    let mut out = Vec::new();
    let read = |text: &str| text.trim_start_matches('\u{feff}').parse::<toml_edit::DocumentMut>();
    match (read(before), read(after)) {
        (Ok(b), Ok(mut a)) => {
            let ruff = a["tool"]["ruff"].as_table_mut().expect("[tool.ruff]");
            if ruff.remove("extend").and_then(|i| i.as_str().map(str::to_owned)).as_deref()
                != Some("./.forge/tools/ruff.settings.toml")
            {
                out.push("no extend".to_owned());
            }
            // the values, whatever their layout
            let values = |d: &toml_edit::DocumentMut| {
                d.to_string().replace("\r\n", "\n").split_whitespace().collect::<Vec<_>>().join(" ")
            };
            if values(&a).replace("[tool.ruff] ", "") != values(&b).replace("[tool.ruff] ", "") {
                out.push(format!("other values changed: {a}"));
            }
        }
        (_, Err(e)) => out.push(format!("no longer TOML: {e}")),
        (Err(e), _) => out.push(format!("the test's own file is not TOML: {e}")),
    }
    let gone = lost(before, after);
    if !gone.is_empty() {
        out.push(format!("lines lost: {gone:?}"));
    }
    out
}

/// What is wrong with `after`, a hook manager's file `before` with Forge's block as `block` says.
fn block_problems(before: &str, after: &str, block: Block) -> Vec<String> {
    let Block::At(indent) = block else {
        return (before != after).then(|| "written although it has no place".to_owned()).into_iter().collect();
    };
    let lines: Vec<&str> = after.lines().collect();
    let at = |marker: &str| lines.iter().position(|l| l.trim() == marker);
    let (Some(begin), Some(end)) = (at(BLOCK_BEGIN), at(BLOCK_END)) else { return vec!["no block".to_owned()] };
    let mut out = Vec::new();
    for line in [lines[begin], lines[begin + 1], lines[end]] {
        if line.len() - line.trim_start().len() != indent {
            out.push(format!("not at column {indent}: {line:?}"));
        }
    }
    // an empty list or map gives its place to the block
    let gone: Vec<&str> = lost(before, after).into_iter().filter(|l| !l.contains("[]") && !l.contains("{}")).collect();
    if !gone.is_empty() {
        out.push(format!("lines lost: {gone:?}"));
    }
    if crlf(before) && !crlf(after) {
        out.push("not every line ends as the file's do".to_owned());
    }
    out
}

/// What is wrong with `after`, the settings `before` with Forge's entries.
fn settings_problems(before: &str, after: &str) -> Vec<String> {
    // what follows a comment in a bracket of its own line stays, so only whole lines are compared
    let comments = ["// the team's settings go here", "/* none yet */", "// ours", "// never"];
    let gone = comments.iter().filter(|c| before.contains(*c) && !after.contains(*c));
    let mut out: Vec<String> = gone.map(|comment| format!("{comment} is lost")).collect();
    if crlf(before) && !crlf(after) {
        out.push(format!("not every line ends as the file's do: {after:?}"));
    }
    let gone = lost(before, after);
    if before.contains("\"model\"") && !gone.is_empty() {
        out.push(format!("lines lost: {gone:?}"));
    }
    out
}

/// What is wrong with a project of these `files` after apply, a second apply and remove.
fn problems(files: &Files) -> Vec<String> {
    let p = fresh();
    let (manager, hooks, block) = files.manager;
    let own = [(".claude/settings.json", files.settings), ("pyproject.toml", files.pyproject), (manager, hooks)];
    for (path, text) in own {
        p.file(path, text);
    }
    p.file("shop.py", "print(1)\n");
    // what an accepted setup writes is the project's, which remove leaves (05.78)
    p.forge_yaml(json!({"decisions": {"git/forge-marks": {"off": "not here"}}}));
    p.commit("files");

    let run = p.forge(["apply", "--yes", "--pre-commit"]);
    if run.code != 0 {
        return vec![format!("apply: {}", run.output())];
    }
    let mut out = Vec::new();
    if matches!(block, Block::Said) && !run.stderr.lines().any(|l| l.contains(manager) && l.contains("by hand")) {
        out.push(format!("nothing said of {manager}: {}", run.stderr));
    }
    let written = [
        ("settings", settings_problems(files.settings, &p.read(".claude/settings.json"))),
        ("pyproject", toml_problems(files.pyproject, &p.read("pyproject.toml"))),
        (manager, block_problems(hooks, &p.read(manager), block)),
    ];
    out.extend(written.into_iter().flat_map(|(of, wrong)| wrong.into_iter().map(move |w| format!("{of}: {w}"))));
    let applied = tree(p.root(), &[".git"]);

    let again = p.forge(["apply", "--yes", "--pre-commit"]);
    if !again.output().contains("up to date") || tree(p.root(), &[".git"]) != applied {
        out.push(format!("a second apply is not up to date: {}", again.output()));
    }

    let removed = p.forge(["remove", "--yes"]);
    if removed.code != 0 {
        out.push(format!("remove: {}", removed.output()));
    }
    for (path, text) in own {
        let now = p.read_or_empty(path);
        if now != text || !p.exists(path) {
            out.push(format!("{path} is not back:\n{now:?}\n{text:?}"));
        }
    }
    out
}

#[test]
fn s10_87_a_persons_files_get_only_forges_part_and_come_back_byte_for_byte() {
    let of =
        |files: &Files| problems(files).into_iter().map(|what| format!("{}: {what}", files.of)).collect::<Vec<_>>();
    let problems: Vec<String> = FILES.iter().flat_map(of).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// What the person did to a file since does not keep Forge's part there, nor take theirs away.
#[test]
fn s10_88_a_file_changed_since_loses_only_forges_part() {
    let p = fresh();
    let hooks = "repos: []\n";
    p.file(".claude/settings.json", "{\n  \"env\": {}, // later\n  \"model\": \"sonnet\"\n}\n");
    p.file(PRE_COMMIT, hooks).commit("files");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    let theirs = "  - repo: https://example.com/a\n    rev: v1\n    hooks:\n      - id: a\n";
    p.file(PRE_COMMIT, &format!("# ours\n{}{theirs}", p.read(PRE_COMMIT)));
    let settings = p.read(".claude/settings.json").replace("\"sonnet\"", "\"opus\"");
    p.file(".claude/settings.json", &settings);

    p.forge(["remove", "--yes"]).success();

    p.assert_file_eq(PRE_COMMIT, &format!("# ours\nrepos:\n{theirs}"));
    p.assert_file_eq(".claude/settings.json", "{\n  \"env\": {}, // later\n  \"model\": \"opus\"\n}\n");
}

/// A file Forge made, holding something of the person's by the time a later apply writes it, is theirs too.
#[test]
fn s10_88_b_a_file_forge_made_stays_with_what_the_person_put_in_it() {
    let p = fresh();
    p.apply();
    let mut own = settings(&p);
    own["model"] = "opus".into();
    p.file(".claude/settings.json", &serde_json::to_string_pretty(&own).expect("JSON"));
    p.policy("sandboxed", SANDBOX_ON);
    p.pack(&normed().policy("no-rm", no_rm_policy()));
    p.apply();
    p.forge(["remove", "--yes"]).success();
    assert_eq!(settings(&p), json!({"model": "opus"}));
}
