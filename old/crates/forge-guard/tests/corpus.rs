//! §14.3, the guard corpus: all guard rules of all packs together, against commands that must
//! and must not trigger, run from a repository whose `node_modules/.bin` holds `tsc` and
//! `vitest` and that has a `packages/app` directory. Plus the false positives of matching the
//! raw text (prose in arguments), and properties: quoted or heredoc text never triggers a rule.

mod common;

use common::*;
use forge_guard::{GuardSet, Outcome};

include!("common/corpus_data.rs");

fn decision(set: &GuardSet, cmd: &str, root: &std::path::Path) -> &'static str {
    set.evaluate(cmd, &ctx(root)).decision()
}

fn check_corpus(set: &GuardSet, extra_silent: &[&str]) -> Vec<String> {
    let project = corpus_repo();
    let mut failures = Vec::new();
    for (cmd, want) in MUST_TRIGGER {
        let got = decision(set, cmd, project.path());
        if got != *want {
            failures.push(format!("{cmd:?}: want {want}, got {got:?}"));
        }
    }
    for cmd in MUST_NOT_TRIGGER.iter().chain(extra_silent) {
        let out = set.evaluate(cmd, &ctx(project.path()));
        if out != Outcome::None {
            failures.push(format!(
                "{cmd:?}: want nothing, got {} ({})",
                out.decision(),
                out.verdict().map(|v| v.rule.as_str()).unwrap_or("")
            ));
        }
    }
    failures
}

#[test]
fn corpus_with_the_pack_rules() {
    let failures = check_corpus(&guard_set(), FALSE_POSITIVES);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Quoted text and heredoc bodies are data: a command that triggers on its own triggers
/// nothing as the argument of another command. (The commits are signed with `-s`, as
/// `git/dco/signoff` asks of every commit when all the packs' rules are together.)
#[test]
fn quoted_and_heredoc_text_never_triggers() {
    let set = guard_set();
    let project = corpus_repo();
    let mut failures = Vec::new();
    for (cmd, _) in MUST_TRIGGER {
        let mut wrapped = vec![
            format!("cat > notes.md <<'EOF'\n{cmd}\nEOF"),
            format!("cat <<EOF | tee notes.md\n{cmd}\nEOF"),
            format!("git commit -s -F - <<'EOF'\nfix\n\n{cmd}\nEOF"),
        ];
        if !cmd.contains('\'') {
            wrapped.push(format!("echo '{cmd}'"));
            wrapped.push(format!("git commit -s -m '{cmd}'"));
            wrapped.push(format!("gh pr create --body 'Before: {cmd}'"));
            wrapped.push(format!("grep -rn -- '{cmd}' docs"));
        }
        if !cmd.contains('"') && !cmd.contains('$') {
            wrapped.push(format!("printf '%s\\n' \"{cmd}\" >> notes.md"));
        }
        for w in wrapped {
            let out = set.evaluate(&w, &ctx(project.path()));
            if out != Outcome::None {
                failures.push(format!(
                    "{w:?}: {} ({})",
                    out.decision(),
                    out.verdict().map(|v| v.rule.as_str()).unwrap_or("")
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// ...while a shell fed the same text runs it.
#[test]
fn text_fed_to_a_shell_is_parsed() {
    let set = guard_set();
    let project = corpus_repo();
    for cmd in [
        "sh <<'EOF'\ngit push --force\nEOF",
        "true && sh <<'EOF'\ngit push --force\nEOF",
        "cat <<'EOF' | bash\ngit push --force\nEOF",
        "bash -c 'git push --force'",
        "echo 'git push --force' | sh",
        "bash <<< 'git push --force'",
        "sudo sh -c 'cd /tmp && git push --force'",
        "x=$(git push --force)",
        "(cd sub; git push --force)",
        "if true; then git push --force; fi",
        "for b in a; do git push --force origin $b; done",
        "su -c 'git push --force'",
    ] {
        assert_eq!(decision(&set, cmd, project.path()), "deny", "{cmd}");
    }
}

#[test]
fn reasons_are_neutral() {
    let set = guard_set();
    let project = corpus_repo();
    for (cmd, _) in MUST_TRIGGER {
        let out = set.evaluate(cmd, &ctx(project.path()));
        let v = out.verdict().expect("a verdict");
        assert!(!v.reason.contains(&v.rule), "{cmd}: {}", v.reason);
        assert!(!v.reason.contains("forge"), "{cmd}: {}", v.reason);
        assert!(
            forge_core::internals::find(&v.reason).is_empty(),
            "{cmd}: {}",
            v.reason
        );
    }
    // every description and target reason of the guard rules
    for r in set.rules() {
        assert!(
            forge_core::internals::find(&r.description).is_empty(),
            "{}: {}",
            r.id,
            r.description
        );
        for t in &r.targets {
            if let Some(reason) = &t.reason {
                assert!(forge_core::internals::find(reason).is_empty(), "{}", r.id);
            }
        }
    }
}

#[test]
fn check_findings_in_reasons() {
    let set = guard_set();
    let project = corpus_repo();
    let reason = |cmd: &str| {
        set.evaluate(cmd, &ctx(project.path()))
            .verdict()
            .map(|v| v.reason.clone())
            .unwrap_or_default()
    };
    assert!(
        reason("npx some-unknown-tool").ends_with(
            "Here: some-unknown-tool is not installed where the command runs (no node_modules/.bin/some-unknown-tool in the repository root), so npx would fetch it from a registry and run it."
        ),
        "{}",
        reason("npx some-unknown-tool")
    );
    assert!(reason("N=npx; $N cowsay").contains("Here: the command name $N is expanded"));
    // (uv add would be the Poetry, PDM or Pipenv pack's ask here: every pack is loaded)
    assert!(reason("pipx install requests flask").ends_with("Here: it adds requests and flask."));
    assert!(reason("cd packages/app && npx cowsay").contains("from packages/app up to"));
}

#[test]
fn pip_in_a_uv_project_is_denied() {
    let set = guard_set();
    let project = repo(&[("pyproject.toml", "[project]\nname='x'\n"), ("uv.lock", "")]);
    let uv = |cmd: &str| set.evaluate(cmd, &ctx(project.path()).with_fact("python.pm", "uv"));
    let deny = |cmd: &str| match uv(cmd) {
        Outcome::Deny(v) => v.reason,
        other => panic!("{cmd}: {other:?}"),
    };
    assert_eq!(
        deny("pip install requests"),
        "This project uses uv: `uv add <pkg>` (`--dev` for tooling). Here: `uv add requests`."
    );
    assert_eq!(
        deny("python3 -m pip install -r requirements.txt"),
        "This project uses uv: `uv add <pkg>` (`--dev` for tooling). Here: `uv add -r requirements.txt`."
    );
    assert!(deny("uv pip install 'httpx>=0.27'").ends_with("Here: `uv add 'httpx>=0.27'`."));
    assert!(deny("pip install -e .").ends_with("Here: `uv sync` installs the project itself."));
    assert!(deny(".venv/bin/pip install rich").contains("`uv add rich`"));
    // read-only pip, and pip into another environment
    for cmd in [
        "pip show requests",
        "pip list",
        "pip freeze",
        "pip download requests",
        "pip install --dry-run requests",
        "uv pip list",
        "uv pip tree",
    ] {
        assert_eq!(uv(cmd), Outcome::None, "{cmd}");
    }
    for cmd in [
        "pip install --target /tmp/vendor requests",
        "/tmp/venv/bin/pip install requests",
        "uv pip install --python /opt/tools/bin/python requests",
        "VIRTUAL_ENV=/opt/tools uv pip install requests",
        "cd /tmp && pip install requests",
    ] {
        assert_eq!(uv(cmd).decision(), "ask", "{cmd}");
    }
    // a plain-scripts project: a named package is declared first, either way; installing
    // from a requirements file or the project itself passes (as a package addition: it asks)
    let scripts =
        |cmd: &str| set.evaluate(cmd, &ctx(project.path()).with_fact("python.pm", "none"));
    assert_eq!(
        scripts("pip install requests")
            .verdict()
            .map(|v| v.reason.as_str()),
        Some(
            "This project declares no dependencies yet; declare the package first: add `<pkg>==<version>` to requirements.txt, then `pip install -r requirements.txt`; or create the project with `uv init --bare`, then `uv add <pkg>`. Here: add `requests==<version>` to requirements.txt, then `pip install -r requirements.txt`; or `uv init --bare && uv add requests`."
        )
    );
    assert!(
        scripts("pip install 'httpx>=0.27' rich==13.9.4")
            .verdict()
            .unwrap()
            .reason
            .ends_with("Here: add `httpx==<version>` and `rich==13.9.4` to requirements.txt, then `pip install -r requirements.txt`; or `uv init --bare && uv add 'httpx>=0.27' rich==13.9.4`.")
    );
    // extras stay with the name: the requirement before its version constraint is pinned
    assert!(
        scripts("pip install 'requests[security]>=2'")
            .verdict()
            .unwrap()
            .reason
            .ends_with("Here: add `requests[security]==<version>` to requirements.txt, then `pip install -r requirements.txt`; or `uv init --bare && uv add 'requests[security]>=2'`.")
    );
    for cmd in ["pip install -r requirements.txt", "pip install -e ."] {
        assert_ne!(scripts(cmd).decision(), "deny", "{cmd}");
    }
    // a pyproject.toml no manager has marked: the project's own installs pass, a named
    // package goes into [project] dependencies first
    let pyproject = |cmd: &str| {
        set.evaluate(
            cmd,
            &ctx(project.path()).with_fact("python.pm", "pyproject"),
        )
    };
    assert_eq!(
        pyproject("pip install requests")
            .verdict()
            .map(|v| v.reason.as_str()),
        Some(
            "This project declares its dependencies in pyproject.toml: add the package to `[project] dependencies` there (tooling: `[dependency-groups]`), then install the project. Here: add `requests` to [project] dependencies in pyproject.toml."
        )
    );
    assert_eq!(pyproject("uv pip install httpx").decision(), "deny");
    for cmd in [
        "pip install -e .",
        "pip install -e '.[dev]'",
        "pip install -r requirements-dev.txt",
        "python -m pip install .",
    ] {
        assert_ne!(pyproject(cmd).decision(), "deny", "{cmd}");
    }
    // a Poetry project: pip is denied with Poetry's command, as uv's is with uv's
    let poetry = set.evaluate(
        "pip install requests",
        &ctx(project.path()).with_fact("python.pm", "poetry"),
    );
    assert_eq!(poetry.decision(), "deny");
}

/// An install with another JavaScript package manager than the project's (`js.pm`) asks, naming
/// the project's; its own, and what installs nothing, pass.
#[test]
fn another_way_into_a_managed_python_project_is_denied_with_the_managers_command() {
    let set = guard_set();
    let project = repo(&[("pyproject.toml", "[project]\nname='x'\n")]);
    let with =
        |pm: &str, cmd: &str| set.evaluate(cmd, &ctx(project.path()).with_fact("python.pm", pm));
    let deny = |pm: &str, cmd: &str| match with(pm, cmd) {
        Outcome::Deny(v) => {
            assert_eq!(v.rule, "python/pip-install", "{cmd}");
            v.reason
        }
        other => panic!("{cmd}: {other:?}"),
    };
    assert_eq!(
        deny("poetry", "pip install requests"),
        "This project uses Poetry: `poetry add <pkg>` (`--group dev` for tooling), and `poetry install` for its environment. Here: `poetry add requests`."
    );
    assert!(deny("poetry", "uv add httpx").ends_with("Here: `poetry add httpx`."));
    assert!(
        deny("poetry", "pip install -r requirements.txt")
            .ends_with("Here: add the packages requirements.txt lists with `poetry add`.")
    );
    assert!(
        deny("poetry", "pip install -e .")
            .ends_with("Here: `poetry install` installs the project itself.")
    );
    assert!(deny("pdm", "pipenv install requests").ends_with("Here: `pdm add requests`."));
    assert!(
        deny("pdm", "poetry install")
            .ends_with("Here: `pdm install` installs the project's environment.")
    );
    assert!(
        deny("pipenv", "pip install -r requirements.txt")
            .ends_with("Here: `pipenv install -r requirements.txt`.")
    );
    assert!(
        deny("pipenv", "python3 -m venv .venv")
            .ends_with("Here: `pipenv install` creates and fills the project's environment.")
    );
    assert!(deny("uv", "poetry add httpx").ends_with("Here: `uv add httpx`."));
    assert!(deny("uv", "conda install -c conda-forge numpy").ends_with("Here: `uv add numpy`."));
    assert!(
        deny("uv", "virtualenv venv && source venv/bin/activate")
            .ends_with("Here: `uv sync` creates and fills the project's environment.")
    );
    // the manager's own commands, reads, and other environments pass
    for (pm, cmd) in [
        ("poetry", "poetry add httpx"),
        ("poetry", "poetry install"),
        ("pdm", "pdm add httpx"),
        ("pipenv", "pipenv install requests"),
        ("uv", "uv add requests"),
        ("uv", "uv venv"),
        ("uv", "uv sync"),
        ("uv", "poetry show"),
        ("uv", "conda list"),
        ("uv", "python3 -m venv /tmp/scratch"),
        ("poetry", "pip install --dry-run requests"),
        ("poetry", "pip show requests"),
        ("poetry", "cd /tmp && pip install requests"),
        ("poetry", "pip install --target /tmp/vendor requests"),
    ] {
        let out = with(pm, cmd);
        assert!(
            out.verdict().is_none_or(|v| v.rule != "python/pip-install"),
            "{pm:?} {cmd}: {out:?}"
        );
    }
}

#[test]
fn another_js_package_manager_is_denied_with_the_projects_command() {
    let set = guard_set();
    let project = repo(&[("package.json", "{}"), ("pnpm-lock.yaml", "")]);
    let with = |pm: &str, cmd: &str| set.evaluate(cmd, &ctx(project.path()).with_fact("js.pm", pm));
    let reason = |pm: &str, cmd: &str| match with(pm, cmd) {
        Outcome::Deny(v) => v.reason,
        other => panic!("{cmd}: {other:?}"),
    };
    assert_eq!(
        reason("pnpm", "npm ci"),
        "This project's packages are managed with pnpm: `pnpm install` (`pnpm add <pkg>` to add one); installing with npm would write another lock file. Here: `npm ci` installs with npm."
    );
    assert!(reason("pnpm", "yarn").contains("managed with pnpm"));
    // a scoped package with a range: the command is named, as 9d7599b3's guard named it
    assert_eq!(
        reason("pnpm", "npm install @scope/pkg@^1"),
        "This project's packages are managed with pnpm: `pnpm install` (`pnpm add <pkg>` to add one); installing with npm would write another lock file. Here: `npm install` installs with npm."
    );
    for cmd in [
        "npm install",
        "npm i -D vitest",
        "yarn",
        "yarn --immutable",
        "yarn add zod",
        "bun install",
        "cd packages/app && bun add zod",
    ] {
        // denied, named for the project's manager, before any package-addition ask
        let out = with("pnpm", cmd);
        assert_eq!(out.decision(), "deny", "{cmd}");
        assert!(
            out.verdict()
                .is_some_and(|v| v.rule == "typescript/no-other-pm"),
            "{cmd}"
        );
    }
    for cmd in [
        "pnpm install",
        "pnpm install --frozen-lockfile",
        "npm run build",
        "npm view zod version",
        "yarn --version",
        "npm install -g pnpm",
        "yarn global add serve",
        "cd /tmp && npm install",
    ] {
        // (a global install that names a package still asks as a package addition)
        let out = with("pnpm", cmd);
        assert!(
            out.verdict()
                .is_none_or(|v| v.rule != "typescript/no-other-pm"),
            "{cmd}: {out:?}"
        );
    }
    assert_eq!(with("npm", "npm ci"), Outcome::None);
    assert_eq!(with("bun", "bun install"), Outcome::None);
    assert!(reason("bun", "npm ci").contains("managed with bun"));
    // no JavaScript package manager: nothing to compare with
    assert_eq!(set.evaluate("npm ci", &ctx(project.path())), Outcome::None);
}

#[test]
fn unparseable_input_is_handled_conservatively() {
    let set = guard_set();
    let project = corpus_repo();
    // an unterminated quote: the tokenizer still sees the push
    assert_eq!(
        decision(&set, "git push --force; echo 'unterminated", project.path()),
        "deny"
    );
    for junk in [
        "", ")", "((", "'", "\"", "<<", "|||", "\\", "$(", "`", "\0", "{ ; }",
    ] {
        let _ = set.evaluate(junk, &ctx(project.path()));
    }
    let deep = "sh -c ".repeat(50) + "'git push --force'";
    let _ = set.evaluate(&deep, &ctx(project.path()));
}

/// `git checkout <ref> -- <paths>` and its restore-style equivalents: denied when a path they
/// discard had uncommitted changes before the turn (the turn snapshot's `dirty`, untracked files
/// aside); an ask when only the turn's own changes go; denied, as before, when the turn is not
/// known.
#[test]
fn discarding_the_persons_work_is_denied_the_turns_own_asks() {
    let set = guard_set();
    let project = repo(&[
        ("src/app.py", ""),
        ("src/lib/util.py", ""),
        ("docs/a.md", ""),
    ]);
    let snap = tempfile::tempdir().unwrap();
    std::fs::write(
        snap.path().join("dirty"),
        "src/app.py\tabc\nnotes.txt\tdef\ngone.py\t-\n",
    )
    .unwrap();
    std::fs::write(snap.path().join("untracked"), "notes.txt\n").unwrap();
    let in_turn = |cmd: &str| {
        set.evaluate(
            cmd,
            &ctx(project.path()).with_turn(Some(snap.path().to_path_buf())),
        )
    };
    for cmd in [
        "git checkout -- .",
        "git checkout .",
        "git checkout HEAD -- src/app.py",
        "git checkout main -- src",
        "git restore src/app.py",
        "git restore --source=HEAD~1 -- src/",
        "git restore -s HEAD~1 'src/*.py'",
        "cd src && git restore app.py",
        "git -C src restore .",
        "git restore :/",
        "git checkout HEAD -- gone.py",
        "cd \"$D\" && git restore x.py",
    ] {
        let out = in_turn(cmd);
        assert_eq!(out.decision(), "deny", "{cmd}: {out:?}");
    }
    assert!(
        in_turn("git checkout HEAD -- src/app.py")
            .verdict()
            .unwrap()
            .reason
            .ends_with("Here: src/app.py has uncommitted changes from before this task, which this would discard."),
        "{:?}",
        in_turn("git checkout HEAD -- src/app.py")
    );
    for cmd in [
        "git checkout HEAD -- src/lib/util.py",
        "git checkout main -- docs",
        "git restore src/lib",
        "cd docs && git restore .",
        "git restore notes.txt",
    ] {
        let out = in_turn(cmd);
        assert_eq!(out.decision(), "ask", "{cmd}: {out:?}");
        assert!(out.verdict().unwrap().review.is_some(), "{cmd}");
    }
    // no turn snapshot: as before, denied
    assert_eq!(
        decision(&set, "git checkout HEAD -- src/lib/util.py", project.path()),
        "deny"
    );
    // nothing to discard
    assert_eq!(in_turn("git restore --staged src/app.py"), Outcome::None);
    assert_eq!(in_turn("git checkout main"), Outcome::None);
}

/// Each installer's grammar has the local prefixes and the environment variable its manager
/// takes (§9.7): `link:` only for pnpm, Yarn and Bun, `VIRTUAL_ENV` only for the Python
/// managers that install into an active virtualenv, `CONDA_PREFIX` for the conda family.
#[test]
fn installers_have_their_own_local_prefixes_and_environment_variable() {
    let set = guard_set();
    let project = repo(&[
        ("package.json", "{}"),
        ("pyproject.toml", "[project]\nname='x'\n"),
    ]);
    let with = |fact: &str, v: &str, cmd: &str| {
        let out = set.evaluate(cmd, &ctx(project.path()).with_fact(fact, v));
        (
            out.decision(),
            out.verdict().map(|v| v.rule.clone()).unwrap_or_default(),
        )
    };
    let silent = ("", String::new());
    // VIRTUAL_ENV does not aim npm elsewhere: another manager's install is refused
    assert_eq!(
        with("js.pm", "pnpm", "VIRTUAL_ENV=/opt/x npm install"),
        ("deny", "typescript/no-other-pm".to_string())
    );
    // it still aims pip and uv at another environment: a package addition asks
    assert_eq!(
        with("python.pm", "uv", "VIRTUAL_ENV=/opt/x pip install requests"),
        ("ask", "safety/package-add".to_string())
    );
    // the conda family's environment is CONDA_PREFIX
    assert_eq!(
        with("python.pm", "uv", "CONDA_PREFIX=/opt/x conda install numpy").0,
        "ask"
    );
    assert_eq!(
        with("python.pm", "uv", "VIRTUAL_ENV=/opt/x conda install numpy").0,
        "deny"
    );
    // link: is a local package for pnpm, Yarn and Bun, a package's name elsewhere
    for (pm, cmd) in [
        ("pnpm", "pnpm add link:../pkg"),
        ("yarn", "yarn add link:../pkg"),
        ("bun", "bun add link:../pkg"),
        ("npm", "npm install file:../pkg"),
    ] {
        assert_eq!(with("js.pm", pm, cmd), silent, "{cmd}");
    }
    assert_eq!(with("js.pm", "npm", "npm install link:../pkg").0, "ask");
    assert_eq!(with("python.pm", "none", "pip install file:../pkg"), silent);
    assert_ne!(with("python.pm", "none", "pip install link:../pkg"), silent);
}
