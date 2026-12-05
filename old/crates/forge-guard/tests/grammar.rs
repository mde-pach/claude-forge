//! §9.7: the guard reads commands through their grammars, pack data. A project's adapter
//! (`.forge/adapters/<tool>.yaml`) extends what the guard knows: a runner it declares makes the
//! command after it a command position, an install it declares is a package addition, a value
//! option it declares is no positional.

mod common;

use std::sync::Arc;

use common::*;
use forge_packs::adapter::Adapters;
use forge_packs::cli::Commands;

fn grammar(root: &std::path::Path) -> Arc<Commands> {
    Arc::new(Commands::of(&Adapters::load(root).expect("adapters load")))
}

#[test]
fn a_project_adapter_extends_the_commands_the_guard_reads() {
    let set = guard_set();
    let project = repo(&[(
        ".forge/adapters/acme.yaml",
        "tool: \"acme\"\ncommands:\n  acme:\n    options: {value: [--profile]}\n    subcommands:\n      - {sub: [exec], does: run}\n      - {sub: [get], does: add}\n",
    )]);
    let with = |cmd: &str| {
        set.evaluate(
            cmd,
            &ctx(project.path()).with_grammar(grammar(project.path())),
        )
    };
    let builtin = |cmd: &str| set.evaluate(cmd, &ctx(project.path()));
    // a runner: what it runs is a command position
    assert_eq!(builtin("acme exec git push --force").decision(), "");
    assert_eq!(with("acme exec git push --force").decision(), "deny");
    assert_eq!(
        with("acme --profile prod exec git push --force").decision(),
        "deny"
    );
    // an install that names a package asks
    let v = with("acme get left-pad");
    assert_eq!(v.decision(), "ask");
    assert!(
        v.verdict()
            .unwrap()
            .reason
            .ends_with("Here: it adds left-pad."),
        "{v:?}"
    );
    assert_eq!(builtin("acme get left-pad").decision(), "");
    // the built-in commands are still read
    assert_eq!(with("npx cowsay").decision(), "ask");
}

#[test]
fn a_project_adapter_replacing_a_packs_replaces_its_commands() {
    let set = guard_set();
    // the project's uv: no `uv pip install` among its subcommands
    let project = repo(&[(
        ".forge/adapters/uv.yaml",
        "tool: \"uv\"\ncommands:\n  uv:\n    subcommands:\n      - {sub: [run], does: run}\n",
    )]);
    let ctx = || {
        ctx(project.path())
            .with_fact("python.pm", "poetry")
            .with_grammar(grammar(project.path()))
    };
    assert_eq!(set.evaluate("uv pip install httpx", &ctx()).decision(), "");
    // uvx, which uv's adapter declared, went with it
    assert_eq!(set.evaluate("uvx cowsay", &ctx()).decision(), "");
    assert_eq!(
        set.evaluate("uv run pip install httpx", &ctx()).decision(),
        "deny"
    );
}
