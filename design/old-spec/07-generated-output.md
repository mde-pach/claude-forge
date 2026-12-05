## 7. Generated output

`forge apply` writes, and nothing else:

- in the repository (the level's directory at user level), Forge's own files: the rules files (§7.1), settings entries in `.claude/settings.json`, `.claude/settings.local.json` and `.mcp.json` (§7.2, §7.3, §7.5; the MCP servers the packs declare, §8.2), the MCP servers' project files (Serena's `.serena/project.yml` and `.serena/.gitignore`), the commit-time check when consented (§7.6), and the lock (§12);
- the setup offers the person accepts (§3.5): their edits to the project's own files and the commands they run (dependencies added with the package manager, a lock created). These are the project's from then on;
- outside the repository: Forge's review agent in Claude Code's user config (`~/.claude/agents/quality-reviewer.md`, §9), this machine's record of its `.claude/settings.local.json` entries (`local-settings.json`, §7.5) and its state, and the tools it provisions in its cache (§17).

The files it writes into the project are then formatted as the project's own formatters would (`Checker::format_files`: each through the `format_stdin` filter of each active check covering it, its adapter's `format-stdin`, §16): the committed settings files and an offer's edits, so the project's format check (`biome ci`, `prettier --check`) does not fail on them. A file no formatter covers, one a formatter fails on, and a `.json` file the formatter would leave invalid are left as written. Test: `crates/forge-cli/tests/spec_cli.rs::apply_formats_what_it_writes_with_the_projects_formatter`.

### 7.1 Rules files

- Each active pack whose context renders non-empty (§5.4) produces `.claude/rules/forge-<pack-id>.md`, with `/` in the id replaced by `-`. These are the only text Forge writes that the agent reads.
- A file holds the rendered items, each on its own lines, in the order the pack lists them. The first file (by name) without `paths:` frontmatter starts with the line `These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.` and a blank line; Claude Code loads it with every other rules file. When every file has `paths:` frontmatter, each starts with that line.
- A pack that applies only to some workspace packages (§5.3) gets `paths:` frontmatter, so Claude Code loads the file only for those packages' files:

  ```
  ---
  paths:
    - "<dir>/**"
  ---
  ```

- The text depends only on the repository's content: the active packs, the files, the declared dependencies and the facts of §5.4. It never depends on what is installed on the machine, so the committed file is true for every teammate.
- A rules file of a pack that is no longer active, or whose context no longer renders, is deleted by the next `apply`.

### 7.2 Permission and sandbox entries

Appended to the level's settings file, each recorded in the lock:

- `permissions.ask`, always: project level `Edit(.forge/**)`, `Edit(forge.yaml)`, `Edit(forge.lock)`, `Edit(.claude/rules/forge-*.md)`; user level `Edit(~/.claude/forge-user.lock)` (the lock in the config directory, `//<path>` when that directory is outside the home directory).
- `permissions.deny` / `permissions.ask` entries from the active rules' `permission` targets decided by the settings (`via: settings`, §6.2). A target the hook decides (`via: hook`) writes no entry: Claude Code would refuse the call first, without its reason (§9.6).
- `permissions.allow` `Bash(claude-forge use *)`, at project level where the project has an active capability: the agent loads an on-demand capability without a permission prompt (§20.6).
- At user level, `sandbox.<path>` from `sandbox` targets: an array value appends each item; a scalar is set only when the key is absent. Forge never changes a value the person set. On Linux, when `bwrap` or `socat` is not on PATH, `apply` and `status` add the note (test: `crates/forge-cli/src/project/mod.rs` unit `the_sandbox_note_names_what_is_missing`) `Claude Code's sandbox is turned on but cannot run here (<missing> not installed; e.g. apt install bubblewrap socat): Claude Code runs commands without it.`: Claude Code turns the sandbox off there and says so only on its own stderr.
- At project level, `sandbox.<path>` from `sandbox` targets goes to `.claude/settings.local.json` whatever `--local` says: the user level turns the sandbox on; a project's rule adds what its own commands need, and its values may be this machine's (Claude Code merges the arrays of every settings file, and the local file's scalars win over the user's). `apply` shows that file's diff (`forge: .claude/settings.local.json (this machine's settings, not committed):`) without asking, and records these entries in this machine's state, not in the committed lock (§12), so `forge.lock` is the same on every machine. A value `{<name>}` naming one of the packs' sandbox values (the builtin data `sandbox_values`, §6.4) stands for that value of this machine, found by its `code` when `apply` plans the settings (forge-ecosystems: below the render layer, as the ecosystems' code is); with none found the entry is left out and `apply` warns the value's `missing`. The docker pack's `{docker-socket}` is this machine's Docker socket, found without starting a process: `DOCKER_HOST` when it names a socket; else, of the data's `sockets` in their order, the first that is a socket a daemon answers on (`GET /_ping`), else the first that is a socket: rootless Docker (`$XDG_RUNTIME_DIR/docker.sock`), Podman (`$XDG_RUNTIME_DIR/podman/podman.sock`, the machine's `$TMPDIR/podman/*-api.sock` or `~/.local/share/containers/podman/machine/podman.sock`), the Docker CLI's current context (`DOCKER_CONTEXT` or `config.json`'s `currentContext`, its endpoint read from `contexts/meta/*/meta.json`), Docker Desktop (`~/.docker/run/docker.sock`, `~/.docker/desktop/docker.sock`), OrbStack (`~/.orbstack/run/docker.sock`), Colima (`~/.colima/default/docker.sock`, `~/.colima/docker.sock`), Rancher Desktop (`~/.rd/docker.sock`) and `/var/run/docker.sock`. The entry lists the socket, the file it links to, and each of those paths that is the same socket (Docker Desktop's `/var/run/docker.sock`), a path under the home directory written `~/…`. With none found, `apply` warns `no Docker socket found on this machine (…)`. A `sandbox` target with `os` adds its entry only where Claude Code's sandbox runs on that system (`macos`, `linux`; test: `crates/forge-render/tests/sandbox.rs`): the two sandboxes differ. `testcontainers/sandbox-docker` has macOS entries only. On macOS, Claude's sandboxed test runs reach Docker through `network.allowUnixSockets` (`{docker-socket}`) and the containers' published ports, Ryuk's included, through `network.allowLocalBinding` (https://code.claude.com/docs/en/settings-reference#sandbox-network-allowunixsockets); the two are needed and enough (test: `crates/forge-cli/tests/sandbox_testcontainers.rs`, opt-in, which runs a Testcontainers Postgres test in Python and in Node under `srt` with the entries `apply` wrote). The socket gives code in the tests control of the Docker daemon, and so whatever the daemon can reach (a container that mounts the home directory); the guard rules (`safety/docker-privileged`, `safety/docker-volumes`) still refuse such `docker` commands when Claude types them. Images are pulled by the daemon, outside the sandbox, so no registry domain is added; a credential helper the Docker configuration names (`credsStore`, `credHelpers`) runs inside the sandbox when Testcontainers looks up the registry's credentials, and `docker-credential-osxkeychain` answers there as outside it. On Linux no sandbox entry lets a test reach a container: the sandbox runs each command in a network namespace of its own, whose only way out is Claude Code's HTTP and SOCKS proxies, which database drivers do not use; `allowUnixSockets` is ignored there, and `allowAllUnixSockets` lets the command reach the Docker API but not the ports the containers publish on the host's loopback (nor the Docker bridge, nor Docker over TCP through the proxy, nor `TESTCONTAINERS_HOST_OVERRIDE`); the same opt-in test, on Linux, checks that each test command fails in the sandbox, with apply's settings and with `allowAllUnixSockets`). So on Linux the rule writes nothing, and `apply` and `status` say (the rule's `notes`, §6.2, for `os: linux`) that tests that use Testcontainers fail when Claude runs them in the sandbox there (`Claude Code's sandbox on Linux cannot reach Docker's containers …`); Stop's checks run the tests outside the sandbox.

### 7.3 Hook entries

Each Claude Code event Forge uses gets one matcher group, appended to `hooks.<Event>` of the settings file. Every command is the wrapper of §7.4 for one `forge hook` event.

Project level:

| Claude Code event | Matcher | `forge hook` event | Timeout | Options |
|---|---|---|---|---|
| SessionStart | `startup\|resume\|clear\|compact` | `session-start` | 10 s | |
| UserPromptSubmit | | `user-prompt-submit` | 10 s | |
| PreToolUse | `Bash` | `pre-tool-use` | 180 s | `onFailure: "block"` |
| PreToolUse | `Read\|Edit\|Write\|MultiEdit\|NotebookEdit\|Grep\|Glob\|mcp__serena__.*` | `pre-tool-use` | 180 s | |
| PostToolUse | `Edit\|Write\|MultiEdit\|NotebookEdit\|Bash\|mcp__serena__.*` | `post-tool-use` | 60 s | |
| | | `post-tool-use-typecheck` | 300 s | `asyncRewake: true` |
| PostToolUseFailure | `Bash` | `post-tool-use-failure` | 60 s | |
| | | `post-tool-use-typecheck` | 300 s | `asyncRewake: true` |
| PostToolBatch | | `post-tool-batch` | 30 s | |
| Stop | | `stop` | 600 s | |
| PermissionRequest | | `permission-request` | 180 s | |
| SessionEnd | | `session-end` | 10 s | |
| PreToolUse | `*` | `agents` | 30 s | |
| PostToolUse | `Agent\|Task` | `agents` | 30 s | |
| SubagentStart | `quality-reviewer` | `agents` | 30 s | |
| SubagentStop | `quality-reviewer` | `agents` | 30 s | |

User level:

| Claude Code event | Matcher | `forge hook` event | Timeout | Options |
|---|---|---|---|---|
| PreToolUse | `Bash` | `user-pre-tool-use` | 180 s | `onFailure: "block"` |
| PreToolUse | `Read\|Edit\|Write\|MultiEdit\|NotebookEdit\|Grep\|Glob\|mcp__serena__.*` | `user-pre-tool-use` | 180 s | |
| PermissionRequest | | `user-permission-request` | 180 s | |
| Notification | `permission_prompt\|idle_prompt` | `user-notification` | 5 s | |
| PreToolUse | `Agent\|Task\|Read\|Grep\|Glob\|SubagentHandback\|SendMessage\|mcp__serena__.*` | `user-agents` | 30 s | |
| PostToolUse | `Agent\|Task` | `user-agents` | 30 s | |
| SubagentStart | `quality-reviewer` | `user-agents` | 30 s | |
| SubagentStop | `quality-reviewer` | `user-agents` | 30 s | |

- The `agents` entries run Forge's reviewer (§8.13).
- The `user-` events answer from the user-level setup's own rules, so a project with both setups runs each once.
- The 180 s timeouts leave room for a reviewer when nobody is there to answer an ask (§9.5); the usual answer takes milliseconds.
- `onFailure: "block"` on the Bash guard makes a crash or a missing binary block the command (§2.3). The wrapper of §7.4 exits 0 when Forge is not installed, so a teammate without Forge is not blocked.

The packs' MCP servers' tools (`mcp__<server>__.*` for each built-in adapter's `mcp`, §17.8: Serena's `mcp__serena__.*`) are in the file-tool, edit and reviewer matchers: the guard, the internals refusal and the test-edit ask before them, the checks after their edits. The matchers are the engine's tools followed by the servers', a literal Forge's build makes from the built-in adapters.

### 7.4 The hook wrapper

Each entry's `command` is `sh -c '<script>'`, so it means the same whatever shell Claude Code uses. The script calls `claude-forge`:

- for `session-start`: `command -v claude-forge >/dev/null 2>&1 || { printf "<json>\n"; exit 0; }; exec claude-forge hook session-start`, where `<json>` is `{"systemMessage":"Forge is not installed, so this project's checks are off. Install it with: curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh"}` with its double quotes escaped and the apostrophe written as printf's `\047`;
- for every other event: `command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge hook <event>`.

When Forge is missing, the person sees the SessionStart message once (a synchronous hook's `systemMessage`, §2.4) and the agent sees nothing. The script is POSIX, uses only builtins on the missing path, and contains no single quote or backslash pair, so it also survives a shell such as fish.

### 7.5 Settings files

- Entries are edited into the file's text in place: comments, key order and layout of the rest of the file stay as the person wrote them. A file that is not a JSON(C) object is an error naming it.
- `apply` re-adds a recorded entry that went missing and removes recorded entries the plan no longer wants. It never touches an entry it did not add.
- `--local` writes to `.claude/settings.local.json`, whose changes are not confirmed (it is not shared). The entries of that file are recorded in this machine's state (`local-settings.json`), never in `forge.lock` (§12): with `--local` the lock records no settings entry.

### 7.6 The commit-time check

`apply` offers to check commits with `claude-forge check --changed` (§10), in one of two ways:

- **No hook manager.** Git's own pre-commit hook (`.git/hooks/pre-commit`, or the linked worktree's), created only when absent, with a yes at the prompt (`forge: create <path> running "claude-forge check --changed"?`), `--yes` or `--pre-commit`. Its content:

  ```sh
  #!/bin/sh
  # Generated by forge. Remove with forge remove.
  [ -z "$CLAUDECODE" ] || exit 0
  command -v claude-forge >/dev/null 2>&1 || { echo "forge: claude-forge is not installed, so this commit is not checked" >&2; exit 0; }
  exec claude-forge check --changed
  ```

  A commit Claude Code runs (`CLAUDECODE` set) goes through silently: the Stop check covers the agent's change, and Forge's command line refuses to run for the agent (§3). Without `claude-forge` on PATH it lets the commit through and says so. It is an owned file, recorded in the lock's `[files]`.
- **A hook manager**, found in rank order from the builtin data `hook_managers` (§6.4: one key per manager, a pack's: `husky` (typescript: `.husky/`, its block in `.husky/pre-commit`), `lefthook` (git: `lefthook.yml`/`lefthook.yaml`/`.lefthook.yml`), `pre-commit` (pre-commit: `.pre-commit-config.yaml`); a project's `.forge/builtins/hook_managers.yaml` replaces or adds one), else `core.hooksPath` inside the repository. Each entry gives `rank`, `detect` (the paths that say the project uses it, the first that exists being its config), `name` and `file` (how messages name it and the file the block goes in; default: the path found), `installed` (`hooks_path`: git's `core.hooksPath` is one of these; `hook`: git's pre-commit hook matches this regular expression), `install` (the command said when it is not installed) and `block`: `shell` (a line before the script's first top-level `exec` or `exit`), or `yaml` with `list` and `item` (Forge's entry appended to a top-level block list: pre-commit's `repos`) or `map`, `key`, `entry` and `unless` (Forge's key added under `<map[0]>.<map[1]>`, not beside a key of `unless`: lefthook's `pre-commit.commands.forge-check`, not beside `jobs`), `{check}` being the command the block runs. Forge adds one block between `# forge: begin (forge remove deletes this block)` and `# forge: end` that runs `claude-forge check --changed`: a local hook in `.pre-commit-config.yaml` and a `forge-check` command under `pre-commit` in lefthook, both running `sh -c '[ -z "$CLAUDECODE" ] || exit 0; command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge check --changed'`; `[ -n "$CLAUDECODE" ] || ! command -v claude-forge >/dev/null 2>&1 || claude-forge check --changed || exit 1` in a shell hook. Without Forge installed (a teammate's clone), or in a commit Claude Code runs, the block lets the commit through and prints nothing. The diff is shown first. Only `--pre-commit` or a yes at the terminal consents; `--yes` alone does not, because the file is the team's and usually tracked. The block is recorded in the lock's `[[blocks]]` with the sha256 of its lines.
- Nothing is offered when the manager's file already runs the check, when `core.hooksPath` is outside the repository, or without a terminal, `--yes` or `--pre-commit`.
- `apply` and `status` say when commits are not checked: `NOT INSTALLED, so commits are not checked. To install: <hint>`, or `<file> runs the check, but its hook manager is not installed in this clone, so commits are not checked. To activate: <command>`.
- `remove` deletes the hook it created, and takes its block out of the manager's file (deleting the file when Forge created it and nothing else is left). A block whose markers were changed, or with entries added inside it, is left in place with instructions.

### 7.7 User level

`forge apply --user` writes the user-level setup into Claude Code's user config directory: `$CLAUDE_CONFIG_DIR` when it is set, else `~/.claude` (named `~/.claude` in this specification). The user level's paths are relative to that directory; a user lock that records them relative to the home directory (`.claude/settings.json`) is read as relative to it.

- `~/.claude/settings.json`: the user-level packs' permission and sandbox entries, the owned `ask` (§7.2) and the user hook entries (§7.3);
- `~/.claude/forge-user.lock`: its lock (§12). The launcher does not read it: a user-level setup pins no Forge version for repositories.

**Forge's agent.** `forge apply`, at either level, also writes Forge's reviewer's definition into the user config directory, `agents/quality-reviewer.md` (§8.13), with `FORGE_REVIEW_MODEL` as its model when it is set and `FORGE_REVIEW_EFFORT` as its effort (else `medium`), rewriting it when it differs and saying so ("forge: wrote its agents in …"), and removes the files of former agents of Forge's. It is machine state, like the provisioned tools: no lock records it.

**The capability engine.** `forge apply --user` also sets up the capability engine on this machine (§20.3): once, it shows what each request sends and asks for consent (`--capability-engine` consents without a terminal), then stores the key. Neither is written in `~/.claude`.

The user level writes no rules files; ast-grep, check and grep targets are project-level only (a warning when a user-level pack has one).

### Tests

- Golden snapshots of everything `apply` writes on the six generator samples, idempotence, no internals in rules files: `crates/forge-cli/tests/apply.rs`.
- Rules files and `paths:` frontmatter, `when`, shared ids: `crates/forge-render/tests/context.rs`, `crates/forge-render/tests/builtin_context.rs`.
- Hook entries: `crates/forge-render/src/hooks.rs::guard_entry` (unit); `crates/forge-hooks/tests/spec_hooks.rs::hook_entries_wire_every_event`.
- User level: `crates/forge-cli/tests/spec_cli.rs::user_level_setup`.
- The wrapper's exact strings and its behaviour in sh, dash and `bash --posix` with Forge missing: `crates/forge-launcher/src/hook.rs` (unit), `crates/forge-launcher/tests/hook_shells.rs`.
- Settings edits: `crates/forge-render/src/settings.rs` (unit).
- The commit-time check's blocks: `crates/forge-render/src/precommit.rs` (unit). Git's hook created with `--yes`, recorded in the lock, removed by `remove`: `crates/forge-cli/tests/apply.rs`.
