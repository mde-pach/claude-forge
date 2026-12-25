# forge-guard

Layer 2 of Forge: the command model and the policy deciders. It reads a Bash command line into the simple commands
it runs, judges tool calls against the active policies (commands, files, tools, repeated calls), combines the
answers with the one precedence. Normative behaviour: spec chapter 04
("Policies"), the command model format of chapter 06, and 09.41–09.48 for how PreToolUse uses the answers.

Pure: no file system, process, environment or clock. What a decider needs from the project and the machine comes
through the caller's `Surroundings`; the moment comes as a `Moment`; call counts come in and go out as values.

## Modules

| Module | Holds |
|---|---|
| `model` | `CommandModels`: forge-packs' command models (`forge_packs::hook`), found by name, alias or versioned name (`python3.12`). |
| `line` | `Line::parse`: tree-sitter-bash, then a walk that follows lists, pipelines, subshells, substitutions, compound bodies, and from the models: wrappers (`sudo`, `env`, `xargs`, …) and runners (`npx`, `uv run`, `python -m`) as command positions, and the command lines a model `runs` (script options `sh -c` / `env -S`, its input, its arguments `eval`, nested words `find -exec … ;`); `flow` says where each statement may run after a `cd` (04.101), `files` which files a command names; a plain tokenizer when the tree has a syntax error, or when a `{` is followed (after digits, or a `1..` range start) by a character past U+00FF, which tree-sitter-bash 0.25.1's scanner reads out of bounds (tree-sitter-bash#361). `args`: the one reading of a command's options, over its model's vocabulary (wrapper, shell and stdin options are classes of it). `Call` reads one command position through its model. |
| `matcher` (private) | How a command a policy tells (`CommandMatcher`, forge-packs `model::command_pattern`) holds on a line (04.110); its options are read by `line`'s one tokenizer, with the command models. |
| `decider` (private) | The engine deciders `ephemeral-exec`, `package-add`, `package-manager`, `pre-turn-changes` (one table of name, declaration and function; `builtins()` gives the declarations to register); `installs()` for rules reading install commands (04.40). |
| `touch` | `Act`: what a call does: what makes it (`Deed`) and the files it names. `File`: one of them, with what the call does to it (`Touch`), whether it is named as a file or as a command's word, and every path it may be. A command's files are told as its line is parsed (`Line::files`), a file or server tool's from its paths; `Act::followed` adds where the caller says links lead. The one answer the rest reads (04.96, 04.97, 04.123, 09.42, 09.90). |
| `permission` (private) | Whether a forge-packs `PermissionRule`, read at load, covers a call (04.96): a file tool's path pattern, a command tool's command line, any other tool's specifier as written. |
| `repeated` (private) | Counting for the policies on repeated calls: classify a call without reading state, then step its `CallCounts`. |
| `guard` | `Guard`: models + the policies in effect; `judge` → `Judged`, whose `verdicts` are every policy's. |
| `answer` | `Verdict`, `Reason` (renders ` Here: <detail>.`), `Origin`, `Answer`, and `precedence`. |

## Public API

- `Guard::new(models, policies, Permissions::{Hooked, All})`: the policies in effect as id and `Judges`, from the
  catalog or from the session's snapshot, whose values are of the same types; every pattern was compiled at load.
  `Hooked` for PreToolUse (without what is `via: settings`), `All` for `forge explain` and policy tests.
- `guard.judge(&ToolCall { tool, act, adds }, &Context) -> Judged`: what holds whatever the session counted. `act` is
  made by `Act::command(&Line)`, `Act::tool(FileTool, paths, &Start)`, `Act::served(Option<FileTool>, paths, &Start)` (a
  server's tool: the file tool it is declared as, or none when it may do either, 04.97) or `Act::other(specifier)`. `tool` is the host's tool name; the guard knows no tool name of its own. When
  `counts()`, `Judged::count(&mut AgentCounts, now) -> Vec<Verdict>` is the one transition that counts the call and
  answers from the counts as they are then (04.118, 04.119): the caller makes it under the counts' lock.
  `Judged::verdicts(counted) -> Vec<Verdict>` puts the two together.
- `precedence(verdicts) -> Answer`: callers combining other answers (a server tool's refusal, the test-edit ask)
  add their `Verdict`s and call it again; the result does not depend on order.
- `installs(&Line, &CommandModels, &Context) -> Vec<Install>`.

## Invariants

- No command, tool or pack name in this crate. The only names it knows are the shell's builtins that move the
  directory, set variables or print (`cd`, `pushd`, `popd`, `echo`, `export`/`declare`/…); every other command,
  `eval` and `find -exec` included, is known through its model (its operands and kinds of option).
- Parsing never fails; nested scripts are followed 8 levels deep.
- One policy gives at most one verdict (its deny entries before its ask entries); `precedence` alone combines them.
- Reasons never carry a rule id: the `Origin` is for the person and the logs.
- Tested in `tests/guard.rs`: rstest tables of command lines and file calls through `Guard::judge`, and properties of
  `Line::parse` (never panics; a quoted word reads back as one word). The behaviour suite checks one line of each
  behaviour through the hook.
