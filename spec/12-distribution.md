# 12 Distribution

How Forge is released and installed, the platforms it runs on, the version launcher that runs the Forge a
repository pins, the per-user cache and state roots, and how an install and a project's pin are updated.

## Definitions

- **Release**: one published Forge version: its archives, `install.sh`, `SHA256SUMS`, wheels and npm packages.
- **Platform**: an operating system and processor pair Forge publishes a binary for.
- **Archive**: `claude-forge-<version>-<platform triple>.tar.gz`, holding the `claude-forge` binary of one platform.
- **Install method**: how a person installed Forge: `install.sh`, npm, PyPI, or from source.
- **Version launcher**: the step, before every command, that runs the Forge version the repository's lock pins.
- **Pinned version**: the Forge version a repository's `forge.lock` names.
- **Cache root**: the per-user directory of re-downloadable files.
- **State root**: the per-user directory of per-repository and per-session state.
- **Tool cache**: the part of the cache root holding Forge releases and tool releases.
- **Pack cache**: the part of the cache root holding parsed packs.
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
- **12.7** Forge needs `git` on the PATH; a project-level command without it exits 2: `forge: git is not installed`.

### `install.sh`

- **12.8** `curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh` installs
  the release the script came from, or `FORGE_VERSION`. A version with a character outside `0-9A-Za-z.+-` is
  refused; a script without a filled-in version asks for `FORGE_VERSION`.
- **12.9** The platform comes from `uname -s` (Linux: the musl archive; Darwin) and `uname -m` (`x86_64` or `amd64`,
  `aarch64` or `arm64`); any other is refused with the `cargo install` line of 12.4.
- **12.10** The script downloads `SHA256SUMS` and the archive from `FORGE_DOWNLOAD_URL`
  (`<url>/v<version>/<asset>`, default the GitHub releases) with curl or wget, over HTTPS only, redirects included,
  unless the URL itself is plain HTTP.
- **12.11** The archive's sha256 must be its line in `SHA256SUMS`; otherwise nothing is installed.
- **12.12** `claude-forge` is installed into `FORGE_INSTALL_DIR` (default `~/.local/bin`) through a temporary file
  and a rename; `forge` is a symlink to it, unless another program named `forge` is on the PATH or in that directory:
  then the script warns and leaves `forge` alone.
- **12.13** The script says when the directory is not on the PATH.
- **12.14** The script prints only on stderr, each line starting with `claude-forge: `.

### npm and PyPI

- **12.15** npm: `@maximedepachtere/claude-forge` provides `claude-forge` and `forge` as one Node script (Node 18 or
  later) that runs the platform package's binary with the same arguments, stdio and exit status. Each platform
  package (`-darwin-arm64`, `-darwin-x64`, `-linux-arm64`, `-linux-x64`) holds one binary and declares its `os` and
  `cpu`.
- **12.16** On a platform without a package, or an install that left optional dependencies out, the npm commands
  fail with one line naming the fix.
- **12.17** A pre-release is published on npm under the tag `next`, a release under `latest`.
- **12.18** PyPI: `claude-forge` ships platform wheels holding both executables (musllinux, manylinux and macOS);
  `uv tool install claude-forge` and `pipx install claude-forge` install it.

### A machine without Forge

- **12.19** Each hook entry Forge writes runs `claude-forge hook <event>` only when `command -v claude-forge` finds
  it, under `sh`, `dash` and `bash --posix` alike.
- **12.20** Without `claude-forge`, the SessionStart entry prints `{"systemMessage":"Forge is not installed, so this
  project's checks are off. Install it with: curl -LsSf
  https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh"}`, and every other entry exits
  0 with no output.

### The version launcher

- **12.21** Before any command (11.36), the binary finds the repository from `CLAUDE_PROJECT_DIR`, else the working
  directory: the nearest directory holding `forge.lock`, else the nearest holding `forge.yaml`, stopping at the git
  root. Outside a Forge repository the launcher does nothing.
- **12.22** The launcher reads only the lock's first key, `forge = "<version>"`, an exact version
  (`MAJOR.MINOR.PATCH[-pre][+build]`).
- **12.23** When the lock pins the running version, or pins none, the command runs in this process.
- **12.24** Otherwise the launcher replaces itself with `<cache>/bin/forge-<version>`, passing arguments, stdio and
  environment, and sets `FORGE_LAUNCHED_VERSION=<version>` on it.
- **12.25** A binary started with `FORGE_LAUNCHED_VERSION` equal to the pinned version never launches again; if its
  own version differs, it runs in this process and leaves a note. A nested run in another repository with another
  pin launches normally.
- **12.26** When the pinned version is not in the cache: `forge hook session-start` starts a detached download and
  runs the installed version now; `forge apply` downloads it, then runs it; every other command and hook runs the
  installed version and never downloads.
- **12.27** Each time the installed version runs instead of the pinned one, a `machine` note says so: `This project
  pins Forge <pinned>, which is not downloaded yet, so Forge <running> ran instead.`, followed by ` Forge <pinned> is
  downloading in the background.` or ` The download did not happen: <why>.`, then ` Run `forge apply` to get it
  now.` The SessionStart hook also shows it to the person as its `systemMessage`.
- **12.28** A cached binary that reports another version: the `config` note `The cached Forge <pinned> binary
  reports version <running>, so it ran as <running>. Delete it and run `forge apply` to download it again.`
- **12.29** A cached binary that cannot start: the `machine` note `Could not start the cached Forge binary <path>
  (<why>), so the installed version ran instead.`
- **12.30** An unreadable lock: the `config` note `<error>. The installed Forge version ran instead; fix forge.lock
  or run `forge apply`.`
- **12.31** The user-level lock pins nothing: the launcher never reads it.

### Downloading Forge releases

- **12.32** The launcher and `forge self update` download from `FORGE_DOWNLOAD_URL` (default the GitHub releases):
  `SHA256SUMS`, then this platform's archive; the archive must match its line, or nothing is installed.
- **12.33** A pinned version is unpacked to `<cache>/bin/forge-<version>` under the lock file
  `<cache>/bin/.forge-<version>.lock`; a background download that finds the lock held exits at once.
- **12.34** The detached download runs in its own process group, with stdio on `/dev/null` and working directory `/`.
- **12.35** With `FORGE_NO_DOWNLOAD` set to a non-empty value, nothing is downloaded: the launcher runs the installed
  version (12.27, `The download did not happen: downloads are turned off.`) and `forge self update` refuses.
- **12.36** Downloads use HTTPS only (a redirect cannot go to plain HTTP), the platform's certificate store, and the
  proxies of `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`; the user agent is `claude-forge/<version>`.

### Updating

- **12.37** `forge self update` replaces the installed `claude-forge` with the latest release (or `--version <v>`)
  for this platform, verified as in 12.32, through a temporary file and a rename; the `forge` symlink is kept.
- **12.38** An install already at that version prints `forge: claude-forge <v> is up to date` and exits 0.
- **12.39** An install npm or PyPI made is not replaced: `forge self update` prints the package manager's command
  (`npm install -g @maximedepachtere/claude-forge@latest`, `uv tool upgrade claude-forge`,
  `pipx upgrade claude-forge`) and exits 1.
- **12.40** `forge self update` never changes a repository's pinned version.
- **12.41** `forge apply --upgrade` runs the installed Forge whatever the lock pins, so the lock it writes pins the
  installed version. An installed version older than the pinned one is refused: `forge: this project pins Forge
  <pinned>, newer than the installed <installed>; update Forge first (forge self update)`, exit 1.

### The cache and state roots

- **12.42** The cache root is `$FORGE_HOME`, else `$XDG_CACHE_HOME/forge`, else `~/.cache/forge`.
- **12.43** The state root is `$FORGE_HOME/state`, else `$XDG_STATE_HOME/forge`, else `~/.local/state/forge`.
- **12.44** A relative or empty value of these variables is ignored. With no root found, a command fails with
  `forge: cannot find a home directory: set HOME or FORGE_HOME to an absolute path` (exit 2) and a hook exits 0
  silently.
- **12.45** The roots are the same on macOS and Linux; their layout is the table in Formats.
- **12.46** A repository's state lives under its repo id, computed from its physical path (symbolic links
  resolved): two clones get two ids.
- **12.47** A path component that comes from outside (a version, a tool id, a session id) is used only when it is
  1 to 128 bytes of `[A-Za-z0-9._+-]` starting with a letter or digit (a session id: no `.`), so it cannot leave its
  directory.
- **12.48** `<cache>/tools/<tool>/<version>/` exists only when complete: a release is downloaded and unpacked beside
  it, then renamed into place, under `<cache>/tools/<tool>/.<version>.lock`, so concurrent processes download once.
- **12.49** `<cache>/path/` holds only PATH directories, one per tool, each holding only the executables that tool's
  provisioning names; Forge removes anything else there.
- **12.50** `FORGE_TOOL_CACHE` names a directory laid out as `<cache>/tools/` and `<cache>/bin/`; Forge looks a tool
  or a Forge release up there first, never writes there, and falls back to the cache root.
- **12.51** Deleting the cache root loses nothing but time: every file in it is downloaded or rebuilt again when
  needed. Deleting the state root loses notes, session state and the machine record (chapter 10).
- **12.52** The capability selector's consent and key are kept in `<state>/user/selector/`, the directory mode
  0700 and the files 0600; never in a repository or in Claude Code's configuration.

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
| `bin/forge-<version>` | Forge releases the launcher runs (12.24). |
| `bin/.forge-<version>.lock` | The lock of one release's download. |
| `tools/<tool>/<version>/` | One tool release, complete or absent (12.48). |
| `tools/<tool>/.<version>.lock` | The lock of one tool release's install. |
| `tools/.shared/<tool>/` | An installer tool's shared cache and runtimes, used by the tools it installs. |
| `path/<tool>/` | One tool's PATH directory (12.49). |
| `packs/` | The pack cache: parsed bundled packs, and each repository's project packs, separately. |
| `types/<repo-id>.sock` | The socket of a repository's type service (chapter 06). |
| `servers/<tool>/home/` | The home a tool's server keeps its own settings and state in (chapter 06). |
| `registry/` | Cached answers of package registries. |
| `test-projects/<hash>/` | The projects `forge pack test` installs for test cases that need dependencies, once per set of manifests. |
| `selector/answers.json` | The capability selector's answers kept for `forge pack test` (mode 0600). |

### State root

| Path | Holds |
|---|---|
| `<repo-id>/notes/` | Notes for the person, read and cleared by `forge status` and `forge apply`. |
| `<repo-id>/record.toml` | The machine record (chapter 10). |
| `<repo-id>/sessions/<session>/` | One session's state (chapter 09). |
| `<repo-id>/capabilities.log` | The capability selector's decisions and the agent's loads (chapter 05). |
| `<repo-id>/<server>.log` | The log of one of the repository's servers (chapter 06). |
| `<repo-id>/lsp-<language>.sock` | The socket of the repository's language-server hub for one language (chapter 06). |
| `<repo-id>/timings` | Where the last hook runs spent their time. |
| `facts/` | What each tool executable is and reports (its version), shared by every repository. |
| `user/` | The user level's state; `user/sessions/<session>/` per session (chapter 09). |
| `user/selector/` | The capability selector's consent and key (12.52). |
