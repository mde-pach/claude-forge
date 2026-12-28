# 12 Distribution

How Forge is released and installed, the platforms it runs on, the version launcher that runs the Forge a
repository pins, the per-user cache, state and config roots, and how an install and a project's pin are updated.

## Definitions

- **Release**: one published Forge version: its archives, `install.sh`, `SHA256SUMS`, wheels and npm packages.
- **Platform**: an operating system and processor pair Forge publishes a binary for.
- **Archive**: `claude-forge-<version>-<platform triple>.tar.gz`, holding the `claude-forge` binary of one platform.
- **Install method**: how this Forge was installed: npm, PyPI, `cargo install`, `install.sh`, or unknown; read from the
  place of its executable (12.38).
- **Version launcher**: the step, before every command, that runs the Forge version the repository's lock pins.
- **Pinned version**: the Forge version a repository's `forge.lock` names.
- **Cache root**: the per-user directory of re-downloadable files.
- **State root**: the per-user directory of per-repository and per-session state.
- **Config root**: the per-user directory of files the person edits: `<config>`.
- **Tool cache**: the part of the cache root holding Forge releases and tool releases.
- **PATH directory**: `<cache>/path/<tool>/`, the directory of one tool's executables that a session may put on the
  agent's PATH.
- **Repo id**: the first 16 hex digits of the sha256 of a repository root's physical path.

## Behaviours

### Releases and platforms

- **12.1** A release publishes, for each platform of the table (Formats), an archive holding
  `claude-forge-<version>-<triple>/claude-forge`, plus `install.sh` with its version filled in, and `SHA256SUMS`
  listing every archive and `install.sh`.
- **12.2** A release's version is the workspace's; a tag `v<version>` that differs from it publishes nothing.
  A version holding `-` is published as a pre-release.
- **12.3** Linux archives hold a static (musl) binary.
- **12.4** Windows and any platform outside the table have no release; Forge is built from source there:
  `cargo install --git https://github.com/mde-pach/claude-forge forge-cli`.
- **12.5** Every install provides two names, `claude-forge` and `forge`, running the same program. Hook entries and
  the commit check run `claude-forge`, so a machine whose `forge` is another program still runs Forge's hooks.
- **12.6** `forge apply` refuses a Claude Code older than the minimum the running Forge needs, naming both versions.
  Forge runs `claude --version` (the first `claude` on the search path Forge read at start) and reads the first
  `<major>.<minor>.<patch>` of its stdout. Older than the minimum: `forge: Claude Code <version> is too old; forge
  needs claude >= <minimum>`, exit 2, nothing written. No `claude`, a non-zero exit, or no version in its output:
  `forge: Claude Code not found; forge needs claude >= <minimum>`, exit 2. The minimum is fixed in each release.
  No other command asks the version.
- **12.7** Forge needs `git` on the PATH; a project-level command without it exits 2: `forge: git is not installed`.
- **12.53** Forge builds with Rust 1.90 or later, workspace-wide (the minimum supported Rust version).

### `install.sh`

- **12.8** `curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh` installs
  the release the script came from, or `FORGE_VERSION`. A version with a character outside `0-9A-Za-z.+-` is
  refused; a script without a filled-in version asks for `FORGE_VERSION`.
- **12.9** The platform comes from `uname -s` (Linux: the musl archive; Darwin) and `uname -m` (`x86_64` or `amd64`,
  `aarch64` or `arm64`); any other is refused with the `cargo install` line of 12.4.
- **12.10** The script downloads `SHA256SUMS` and the archive from `FORGE_DOWNLOAD_URL`
  (`<url>/v<version>/<asset>`, default the GitHub releases) with curl, over HTTPS only, redirects included,
  unless the URL itself is plain HTTP.
- **12.11** The archive's sha256 must be its line in `SHA256SUMS`; otherwise nothing is installed.
- **12.12** `claude-forge` is installed into `FORGE_INSTALL_DIR` (default `~/.local/bin`) through a temporary file
  and a rename; `forge` is a symlink to it, unless another program named `forge` is on the PATH or in that directory:
  then the script warns and leaves `forge` alone. It writes nothing else.
- **12.13** The script says when the directory is not on the PATH.
- **12.14** The script prints only on stderr, each line starting with `claude-forge: `.

### npm and PyPI

- **12.15** npm: `@maximedepachtere/claude-forge` provides `claude-forge` and `forge` as one Node script (Node 18 or
  later) that runs the platform package's binary with the same arguments, stdio and exit status; an INT, TERM or HUP
  it gets is passed on, and it ends as the binary does. Each platform
  package (`-darwin-arm64`, `-darwin-x64`, `-linux-arm64`, `-linux-x64`) holds one binary and declares its `os` and
  `cpu`.
- **12.16** On a platform without a package, or an install that left optional dependencies out, the npm commands
  fail with one line naming the fix.
- **12.17** A pre-release is published on npm under the tag `next`, a release under `latest`.
- **12.18** PyPI: `claude-forge` ships platform wheels holding both executables (musllinux, manylinux and macOS), `forge`
  a script that runs the `claude-forge` beside it; `uv tool install claude-forge` and `pipx install claude-forge`
  install it.
- **12.19** No install records its method: the place of the executable tells it (12.38).

### The version launcher

- **12.20** Before any command (11.35), the binary finds the repository from `CLAUDE_PROJECT_DIR`, else the working
  directory: the nearest directory holding `forge.lock`, else the nearest holding `forge.yaml`, stopping at the git
  root. Outside a Forge repository the launcher does nothing.
- **12.21** The launcher reads the lock as TOML and takes its `forge` key, wherever it is and however it is quoted:
  an exact version (`MAJOR.MINOR.PATCH[-pre][+build]`). A lock that is not TOML, has no `forge` or pins no exact
  version is unreadable (12.29).
- **12.22** When the lock pins the running version, or pins none, the command runs in this process.
- **12.23** Otherwise the launcher replaces itself with `<cache>/bin/forge-<version>`, passing arguments, stdio and
  environment, and sets `FORGE_LAUNCHED_VERSION=<version>` on it.
- **12.24** A binary started with `FORGE_LAUNCHED_VERSION` equal to the pinned version never launches again; if its
  own version differs, it runs in this process and leaves a note. A nested run in another repository with another
  pin launches normally.
- **12.25** When the pinned version is not in the cache: `forge hook session-start` starts a detached download and
  runs the installed version now; `forge apply` downloads it, then runs it; every other command and hook runs the
  installed version with the note of 12.26 and never downloads. A `forge apply` whose pinned version does not run after
  that is refused (12.40). Only `forge apply` and the session start download a
  pinned release; a cached one is used by every command.
- **12.26** Each time the installed version runs instead of the pinned one, a `machine` note says so: `This project
  pins Forge <pinned>, which is not downloaded yet, so Forge <running> ran instead.`, followed by ` Forge <pinned> is
  downloading in the background.` or ` The download did not happen: <why>.`, then ` Run `forge apply` to get it
  now.` The SessionStart hook also shows it to the person as its `systemMessage`.
- **12.27** A cached binary that reports another version: the `config` note `The cached Forge <pinned> binary
  reports version <running>, so it ran as <running>. Delete it and run `forge apply` to download it again.`
- **12.28** A cached binary that cannot start: the `machine` note `Could not start the cached Forge binary <path>
  (<why>), so the installed version ran instead. Run `forge apply` to get it again.` A file that is not executable, or
  that does not begin as a script or a program does (cut short, damaged), cannot start: it is never handed to the
  system, and `forge apply` downloads it again.
- **12.29** An unreadable lock: the `config` note `<error>; restore it from git, or delete it and run `forge apply`. The
  installed Forge version ran instead.` A lock holding git's conflict markers pins the newer of its sides' versions,
  and `forge apply` makes it again (10.92).
- **12.30** The user-level lock pins nothing: the launcher never reads it.
- **12.50** `forge self …` is never launched by a pin: it always runs in the installed Forge, which manages the
  install itself.
- **12.51** A `--user` command and a user-level hook (`forge hook --user <event>`) run the installed Forge, never a
  project's pin, whatever the directory they run in.
- **12.52** Outside a project (no `forge.lock` or `forge.yaml` up to the git root, or no git repository), the launcher
  runs the installed Forge in this process; a note a hook gives outside a project (09.30) is that Forge's.

### Downloading Forge releases

- **12.31** The launcher and `forge self update` download from `FORGE_DOWNLOAD_URL` (default the GitHub releases):
  `SHA256SUMS`, then this platform's archive; the archive must match its line, or nothing is installed.
- **12.32** A pinned version is unpacked to `<cache>/bin/forge-<version>` under the lock file
  `<cache>/bin/.forge-<version>.lock`; a background download that finds the lock held exits at once.
- **12.33** The detached download runs in its own process group, with stdio on `/dev/null` and working directory `/`.
- **12.34** With `FORGE_NO_DOWNLOAD` set to a non-empty value, nothing is downloaded: the launcher runs the installed
  version (12.26, `The download did not happen: downloads are turned off.`), `forge apply` is refused where the pinned
  version is not cached (12.40), and `forge self update` refuses.
- **12.35** Downloads use HTTPS only (a redirect cannot go to plain HTTP), the platform's certificate store, and the
  proxies of `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`; the user agent is `claude-forge/<version>`.
- **12.54** A mirror, `<config>/downloads.yaml` with the one field `mirror: <URL>`, takes every `https://` request
  Forge makes: Forge's own releases (12.31, 12.36), the tools' pinned releases (06.87) and the registry lookups rules
  make. A request for `https://<host>/<path>` goes to `<mirror>/<host>/<path>` (the layout `wget -x` gives a
  directory), and its answer is used as upstream's would be; a release is checked as before: its sha256 or
  its `SHA256SUMS` line. The mirror is `https://`, or plain `http://` to the loopback host; a `FORGE_DOWNLOAD_URL` that
  is not `https://` is used as it is. A mirror configuration that cannot be read or is not valid makes every download
  fail with an error naming the file: nothing goes around the mirror. The packages an installer pin installs (06.89)
  come from the installer's own index settings, not from the mirror.

### Updating

- **12.36** `forge self update` replaces the installed `claude-forge` with the latest release (or `--version <v>`)
  for this platform, verified as in 12.31, through a temporary file and a rename; the `forge` symlink is kept. The
  latest release is the version its `SHA256SUMS` gives this platform's archive, read at `latest/download/SHA256SUMS`
  beside the download base, as GitHub serves it: `<releases>/latest/download/` for the base `<releases>/download`.
- **12.37** An install already at that version prints `forge: claude-forge <v> is up to date` and exits 0.
- **12.38** `forge self update` recognises the install method from the path of its own executable, symbolic links
  resolved, the first that holds:

  | Place of the executable | Method | `forge self update` |
  |---|---|---|
  | below `node_modules/@maximedepachtere/` | npm | prints `npm install -g @maximedepachtere/claude-forge@latest` |
  | in a `bin/` whose parent directory holds `pyvenv.cfg` | PyPI | prints `uv tool upgrade claude-forge` and `pipx upgrade claude-forge` |
  | in a `bin/` whose parent directory holds a `.crates.toml` that lists `forge-cli` | `cargo install` | prints the line of 12.4 |
  | in `~/.local/bin`, or beside a `forge` link to `claude-forge` | `install.sh` | replaces it (12.36) |
  | anywhere else | unknown | prints the `install.sh` line for that directory (`FORGE_INSTALL_DIR`) |

  An install that is not `install.sh`'s is not replaced: the command exits 1.
- **12.39** `forge self update` never changes a repository's pinned version.
- **12.40** `forge apply --upgrade` runs the installed Forge whatever the lock pins, so the lock it writes pins the
  installed version. An installed version older than the pinned one is refused: `forge: this project pins Forge
  <pinned>, newer than the installed <installed>; update Forge first (forge self update)`, exit 1. Any other `forge
  apply` writes as the pinned version does or not at all: when that version cannot be downloaded or started, or reports
  another one, it is refused, `forge: this project pins Forge <pinned>, <why it did not run>; nothing was applied;
  <what to do>`, exit 1. The launcher alone refuses, before the command runs; `--dry-run`, which writes nothing, runs
  the installed version with its note.

### The cache, state and config roots

- **12.41** The cache root is `$FORGE_HOME`, else `$XDG_CACHE_HOME/forge`, else `~/.cache/forge`.
- **12.42** The state root is `$FORGE_HOME/state`, else `$XDG_STATE_HOME/forge`, else `~/.local/state/forge`.
- **12.43** A relative or empty value of these variables is ignored. With no root found, a command fails at startup
  with `forge: cannot find a home directory: set HOME or FORGE_HOME to an absolute path` (exit 2), and a hook exits 0
  silently. A command that needs Claude Code's directory (10 "Level") and finds none fails with
  `forge: cannot find Claude Code's directory: set HOME or CLAUDE_CONFIG_DIR to an absolute path` (exit 2); nothing falls back to running a tool another way.
- **12.44** The roots are the same on macOS and Linux; their layout is the table in Formats. What Forge writes under
  them is private: each directory it makes is `0700`, each file of the tables it writes and each lock `0600` (`0700`
  for an executable). A file is written whole, through a temporary sibling with a unique name and a rename, which
  takes the place of a symbolic link there (a project's or a person's file is written where its link leads, 10.85),
  and every change of one of Forge's state files is made under its lock (`.<name>.lock` beside it), on the file as it
  is then, so two processes never lose each other's change; a lock another process holds past its wait fails that
  change with an error. A state file Forge rebuilds (every file of the tables but the machine record, the journal, the kept files and the capability
  selector's consent and key, which hold what was applied or what the person gave) that is absent or
  cannot be read holds its empty value: a file that cannot be read is told to the debug log (11.39), never an error.
- **12.45** A repository's state lives under its repo id, computed from its physical path (symbolic links
  resolved): two clones get two ids.
- **12.46** A path component that comes from outside (a version, a tool id, a session id) is used only when it is
  1 to 128 bytes of `[A-Za-z0-9._+-]` starting with a letter or digit (a session id: of `[A-Za-z0-9_-]`, 09.105), so it cannot leave its
  directory.
- **12.47** `FORGE_TOOL_CACHE` names a directory laid out as `<cache>/tools/` and `<cache>/bin/`; Forge looks a tool
  or a Forge release up there first, never writes there, and falls back to the cache root.
- **12.48** Deleting the cache root loses nothing but time: every file in it is downloaded or rebuilt again when
  needed. Deleting the state root loses notes, session state, rules' state directories (04.131), the machine record
  (chapter 10) and the capability selector's consent and key.
- **12.49** The config root is `$XDG_CONFIG_HOME/forge`, else `~/.config/forge`; a relative or empty
  `XDG_CONFIG_HOME` is ignored. It holds only files the person writes; Forge never writes there, and a missing
  config root or file means Forge's shipped default.

## Formats

### Platforms

| Platform | Triple | Archive | Wheel | npm package |
|---|---|---|---|---|
| Linux x86_64 | `x86_64-unknown-linux-musl` | yes | musllinux_1_2 | `-linux-x64` |
| Linux aarch64 | `aarch64-unknown-linux-musl` | yes | musllinux_1_2 | `-linux-arm64` |
| Linux x86_64 (glibc) | `x86_64-unknown-linux-gnu` | no | manylinux_2_17 | — |
| Linux aarch64 (glibc) | `aarch64-unknown-linux-gnu` | no | manylinux_2_17 | — |
| macOS arm64 | `aarch64-apple-darwin` | yes | macOS | `-darwin-arm64` |
| macOS x86_64 | `x86_64-apple-darwin` | yes | macOS | `-darwin-x64` |

### Cache root

| Path | Holds |
|---|---|
| `bin/forge-<version>` | Forge releases the launcher runs (12.23). |
| `bin/.forge-<version>.lock` | The lock of one release's download (12.32). |
| `tools/<tool>/<version>/` | One tool release, complete or absent (06.88). |
| `tools/<tool>/.<version>.lock` | The lock of one tool release's install. |
| `tools/.shared/<tool>/` | An installer tool's shared cache and runtimes, used by the tools it installs. |
| `path/<tool>/` | One tool's PATH directory (06.100). |
| `launch/<tool>/` | One tool's launchers (06.102). |
| `types/<repo-id>.sock` | The socket of the repository's type service (06.124). |
| `servers/<tool>/home/` | The home a tool's server keeps its own settings and state in (06.138). |
| `test-projects/<hash>/` | The projects `forge pack test` installs for test cases that need dependencies, once per set of manifests. |
| `test-projects/.<hash>.lock` | The lock of one test project's install, held by the `forge pack test` installing it. |

### Config root

| Path | Holds |
|---|---|
| `selector.yaml` | The capability selector's configuration (05.47). |
| `downloads.yaml` | The download mirror (12.54). |

### State root

| Path | Holds |
|---|---|
| `<repo-id>/notes/` | Notes for the person, read and cleared by `forge status` and `forge apply`. |
| `<repo-id>/notes/hooks.json` | The notes the repository's hooks record (09 Formats, "Notes file"). |
| `<repo-id>/record.toml` | The machine record (chapter 10). |
| `<repo-id>/journal.json`, `user/journal.json` | What an apply or a remove is writing, while it does (10.89). |
| `<repo-id>/kept/`, `user/kept/` | The files a stopped setup had changed, as the next command found them (10.91). |
| `<repo-id>/memory` | What Forge observed of the repository's files, kept between commands (03.64). |
| `<repo-id>/snapshot.json` | The session plan's snapshot: what the hooks read of it, with the answers it was built from (09.20). |
| `<repo-id>/launch.json` | The launches `forge exec` made, kept for the session plan they were made under (06.102). |
| `<repo-id>/activation.json` | The environments `forge activate` found, with what finding them read. |
| `<repo-id>/runs/<run-id>/` | One run's scratch directory, removed when the run ends (08.63). |
| `<repo-id>/rules/<rule id>/` | One rule's state directory, `{state_dir}` to its shell actions, kept across runs (04.131) while a loaded pack has the rule (09.31). |
| `<repo-id>/verdicts.log` | The reviewer's verdicts, one line each (09.97). |
| `<repo-id>/sessions/<session>/` | One session's state (chapter 09). |
| `<repo-id>/capabilities.log` | The capability selector's decisions and the agent's loads (chapter 05). |
| `<repo-id>/<server>.log` | The log of one of the repository's servers (chapter 06). |
| `<repo-id>/<server>.supervision.json` | One server's supervision record (06.114): its state and recent restarts, kept by its starters and itself; its lock serialises its starters (06.115). |
| `<repo-id>/tools/failures.json` | The repository's failure memory: failed pin installs, by tool and version (06.94). |
| `facts/tool-versions.json` | Answers kept by the identities of the files they came from: tool versions (06.12), where managers keep environments and what these say of themselves (03.68, 03.69), provided values (06.151). Shared by every repository. |
| `facts/git-exe` | The git executable behind macOS's `/usr/bin/git`, found once. |
| `user/` | The user level's state, laid out as a repository's: `sessions/`, `notes/hooks.json` (09 Formats, "Notes file"), `snapshot.json`, `verdicts.log`, `runs/`. |
| `user/selector/consent`, `user/selector/key` | The capability selector's consent and key (05.40). |
| `<dir>/.<name>.lock` | The lock of the state file `<dir>/<name>` (12.44). |
