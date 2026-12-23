# forge-guard

Layer 2 of Forge: the command model and the policy deciders. It reads a Bash command line into the simple commands
it runs, judges tool calls against the active policies (permissions, command guards, behaviours), combines the
answers with the one precedence. Normative behaviour: spec chapter 04
("Policies"), the command model format of chapter 06, and 09.41–09.48 for how PreToolUse uses the answers.

Pure: no file system, process, environment or clock. What a decider needs from the project and the machine comes
through the caller's `Surroundings`; the moment comes as a `Moment`; behaviour states come in and go out as values.

## Modules

| Module | Holds |
|---|---|
| `model` | `CommandModels`: forge-packs' command models (`model::command::Command`, each `commands/<cmd>.yaml` read once), found by name, alias or versioned name (`python3.12`). |
| `line` | `Line::parse`: tree-sitter-bash, then a walk that follows lists, pipelines, subshells, substitutions, compound bodies, and from the models: wrappers (`sudo`, `env`, `xargs`, …) and runners (`npx`, `uv run`, `python -m`) as command positions, and the command lines a model `runs` (script options `sh -c` / `env -S`, its input, its arguments `eval`, nested words `find -exec … ;`), `cd`; a plain tokenizer when the tree has a syntax error, or when a `{` is followed (after digits, or a `1..` range start) by a character past U+00FF, which tree-sitter-bash 0.25.1's scanner reads out of bounds (tree-sitter-bash#361). `args`: the one reading of a command's options, over its model's vocabulary (wrapper, shell and stdin options are classes of it). `Call` reads one command position through its model. |
| `matcher` (private) | How a `CommandMatcher` (forge-packs `model::guard`), the structural matcher of guards and call matchers, holds on a line (04.110). |
| `decider` (private) | The engine deciders `ephemeral-exec`, `package-add`, `package-manager`, `pre-turn-changes` (one table of name, declaration and function; `builtins()` gives the declarations to register); `installs()` for rules reading install commands (04.40). |
| `permission` (private) | `PermissionRule`: `Tool(specifier)` read as Claude Code reads it (04.96): a file tool's (forge-packs' `FileTool`) path pattern, a command tool's command line, any other tool's specifier as written. A path pattern that does not compile is an error, never a pattern that silently matches nothing. |
| `behaviour` (private) | Counting per behaviour policy: classify a call without reading state, then step a `BehaviourState`. |
| `guard` | `Guard`: models + active policies compiled; `decide` → `CallDecision { answer, verdicts, effects }`. |
| `answer` | `Verdict`, `Reason` (renders ` Here: <detail>.`), `Origin`, `Answer`, and `precedence`. |

## Public API

- `CommandModels::from_catalog(&Catalog)` / `new(iter of (CommandId, Command))`.
- `Guard::new(models, active_policies, Permissions::{Hooked, All})` — `Hooked` for PreToolUse (only `via: hook`
  permissions), `All` for `forge explain` and policy tests.
- `guard.judge(&ToolCall { tool, act, adds }, &Context) -> Judged`: what holds whatever the session counted. `act` is
  `Act::Command(&Line)`, `Act::Files(FileTool, paths)` (a file tool, or a tool server's read/edit as `Read`/`Edit`,
  04.97) or `Act::Other(specifier)`. `tool` is the host's tool name; the guard knows no tool name of its own. When
  `counts()`, `Judged::count(&mut BehaviourStates, now) -> Vec<Verdict>` is the one transition that counts the call and
  answers from the counts as they are then (04.118, 04.119): the caller makes it under the counts' lock.
  `Judged::decision(counted) -> CallDecision` puts the two together.
- `precedence(verdicts) -> Answer`: callers combining other answers (a server tool's refusal, the test-edit ask)
  add their `Verdict`s and call it again; the result does not depend on order.
- `installs(&Line, &CommandModels, &Context) -> Vec<Install>`.

## Invariants

- No command, tool or pack name in this crate. The only names it knows are the shell's builtins that move the
  directory, set variables or print (`cd`, `pushd`, `popd`, `echo`, `export`/`declare`/…); every other command,
  `eval` and `find -exec` included, is known through its model (`interprets`, `nested`).
- Parsing never fails; nested scripts are followed 8 levels deep.
- One policy gives at most one verdict (its deny entries before its ask entries); `precedence` alone combines them.
- Reasons never carry a rule id: the `Origin` is for the person and the logs.
- Tested in `tests/guard.rs`: rstest tables of command lines and file calls through `Guard::judge`, and properties of
  `Line::parse` (never panics; a quoted word reads back as one word). The behaviour suite checks one line of each
  behaviour through the hook.
