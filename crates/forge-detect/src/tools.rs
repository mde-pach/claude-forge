//! The tools a check names, as placement needs them: which audited tools it depends on and
//! whether it may run inside a workspace package. The tools are the adapters' (§16): a check
//! names one by its name (`named`), or by calling a builtin that runs it (`run_by`).

use std::sync::LazyLock;

use fancy_regex::Regex;
use forge_packs::adapter::{Adapters, Named, Runner, ToolEntry};
use forge_packs::model::CheckTarget;

fn escape(t: &str) -> String {
    fancy_regex::escape(t).into_owned()
}

/// A tool's patterns: its name in a command, and the builtin calls that run it.
struct Patterns {
    tool: String,
    runner: Runner,
    pick: bool,
    forge_do_only: bool,
    name: Regex,
    run_by: Vec<Regex>,
}

fn patterns(entries: &[ToolEntry]) -> Vec<Patterns> {
    entries
        .iter()
        .map(|e| {
            let lead = match e.named {
                Named::Command => r"(?:^|[;&|(`]|\$\(|\b(?:then|do|else)\s|\bforge_do\s)[\t ]*",
                Named::Word => r"(?:^|[\s;&|(`]|\$\()",
                Named::ForgeDo => r"\bforge_do[\t ]+",
            };
            Patterns {
                tool: e.tool.clone(),
                runner: e.runner,
                pick: e.pick,
                forge_do_only: e.named == Named::ForgeDo,
                name: Regex::new(&format!("(?m){lead}{}(?=$|[\\s;&|)`])", escape(&e.tool)))
                    .expect("tool regex"),
                run_by: e
                    .run_by
                    .iter()
                    .map(|b| Regex::new(&format!(r"\b{}\b", escape(b))).expect("builtin regex"))
                    .collect(),
            }
        })
        .collect()
}

/// The patterns of `adapters`' tools: the built-in ones compiled once.
fn with_patterns<T>(adapters: &Adapters, f: impl FnOnce(&[Patterns]) -> T) -> T {
    static BUILTIN: LazyLock<Vec<Patterns>> =
        LazyLock::new(|| patterns(&Adapters::builtin().entries()));
    if adapters.builtin_only() {
        f(&BUILTIN)
    } else {
        f(&patterns(&adapters.entries()))
    }
}

/// The runtime word a pack writes after a helper (`forge_helper python new_deps.py`): the
/// helpers are builtins of Forge, so it names no tool the check needs.
static HELPER_RUNTIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(forge_(?:helper|ratchet))[\t ]+(?:python3?|bun|node)(?=$|[\s;&|)`])")
        .expect("helper runtime regex")
});

fn named_in(pats: &[Patterns], cmd: &str) -> Vec<String> {
    let cmd = HELPER_RUNTIME.replace_all(cmd, "$1");
    let cmd = cmd.as_ref();
    let mut found: Vec<(usize, &str)> = pats
        .iter()
        .filter_map(|p| {
            p.name
                .find(cmd)
                .ok()
                .flatten()
                .map(|m| (m.start(), p.tool.as_str()))
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, t)| t.to_string()).collect()
}

/// Tools invoked as commands in a shell string, in order of first use.
pub fn tools_in_command(adapters: &Adapters, cmd: &str) -> Vec<String> {
    with_patterns(adapters, |pats| named_in(pats, cmd))
}

/// The tools a check target runs: named in its commands, or run by the builtins it calls.
pub fn check_tools(adapters: &Adapters, t: &CheckTarget) -> Vec<String> {
    let commands: Vec<&str> = t.commands().collect();
    tools_of_commands(adapters, &commands)
}

/// The tools shell commands run: named as commands, in order of first use, then those the
/// builtins they call run. The one list of the checker, the planner and the person's report.
pub fn tools_of_commands(adapters: &Adapters, commands: &[&str]) -> Vec<String> {
    with_patterns(adapters, |pats| {
        let mut out: Vec<String> = Vec::new();
        for c in commands {
            for tool in named_in(pats, c) {
                if !out.contains(&tool) {
                    out.push(tool);
                }
            }
        }
        for p in pats {
            let runs = p
                .run_by
                .iter()
                .any(|re| commands.iter().any(|c| re.is_match(c).unwrap_or(false)));
            if runs && !out.contains(&p.tool) {
                out.push(p.tool.clone());
            }
        }
        out
    })
}

/// The audited tools (an adapter with an `audit`) a check depends on.
pub fn audited_tools(adapters: &Adapters, t: &CheckTarget) -> Vec<String> {
    let entries = adapters.entries();
    check_tools(adapters, t)
        .into_iter()
        .filter(|n| entries.iter().any(|e| e.audit && e.tool == *n))
        .collect()
}

/// Whether a tool is the project's own (its adapter's runner).
pub fn project_tool(adapters: &Adapters, tool: &str) -> bool {
    with_patterns(adapters, |pats| {
        pats.iter()
            .any(|p| p.tool == tool && p.runner == Runner::Project)
    })
}

/// Whether a check command's word for the tool runs it through Forge (`forge_exec_tool`, §16.1):
/// the project's own, Forge's pinned release, or a tool whose adapter picks another one where
/// the project uses it (Terraform's OpenTofu). A tool only `forge_do` names is never a word.
pub fn wrapped_tool(adapters: &Adapters, tool: &str) -> bool {
    with_patterns(adapters, |pats| {
        pats.iter()
            .any(|p| p.tool == tool && !p.forge_do_only && (p.runner != Runner::Path || p.pick))
    })
}

/// Builtins that work the same from any directory.
const CWD_AGNOSTIC_HELPERS: &[&str] = &["forge_do", "forge_exec_tool", "forge_state_file"];

/// Whether a check may run inside workspace packages: it runs a project tool and no builtin
/// other than the directory-agnostic ones.
pub fn per_package(adapters: &Adapters, t: &CheckTarget) -> bool {
    static HELPER: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\bforge_[a-z_]+").expect("regex"));
    let text: Vec<&str> = t.commands().collect();
    let text = text.join("\n");
    HELPER
        .find_iter(&text)
        .all(|m| CWD_AGNOSTIC_HELPERS.contains(&m.as_str()))
        && check_tools(adapters, t)
            .iter()
            .any(|x| project_tool(adapters, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(cmd: &str) -> Vec<String> {
        tools_in_command(&Adapters::builtin(), cmd)
    }

    /// A local adapter of a tool whose name is a common word names it only through forge_do.
    #[test]
    fn a_forge_do_only_tool_is_named_by_forge_do() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".forge/adapters");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("build.yaml"),
            "tool: build\nverified: \"1.0.0\"\nrunner: project\nnamed: forge-do\nusage: null\nranges:\n  - {from: \"1.0.0\", source: \"its docs\", ops: {check: \"--check\"}}\n",
        )
        .unwrap();
        let a = Adapters::load(d.path()).unwrap();
        assert!(tools_in_command(&a, "make build && echo build").is_empty());
        assert_eq!(tools_in_command(&a, "forge_do build check"), ["build"]);
        // its name is no shell function: only forge_do runs it
        assert!(!wrapped_tool(&a, "build"));
    }

    #[test]
    fn names_in_commands() {
        assert_eq!(
            named("forge_do ruff lint {files} && pytest -q"),
            ["ruff", "pytest"]
        );
        assert!(named("echo the pnpm field").is_empty());
        assert_eq!(named("cd x && pnpm install"), ["pnpm"]);
    }

    /// The helpers are builtins: the runtime word after them is an argument, not a tool.
    #[test]
    fn a_helpers_runtime_is_not_a_tool() {
        assert!(named("forge_helper python new_deps.py $FORGE_COOLDOWN_SECONDS").is_empty());
        assert!(named("forge_advise forge_helper bun public_api.mjs").is_empty());
        assert!(named("forge_ratchet bun ratchet.mjs").is_empty());
        assert!(named("forge_ratchet python ratchet.py").is_empty());
        assert_eq!(
            named("forge_helper python fk_index.py && python -m x"),
            ["python"]
        );
        assert!(
            tools_of_commands(&Adapters::builtin(), &["forge_helper bun new_deps.mjs 0"])
                .is_empty()
        );
    }

    /// A builtin that runs a tool names it (its adapter's `run_by`).
    #[test]
    fn builtins_run_their_tools() {
        let a = Adapters::builtin();
        assert_eq!(tools_of_commands(&a, &["forge_lock pnpm"]), ["pnpm"]);
        assert_eq!(
            tools_of_commands(&a, &["forge_do redocly lint $specs"]),
            ["redocly", "bun"]
        );
        assert_eq!(
            tools_of_commands(&a, &["forge_import_linter"]),
            ["lint-imports"]
        );
    }
}
