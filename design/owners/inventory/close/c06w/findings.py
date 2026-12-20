import json
G="G6f"
F=[]
def f(code,family,concept,at,others,what,evidence,severity,input_="",gap="G6f"):
    F.append({"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"input":input_,"verdict":"confirmed","gap":gap})

# ---- G17
f("DOC","docs-ci","writer of the committed schemas directory","scripts/ci/architecture.py:6",[".github/workflows/ci.yml:41","crates/forge-packs/tests/schemas.rs:25"],
  "architecture.py's docstring says `--schemas` names 'the directory the `schemas` example wrote'; no crate has an examples/ directory (git ls-files shows none). ci.yml:41 passes the committed `schemas` directory, which the s02_50 test (crates/forge-packs/tests/schemas.rs) writes and checks. (ci.yml:40's own comment, in this checkout, does not repeat the word; the stale claim is in architecture.py:6.)",
  "`--schemas` names the directory the `schemas` example wrote, for the schema-usage criterion", "smell",gap="G17")
f("DOC","pack-data","spec reference of the hook-managers data","crates/forge-packs/src/model/data.rs:60",["crates/forge-packs/src/model/data.rs:241","schemas/data/hook-managers.schema.json:1","spec/03-conditions-and-facts.md:176","spec/10-apply.md:177"],
  "The HookManager doc (which becomes the schema description in schemas/data/hook-managers.schema.json) cites 10.44; 10.44 is about a commit run by Claude Code passing through. The hook-managers data is specified in 03.60 (and used by 10.40).",
  "/// `hook-managers.<manager>` (10.44): a hook manager Forge adds its commit-time check to.","smell",gap="G17")
f("DOC","guard-commands","definition of a command model","crates/forge-packs/src/model/command.rs:460",["schemas/command.schema.json:1","spec/01-principles.md:242"],
  "The command.schema.json description says a command model is what the guard knows 'about a command line'; spec 01 defines it as what the guard knows 'of one command's options, subcommands and what each does'. The file describes one command (its stem), not a command line.",
  "/// What the guard knows about a command line beyond the shell. Its name is the file stem.","smell",gap="G17")

# ---- distribution
f("GAP","other","install marker of an npm or PyPI install","npm/claude-forge/bin/claude-forge.js:31",["python/pyproject.toml:25","crates/forge-app/src/self_update.rs:54","crates/forge-core/src/world/home.rs:304","spec/12-distribution.md:76"],
  "Spec 12.19: the npm and PyPI installs write the install marker (`npm`, `pypi`) the first time their binary runs without one. Nothing writes it: the npm launcher only spawns the binary, the maturin wheel ships the bare binary, and the Rust code only reads install_marker(). So Method::Npm and Method::Pypi are never produced, and 12.38's package-manager hints are unreachable. The test file lists 12.19 as needing a harness helper (s12_distribution.rs:11), so it is untested too.",
  "const result = spawnSync(bin, process.argv.slice(2), { stdio: \"inherit\" });  /  Some(Method::Cargo) | None => Some(format!(\"built from source; update it with: {CARGO_INSTALL}\"))","defect",
  "npm install -g @maximedepachtere/claude-forge; forge self update -> prints 'built from source; update it with: cargo install --git ...' (exit 1) instead of 'npm install -g @maximedepachtere/claude-forge@latest'")
f("GAP","other","latest release version","crates/forge-app/src/self_update.rs:36",[".github/workflows/release.yml:154","crates/forge-core/src/world/env.rs:15","spec/12-distribution.md:136"],
  "forge self update without --version reads `<download base>/latest` (12.36). No release step publishes a `latest` file (release.yml uploads the archives, install.sh and SHA256SUMS under the tag), and with the default base https://github.com/mde-pach/claude-forge/releases/download the URL .../releases/download/latest is not a release asset path (GitHub serves /releases/download/<tag>/<asset>).",
  "let url = format!(\"{}/latest\", ctx.world.env.download_url());","defect",
  "a script install with FORGE_DOWNLOAD_URL unset; `forge self update` -> 'cannot find the latest release: ...' instead of updating")
f("DUP","other","state root","install.sh:102",["crates/forge-core/src/world/home.rs:117","crates/forge-core/src/world/env.rs:179","spec/12-distribution.md:154"],
  "install.sh resolves the state root itself to write the install marker. It differs from Home::from_env (12.43: a relative value is ignored): install.sh takes any non-empty FORGE_HOME / XDG_STATE_HOME, relative ones included.",
  "if [ -n \"${FORGE_HOME:-}\" ]; then state=$FORGE_HOME/state  /  self.absolute_path(\"FORGE_HOME\")","defect",
  "FORGE_HOME=forge-home sh install.sh writes ./forge-home/state/install.toml; Forge ignores the relative FORGE_HOME and reads ~/.local/state/forge/install.toml, finds no marker, and `forge self update` refuses with the cargo line")
f("DUP","other","platform's release target triple","install.sh:32",["crates/forge-core/src/platform.rs:65","npm/stage.mjs:13","npm/claude-forge/bin/claude-forge.js:8",".github/workflows/release.yml:57"],
  "The four published platforms and their triples (musl for Linux) are written in four places: install.sh's uname case, forge_triple, stage.mjs TARGETS and the npm launcher's PACKAGES (plus the release matrix). They agree today; nothing checks them against each other.",
  "Linux) os=unknown-linux-musl ;;  /  (Os::Linux, Arch::X86_64) => \"x86_64-unknown-linux-musl\"  /  \"x86_64-unknown-linux-musl\": [\"linux\", \"x64\"]","drift")
f("DUP","other","release archive name and checksum line","install.sh:43",["crates/forge-launcher/src/download.rs:113","crates/forge-launcher/src/download.rs:123","npm/stage.mjs:33","install.sh:74"],
  "The archive name `claude-forge-<version>-<triple>.tar.gz` and the SHA256SUMS line reading (`<hex> [*]<name>`) are re-implemented in install.sh (awk) beside the launcher's sum_for, and the name again in stage.mjs. Same answers today.",
  "asset=claude-forge-$version-$target.tar.gz ; awk -v a=\"$asset\" '{ n = $2; sub(/^\\*/, \"\", n) } n == a { print $1; exit }'  /  if name.trim_start_matches('*') == asset","drift")
f("DUP","other","install and source-build instructions","npm/claude-forge/bin/claude-forge.js:14",["crates/forge-app/src/host/hooks.rs:119","crates/forge-app/src/self_update.rs:14","install.sh:35","npm/claude-forge/bin/claude-forge.js:22","crates/forge-app/src/self_update.rs:57","npm/claude-forge/package.json:2"],
  "The curl installer line is a literal in the npm launcher and in host/hooks.rs; the `cargo install --git ... forge-cli` line in install.sh, the npm launcher and self_update.rs; the npm package name in self_update.rs and package.json. Nothing ties them.",
  "const INSTALL = \"curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh\";","drift")

# ---- tests harness
f("RACE","test-harness","tests sharing the launch directory","crates/forge-tests/tests/forge/s09_session/start.rs:64",[".config/nextest.toml:26","crates/forge-tests/src/project.rs:151","crates/forge-core/src/world/home.rs:201"],
  "nextest.toml serialises only s06_101/s06_102 in the `launchers` group because the shared cache's launch/ scripts name the Forge of the session that wrote them last. s09_26 also runs session_start on the shared cache (ruff exposed), rewriting launch/ scripts outside the group, so it can run while s06_102 executes a launcher.",
  "filter = \"test(/s06_10[12]_/)\"  /  fn s09_26_each_exposed_tool_dir_is_added_to_the_path_in_the_env_file() { ... p.session().session_start(\"startup\");","drift")
f("DUP","test-harness","which tests download or share state","/.config/nextest.toml:31".lstrip('/'),["crates/forge-tests/tests/forge/s06_tools/provisioning.rs:1"],
  "nextest.toml selects tests by spec-id regexes (s06_8[4-9]|9[0-9]|100, s06_10[12]) to give them timeouts and a group; the test module groups the same behaviours by its own range (06.84-06.103). A renumbered or added behaviour silently leaves the override.",
  "filter = \"test(/s06_(8[4-9]|9[0-9]|100)_/)\"","drift")
f("DUP","test-harness","Claude Code minimum version","tests/e2e-cc/in-container/setup.sh:7",["crates/forge-apply/src/desired/mod.rs:31",".github/workflows/e2e-claude.yml:11","tests/e2e-cc/run.sh:34",".github/workflows/e2e-claude.yml:12"],
  "The e2e harness copies Forge's Claude Code minimum (2.1.295) and its default Claude Code version (2.1.312) as literals beside CLAUDE_CODE_MIN and the workflow's input default.",
  "min=2.1.295  /  pub const CLAUDE_CODE_MIN: &str = \"2.1.295\";","drift")
f("DOC","test-harness","forge internals named by the e2e check","tests/e2e-cc/analyze.py:19",["crates/forge-app/src/hook/decide/pre.rs:86","tests/e2e-cc/prompts/internals.txt:1","crates/forge-core/src/world/home.rs:245"],
  "analyze.py says its INTERNALS pattern is 'forge_core::internals, plus the cache and state roots (crates/forge-home)': neither forge_core::internals nor a forge-home crate exists (the refusal is forge-app hook/decide/pre.rs internals over the `internal` port). The internals prompt reads /root/.cache/forge/packs/index and /root/.local/state/forge/notes.json, files the current layout does not have (notes are <state>/<repo>/notes/hooks.json); the refusal still fires by root prefix, so the scenario tests nonexistent paths.",
  "# forge_core::internals, plus the cache and state roots (crates/forge-home).","smell")

# ---- docs
f("DUP","docs-ci","site base path","docs/scripts/check-pages.ts:11",["docs/astro.config.ts:105"],
  "check-pages.ts re-derives the site base (DOCS_BASE else /claude-forge) instead of reading astro's config; same default today.",
  "const BASE = (process.env.DOCS_BASE ?? \"/claude-forge\").replace(/\\/$/, \"\");","drift")
f("DEAD","docs-ci","terminal mascot outputs","docs/mascot/forge-logo.txt:1",["docs/mascot/forge-intro.sh:1","docs/mascot/README.md:12"],
  "forge-logo.txt and forge-intro.sh are generated by build.py but referenced by nothing outside docs/mascot (git grep of their names and of the logo's lines finds only the mascot files and forge-mascot.js). The README's claim that the logo is used by the README and `--version` output is false.",
  "| `forge-logo.txt` | The final frame as plain text (README, `--version` output). |","smell")
f("DEAD","docs-ci","paths hidden from the codemap's what-stays view","scripts/codemap/transient.txt:5",["scripts/codemap/transient.txt:6","scripts/codemap/transient.txt:7","scripts/codemap/transient.txt:8"],
  "Four of the five prefixes (design/rework/, design/audit/, design/notes/, --help/) match no tracked file: the rework they describe is over.",
  "design/rework/    # the rework's plan, ledgers, logs, reviews, test runs and simplicity.py","smell")
f("DUP","docs-ci","Rust toolchain version","/.qlty/qlty.toml:76".lstrip('/'),["rust-toolchain.toml:2",".qlty/qlty.toml:101",".qlty/qlty.toml:113"],
  "qlty.toml pins clippy, rustfmt and the rust runtime to 1.93.1 as literals beside rust-toolchain.toml's channel; a toolchain bump leaves qlty on the old one.",
  "name = \"clippy\"\\nversion = \"1.93.1\"  /  channel = \"1.93.1\"","drift")
f("DEAD","test-harness","sample projects","fixtures/samples/fastapi-app/pyproject.toml:1",["fixtures/samples/astro-app/package.json:1","fixtures/samples/docker-app/pyproject.toml:1","fixtures/samples/eslint-app/package.json:1","fixtures/samples/nextjs-prisma-app/package.json:1","fixtures/samples/pnpm-workspace-app/package.json:1"],
  "All 51 files of fixtures/samples (six sample projects) are referenced from nowhere outside fixtures/: git grep of 'fixtures/samples', 'samples/' and each project name outside fixtures/ finds only .qlty/qlty.toml's exclude pattern. No test, script or doc uses them since the TypeScript implementation was retired.",
  "git grep -l astro-app -- ':!fixtures' -> (nothing)","smell")

# ---- READMEs / CONTRIBUTING
f("DOC","docs-ci","test layout of the workspace","CONTRIBUTING.md:66",["CONTRIBUTING.md:83","crates/forge-tests/README.md:36","crates/forge-core/tests/core.rs:1","crates/forge-model/tests/conditions.rs:1","crates/forge-guard/tests/guard.rs:1","crates/forge-packs/tests/schemas.rs:25","crates/forge-cli/tests/refusals.rs:1","design/adr/0007-tests-one-way-real-tools.md:1"],
  "CONTRIBUTING says 'Forge has behaviour tests only' and lists two test binaries; the repository has integration tests in forge-core, forge-model, forge-guard, forge-packs and forge-cli (forge-tests README lists three as 'unit tests', under a heading saying there are two binaries, and omits guard.rs and schemas.rs).",
  "Forge has behaviour tests only. They live in `crates/forge-tests`","smell")
f("DOC","docs-ci","test cases of a capability","CONTRIBUTING.md:107",["CONTRIBUTING.md:91","CONTRIBUTING.md:93","spec/05-norms-capabilities-setups.md:257","schemas/capability.schema.json:1","crates/forge-cli/src/cli.rs:1"],
  "CONTRIBUTING says every capability carries tests (selected/not_selected) and recorded answers (capabilities/<name>.answers.json) that `forge pack test` replays, recorded with `forge pack test --record`. Spec 05.62: a capability has no test cases; the capability schema has no `tests`; no .answers.json is tracked; the CLI has no --record.",
  "`forge pack test` replays each capability's recorded answers (`capabilities/<name>.answers.json`). Recording them, `forge pack test --record <id>…`","defect",
  "claude-forge pack test --record python/x -> clap usage error, exit 2")
f("DOC","docs-ci","the agent's commands","crates/forge-cli/README.md:16",["crates/forge-app/src/check.rs:53","crates/forge-cli/README.md:56","crates/forge-cli/src/cli.rs:265"],
  "The README gives the one list of the agent's commands as hook, internal, serve, types, use, pack; the list (AGENT_COMMANDS) also has activate and exec. The module table omits tour.rs; `--unit` of `forge types` is described as hidden but is a plain `#[arg(long)]`; the 'Not wired yet' note names HookNotes for the about-in-text workaround, which is now NoteStore::read (HookNotes is the Take/Read/Leave enum).",
  "Its one list of the agent's commands (`hook`, `internal`, `serve`, `types`, `use`, `pack …`)  /  const AGENT_COMMANDS: &[&str] = &[\"activate\", \"exec\", \"hook\", \"internal\", \"serve\", \"types\", \"use\", \"pack\"];","drift")
f("DOC","docs-ci","forge-app's crate map","crates/forge-app/README.md:135",["crates/forge-app/README.md:78","crates/forge-app/README.md:140","crates/forge-app/README.md:75","crates/forge-check/src/types.rs:39","crates/forge-check/README.md:64","crates/forge-app/src/hook/notes.rs:45","crates/forge-app/src/hook/store.rs:97"],
  "forge-app README is stale in several places: Gaps says forge-check 'asks no service yet' for `where` rules while forge-check types.rs asks TypesClient (and forge-check's README says so); NoteStore::{of_repo, of_user} is now NoteStore::of; audit::case_hits does not exist; the store item list omits not_enforced.json; the 'The session: hook' section begins mid-sentence ('it ran this Forge instead of the pinned one ...').",
  "forge-check still skips a `where` rule (`NeedsTypeService`): it asks no service yet.","smell")
f("DOC","docs-ci","crate users named in READMEs","crates/forge-capabilities/README.md:28",["crates/forge-services/README.md:31","crates/forge-capabilities/README.md:17","crates/forge-capabilities/README.md:42","crates/forge-capabilities/README.md:18","crates/forge-core/src/world/http.rs:98"],
  "forge-capabilities and forge-services READMEs name a crate 'forge-hooks' as caller (the session is forge-app's hook module). forge-capabilities README also names HttpPost, PostRequest::bearer and config_file(&env), none of which exist (the POST is forge-core JsonPost/Http::post_json).",
  "- **forge-hooks**: with `FORGE_CAPABILITIES=off` calls nothing (05.34)","smell")
f("DOC","capabilities","gates of a capability","crates/forge-capabilities/README.md:4",["spec/01-principles.md:312","crates/forge-capabilities/src/gates.rs:1"],
  "The README says 'Two gates' (active, relevant); the spec glossary defines three (active, available, relevant).",
  "reaches the agent only when the task needs it, and never enforces. Two gates, each with one owner:","smell")
f("DOC","docs-ci","forge-services' open needs","crates/forge-services/README.md:36",["crates/forge-tools/src/serve.rs:121","crates/forge-services/README.md:47"],
  "'Needs from other crates' says serve::choose checks candidate files literally so typescript-native's `*` candidates fail; in_install now resolves the candidate through first_match. The README also lists `RequestError` among the typed failures; no such type exists.",
  "`serve::choose` checks candidate files literally, but `typescript-native`'s candidates use `*` segments","smell")
f("DOC","docs-ci","module map of a crate","crates/forge-core/README.md:10",["crates/forge-core/README.md:15","crates/forge-core/src/lib.rs:1","crates/forge-tools/README.md:8","crates/forge-tools/src/lib.rs:1","crates/forge-packs/README.md:11","crates/forge-tests/src/lib.rs:26"],
  "Module tables are incomplete: forge-core omits failure, lines and template (and CatalogueId among the ids) and says no crate outside it carries a disallowed_methods exception, while forge-tests allows it crate-wide; forge-tools omits format, launch, output, provided, sdk, served and versions; forge-packs omits catalog, litter and schemas.",
  "Only `world` reads the environment ... and nothing outside this crate has one.  /  #![allow(clippy::disallowed_methods)]","smell")
f("DOC","docs-ci","forge-check's API example","crates/forge-check/README.md:11",["crates/forge-check/src/run.rs:40"],
  "The example builds Check with a `code: &code` field; Check has no such field (plan, decisions, settings, tools, registry, functions, world, machine, git, repo_state, only, ledger).",
  "let check = Check { plan, decisions, settings, tools, registry, functions: &functions, code: &code, world, ...","smell")
f("DOC","docs-ci","forge-model's purity","crates/forge-model/README.md:17",["crates/forge-model/src/ports.rs:53","crates/forge-model/src/ports.rs:102"],
  "The README says the crate does no I/O of its own; WorkTree and MemoryFile in ports.rs call std::fs (read, metadata, create_dir_all, write). (The code side is already a finding of the p-batches; this is the README claim.)",
  "The crate does no I/O of its own.  /  std::fs::read(self.root.join(path)).ok()","smell")
f("DOC","docs-ci","sdk dependencies","crates/forge-sdk/README.md:4",["crates/forge-sdk/Cargo.toml:16"],
  "The README says forge-sdk depends on forge-packs only for code kinds, CodeRef and Inventory; Cargo.toml also depends on forge-model (EcosystemCode), which the README never mentions.",
  "It depends on forge-packs only for the code kinds, `CodeRef<K>` and the `Inventory` trait it implements.","smell")
f("DOC","docs-ci","forge-tests' description of the harness","crates/forge-tests/README.md:60",["crates/forge-tests/README.md:63","crates/forge-tests/README.md:67","crates/forge-tests/README.md:71","crates/forge-tests/README.md:182","spec/12-distribution.md:152","spec/12-distribution.md:165","crates/forge-tests/src/http.rs:77"],
  "Spec references are off by renumbering: the cache root is 12.41 (README: 12.42); the per-release lock is cited as 12.48 (12.48 is 'deleting the cache root'); FORGE_TOOL_CACHE as 12.50 (12.50 is `forge self`); deleting the cache as 12.51 (12.51 is --user commands). The Releases bullet says HttpServer::serve(dir) while the mirror section and http.rs say serve(handler) and files(root). The example test names do not exist.",
  "Forge's cache root (spec 12.42) ... per-release lock (12.48) ... `FORGE_TOOL_CACHE` (12.50) ... Deleting the cache costs only download time (12.51).","smell")
f("DOC","docs-ci","ecosystems' type service inputs","crates/forge-ecosystems/README.md:23",["crates/forge-sdk/src/types.rs:1"],
  "The README names `ConfigureInput` as where the project's settings must go for a ported ty probe; no such type exists. The paragraph is about 'the old engine' (a port not done), which the no-compat rule makes a stale note.",
  "the project's settings in `ConfigureInput`.","smell")
f("DOC","docs-ci","launcher's install location","crates/forge-launcher/README.md:15",["crates/forge-core/src/world/home.rs:89","crates/forge-core/src/world/home.rs:94"],
  "The README says downloads 'are installed under bin/.forge-<version>.lock'; that path is the lock file; the binary is bin/forge-<version>.",
  "downloads are checksum-verified against `SHA256SUMS` and installed under `bin/.forge-<version>.lock`.","smell")

# ---- ADR drift (G6g items in my file list)
f("DRIFT","servers","type service socket","design/adr/0020-one-server-lifecycle.md:12",["crates/forge-core/src/world/home.rs:213","spec/06-tools.md:703"],
  "ADR 0020 (accepted) says the type service is per unit at <cache>/types/<repo-id>-<unit>.sock; code and spec 06.124 run one per repository at <cache>/types/<repo-id>.sock. The ADR was not amended.",
  "The type service is per unit (`<cache>/types/<repo-id>-<unit>.sock`).","drift")
f("DRIFT","other","commands the version launcher handles","design/adr/0025-version-pin-and-updates.md:12",["crates/forge-launcher/src/command.rs:41","design/adr/0020-one-server-lifecycle.md:11"],
  "ADR 0025 says every command, serve included, goes through the version launcher (ADR 0020: serve 'through the version launcher'); the launcher classifies exec, internal, serve, types and self as Exempt and reads no lock for them (spec 11.35).",
  "Every command, `serve` included, goes through the version launcher.  /  Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\") => Command::Exempt,","drift")
f("DRIFT","capabilities","test cases of a capability","design/adr/0014-tests-required-for-rules-and-policies.md:12",["design/adr/0015-capability-selector-is-a-port.md:12","spec/05-norms-capabilities-setups.md:257","schemas/capability.schema.json:1"],
  "ADR 0014 says capabilities have selected/not_selected cases and ADR 0015 that capability tests call the selector for real with answers kept in <cache>/selector/; spec 05.62 says a capability has no test cases and the capability schema has no `tests`.",
  "Capabilities have `selected`/`not_selected` cases.","drift")
f("DRIFT","tests","library crates without tests","design/adr/0007-tests-one-way-real-tools.md:12",["crates/forge-core/tests/core.rs:1","crates/forge-model/tests/conditions.rs:1","crates/forge-guard/tests/guard.rs:1","crates/forge-packs/tests/schemas.rs:25"],
  "ADR 0007: behaviour tests only, through the binary; library crates have no unit tests. Four library crates have integration test files exercising their API directly (rstest/proptest).",
  "Behaviour tests only, through the binary and the hook protocol ... Library crates have no unit tests or doctests.","drift")
f("DRIFT","pack-data","project override path of pack data","packs/python/data/comments.yaml:3",["packs/docker/data/docker.yaml:1","packs/docs/data/docs-mentions.yaml:3","packs/pre-commit/data/hook-managers.yaml:4","packs/python/data/condor.yaml:1","packs/python/uv/data/locks.yaml:1","packs/secrets/data/gitleaks.yaml:1","packs/sql/data/squawk.yaml:1","packs/terraform/data/tflint.yaml:1","packs/typescript/bun/data/locks.yaml:1","packs/typescript/data/comments.yaml:4","packs/typescript/npm/data/locks.yaml:1","packs/typescript/pnpm/data/locks.yaml:1","packs/typescript/yarn/data/locks.yaml:1","design/adr/0026-vocabulary-renames.md:15","spec/02-packs.md:72"],
  "14 pack data files tell the reader that a project's .forge/builtins/<name>.yaml (with underscores, e.g. hook_managers.yaml) replaces a key and cite old section numbers (§6.4). ADR 0026 renamed builtins/ to data/; spec 02.31 reads .forge/data/<name>.yaml. A project following the comment writes a file Forge never reads.",
  "# .forge/builtins/comments.yaml replaces a key.","smell")
f("DRIFT","project-facts","role markers","design/adr/0011-role-markers-not-role-names.md:10",["crates/forge-packs/src/model/support.rs:29"],
  "ADR 0011 lists the closed marker list as 8 markers; RoleMarker has 9 (formatter_config added). The ADR states the list rather than pointing to 03.51 only.",
  "(`vendored`, `non_source`, `excluded`, `tests`, `prose`, `tool_cache`, `type_environment`, `packaging`, 03.51)","smell")

for x in F:
    x["at"]=x["at"].lstrip('/')
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06-files.findings.jsonl','w') as o:
    for x in F: o.write(json.dumps(x,ensure_ascii=False)+"\n")
print(len(F))
