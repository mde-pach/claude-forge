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
   after the program name. Its one list of the agent's commands (`hook`, `internal`, `serve`, `types`, `use`,
   `pack …`) is the hooks' too (09.46).
4. The version launcher runs: `forge_launcher::launch`. `cli.rs` says what each command is to it
   (`Command::launch`); `self`, `--user` commands and user-level hooks always run the installed Forge (12.50, 12.51). When the launcher runs this Forge anyway and has a note to give, it
   goes in the `Context` (`launcher`): a report command (`check`, `status`, `explain`) shows it in its report, the
   other commands print it on stderr as `forge: note: …` (11.8). A hook gets it in the same `Context`, and
   SessionStart shows it as `systemMessage` (09.30).
5. The command runs:

   | Command | Goes to |
   |---|---|
   | `apply`, `remove`, `status`, `explain`, `diff`, `check`, `use`, `pack validate/test/dump`, `self update`, `types` | the forge-app use case, with one `Context` |
   | `hook [--user] <event>` | `forge_app::hook::run`, with the same `Context`, the level, the event and stdin |
   | `serve <words>` | `forge_app::servers::serve`, which prepares the server from the project's plan and runs `forge_services::serve` |
   | `internal download-forge <version>` | `forge_launcher::background_download` |
   | `internal <name>` | the function of that name as a run calls it (`forge_check::Engine`: an engine function or a pack check), with JSON on stdin and stdout |

6. The exit code follows 11.31. A use case's `Exit` becomes its code. An `AppError` prints `forge: <error>` on
   stderr and exits 2. A closed stdout exits 141 quietly. A clap usage error prints its first line as
   `forge: <error>` and exits 2. Help and `--version` go to stdout and exit 0.

## Modules

| Module | Holds |
|---|---|
| `main.rs` | The steps above and the mapping from flags to use cases. |
| `cli.rs` | The clap definitions, plus `renders_a_report` (11.8) and `launch` (11.35, 12.25). |
| `terminal.rs` | forge-app's ports over this process: `Out` (stdout for reports, `forge: ` on every stderr line) and `Prompt` (questions on stderr, answers on stdin, echo off for secrets). |
| `code.rs` | The `Registry` (`forge_ecosystems::register` and `forge_extensions::register`; forge-sdk makes it forge-model's `EcosystemCode`, resolution 163). |
| `internal.rs` | `forge internal download-forge`. |

## Not wired yet

Each of these needs a change in another crate:

- **Recorded notes lose the kind of their `about`.** `NoteStore` keeps `about` as a plain string, but forge-core's
  `NoteSubject` needs to know what kind of id it is. `HookNotes` therefore puts it at the start of the text
  (`<about>: <text>`). The text line reads the same, but in JSON `about` is `null`.
- **12.51 is decided here.** The launcher's `Command::classify` ignores `--user`, so this crate skips the launcher
  for `--user` commands. That decision belongs in forge-launcher.
- **`forge types <op>` takes the unit as a hidden `--unit <dir>`** (default: the root). Spec 11 names no way to
  give the unit.
