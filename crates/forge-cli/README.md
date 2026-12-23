# forge-cli

Layer 6 of Forge: the command line and the composition root. It builds the binary `claude-forge`. The installer
also links it as `forge` (spec 12.5, 12.12), and help and `--version` use the name it was invoked as (11.15). This
crate makes no decisions. It builds the World and the registries once, parses the command line, hands the command to
the crate that owns it, and turns the result into output and an exit code.

## One run

1. `World::from_process()`. The environment snapshot includes `current_exe` (resolution 62). If there is no cache
   or state root, the command fails with `forge: cannot find a home directory…` and exit 2, but a hook exits 0
   silently (12.43).
2. clap parses the arguments (`cli.rs`). Every command, flag and hidden command of spec 11 is defined there, and
   the help texts come from the spec.
3. The agent's refusal (11.30) runs before anything else, through `forge_app::check::refuse_agent` with the words
   after the program name, whether or not clap knows the line. Who may run each command is one table in forge-app,
   which the hooks read too (09.46).
4. The version launcher runs: `forge_launcher::launch`. `cli.rs` says what each command is to it
   (`Command::launch`): `self`, `--user` commands, user-level hooks and what Forge started for itself (`exec`,
   `internal`, `types`, `reap`) run the installed Forge (11.35, 12.50, 12.51). When the launcher runs this Forge
   anyway and has a note to give, it goes in the `Context` (`launcher`): a report command (`check`, `status`, `explain`) shows it in its report, the
   other commands print it on stderr as `forge: note: …` (11.8). A hook gets it in the same `Context`, and
   SessionStart shows it as `systemMessage` (09.30).
5. The command runs:

   | Command | Goes to |
   |---|---|
   | `apply`, `remove`, `status`, `explain`, `diff`, `check`, `use`, `pack validate/test/dump`, `self update`, `types` | the forge-app use case, with one `Context` |
   | `hook [--user] <event>` | `forge_app::hook::run`, with the same `Context`, the level, the event and stdin |
   | `statusline` | `forge_app::hook::statusline`, with Claude Code's input from stdin (11.43) |
   | `activate`, `exec <tool> <name> [args…]` | `forge_app::activate`, `forge_app::exec`: the agent's shell (09.115, 06.102) |
   | `serve <words>` | `forge_app::servers::serve`, which prepares the server from the project's plan and runs `forge_services::serve` |
   | `internal download-forge <version>` | `forge_launcher::background_download` |
   | `reap` | `forge_core::world::proc::reap`: the watcher of a Forge process's children (08.68) |
   | `internal <name>` | the function of that name as a run calls it (`forge_check::Engine`: an engine function or a pack check), with JSON on stdin and stdout |

6. The exit code follows 11.31. A use case's `Exit` becomes its code. An `AppError` prints `forge: <error>` on
   stderr and exits 2. A closed stdout exits 141 quietly. A clap usage error (a missing subcommand included) prints its first line as
   `forge: <error>` and exits 2. Help and `--version` go to stdout and exit 0.

## Modules

| Module | Holds |
|---|---|
| `main.rs` | The steps above and the mapping from flags to use cases. |
| `cli.rs` | The clap definitions, plus `renders_a_report` (11.8) and `launch` (11.35, 12.25). |
| `terminal.rs` | forge-app's ports over this process: `Out` (stdout for reports, `forge: ` on every stderr line) and `Prompt` (questions on stderr, answers on stdin, echo off for secrets). |
| `tour.rs` | `Prompt::tour`: apply's questions on the whole terminal (10.79–10.84), drawn with ratatui. |
| `held.rs` | What is printed while the tour has the terminal, written once it ends (10.79). |
| `code.rs` | The `Registry` (`forge_ecosystems::register` and `forge_extensions::register`; forge-sdk makes it forge-model's `EcosystemCode`, resolution 163). |
| `internal.rs` | `forge internal download-forge`. |
