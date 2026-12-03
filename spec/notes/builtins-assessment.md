# What remains in the builtins (assessment for stage 8b)

Not a spec chapter: an assessment for the owner. It covers every builtin a check command can call
(`BUILTIN_NAMES`, `crates/forge-check/src/shell.rs`: 88 names after stage 8a) and the 8 helpers
reached through `forge_helper` / `forge_ratchet` (`crates/forge-helpers`). It was written after
stage 8a moved the builtins' tables to builtin data (`<pack>/builtins/<name>.yaml`, §6.4).

Each builtin gets:

- **LOC**: non-test lines of its function and the helpers only it uses (approximate).
- **Rules**: the pack rules that call it.
- **Left**: the domain knowledge still in its Rust code.
- **Class**: the recommendation.
  - **M**: engine machinery. It is generic and stays.
  - **(1)**: the existing generic targets can express it. The entry sketches the rule.
  - **(2)**: it needs a new small generic mechanism, named by its letter (see *Mechanisms*).
  - **(3)**: it stays a tool-specific extension, because it does real parsing or speaks a protocol. See *Extensions owned by packs*.

## Stage F "final": the re-audit cleared, the stages' duplicates cut

Branch forge/engine-final (from 9d7599b3). The re-audit's leaks (spec/notes/engine-audit.md,
"Re-audit") are cleared, then the consolidation review's proposals.

- **Offer actions are pack code.** pack.yaml `offer_code: {actions: {<name>: <description>},
  services: {<name>: <description>}}`, built-in packs only, indexed by build.rs
  (`BUILTIN_OFFER_CODE`, `for_each_offer_action!`, `for_each_offer_services!`). An offer step's
  key that is no generic form names an action (`OfferStep.action`, flattened; an undeclared key is
  a load error); forge-cli hands the value to the pack's function (`forge_extensions::offer::ActionFn
  = fn(&dyn Env, &OfferStep, &Value) -> Result<Option<Part>, String>`), which reads it with its own
  serde types and returns `Part {what, why, edits: [Write | Add]}`. python/pytest's `settings`
  (`python/pytest/config.rs`, was forge-helpers test_setup.rs and cli named.rs), typescript's
  `test_runners` (`typescript/runners.rs`, the JS object-literal writer with it), docker/compose's
  services `compose-services`. The offer YAML is as it was but for `extras` (a template) and the
  runners' `ecosystem`.
- **Point leaks**: ruff's fix summary (`diagnostics.fixes`), the dependency directories (source
  globs), the guard's `-r` / `==` / PEP 508 split (`requirements`, `pin`, `spec`), the types
  engine's slots (from the adapter index), `%(here)s` (a role value's `here`), `kv-lines`, the
  names normalisers (ecosystem code `names`), tsc's deprecated codes, ty's config places, the
  supply chain's registries by ecosystem id.
- **Consolidation**: dead code and `History.unchanged`; one extension context (`Ext`; `all()` is
  `--all` or no base); `forge_packs::formats` (TOML/YAML/JSONC); `forge_core::text` (strip_ansi,
  last_line, dir, join, is_exe); build.rs parses each file once (generated sources byte-identical);
  `forge_packs::version` (compare, in_range, major); `forge_core::template` (one-pass filling:
  a value holding `{x}` is no longer filled again); `tree::pack_dirs`; `builtins::blocks`;
  `glob::source(glob, Mode::{Path, Case})`; `model::facts_hold` and offers' facts validated;
  offers' `exists` / `exists_any` (was `files` / `any_files`, migrated); `ToolConfig` is `places`
  only (ruff, ty migrated; `ends_search` on a place); `forge_core::builtin::accepts`, the one accept
  matcher; ty's `lsp.server` names its types_engine server; `deps::project_version`.
- **Skipped**: one key-path language (P7): `roles::navigate`, `jsonread::values` and
  `keys::path::Path` select differently (names reaching into lists of maps; `*` returning a list
  and `|` per segment; `[]` stepping into lists only) over ~60 shipped keys in ecosystem, role,
  reader and keys data: a data-language change, not a cut. The INI readers stay two (detection's
  is lenient, the keys target's is configparser's). `diagnostics.lines` into the reader (P13):
  med-high, left. The regex caches (P17) were not asked for.
- **Lines** (non-test Rust, `testlines.py`): production 74,881 → 74,831; inline tests 7,540 →
  7,650 (82,421 → 82,481 together). The cuts (~1,150 lines: forge-helpers −884, forge-cli −221,
  forge-check −131, the rest) pay for cluster A's move into pack code (forge-extensions +1,104:
  the actions' serde types, the `offer` registry and `Env`, the moved editors) and the shared
  modules (forge-core +154).
- **Behaviour**: release builds of 9d7599b3 and this stage on hand-made repositories (pytest on
  pyproject.toml with uv and Compose, pytest.ini, pytest 9's native table with Poetry; Vitest
  with and without a config, Jest in package.json and jest.config.js, Bun; Compose/Testcontainers
  for both languages; guard decisions on pip/uv/pipenv/npm commands in five project kinds;
  apply/remove; accept entries in six forms): identical but for the accept matcher, which held
  every form for every finding. **Accept: option A, chosen by the owner**: one matcher, the old
  reach. `accepts(change, text, message, path, Loose { message, contains })`: the full text and
  the path forms (`<path>: <msg>`, `<path>:0 <msg>`, `<path>:0 <rest>`) for every caller (the
  path forms were the extensions' and the keys builtin's only; they name the path, so they hide
  no other file's finding); the bare message for forge.yaml entries (§10.5, as before) and a keys
  check's own filter, not a builtin's own filter otherwise; an entry holding the text, and the
  public-API helpers' old sentence, for the extensions only. The guard's
  `{pinned}` keeps the requirement before its version constraint, extras included, as before
  (`requests[security]>=2` gives `requests[security]==<version>`; checked against 9d7599b3's
  guard, with an npm scoped `@scope/pkg@^1`). Unit-tested: ruff's real summary,
  `requirements/` sources, alembic's `%(here)s` paths.
- **Budgets** (release, interleaved new/old/new/old on a loaded machine): guard 5.3/5.3 ms vs
  5.0/5.3; test-edit lookup 9.0/9.2 vs 8.5/9.0; post-tool-use overhead 45.5/42.3 vs 42.3/46.0
  (tools 64.1/63.4 vs 63.9/65.4); no regression (post-tool-use's overhead is over its 30 ms
  budget for both builds under this load).
- **Tests**: `cargo test --workspace` green, clippy `-D warnings`, fmt; `forge test --builtin`
  3538 passed, 0 failed.

## Stage E "types": the types engine is generic, forge.yaml's sections are the packs'

Audit cluster 1 and the remaining items (`spec/notes/engine-audit.md`, ticked items).

- **The engine is a registry.** forge-engine keeps the daemon, the client, `judge`, the hub, LSP
  (`lsp.rs`: start, `initialize` with the section's capabilities, `workspace/configuration`
  answers, documents and versions) and an rpc `Protocol` trait (LSP's; tsserver's is the
  typescript code's). `Lang` is the language table's `types.engine` (a name, serialised as
  before); `EngineConfig.servers: {<engine>: ServerConfig {section, command, runtime, package,
  settings}}`; each slot holds a `Box<dyn TypesServer>` (`name`, `alive`, `stop`, `changed`,
  `answer`, `diagnose`, `check_change`, `preload_files`, `warm`), started by the code the
  section's `code` names (`types::Code {start, configure}`), `forge_ecosystems::types_code`.
- **The servers are data**: an adapter's `types_engine` (ty's, tsc's): `engine`, `code`,
  `label`, `server`, `preload`, `watch`, `package` (`{ecosystem, name, missing, absent}`, found as
  the ecosystem's `environment`/`installed` say), `runtimes: [node, bun]`, `servers` (by
  `version: {min, max}` of the package's major: `run` (`pinned`, `native` with npm's
  `platforms`/`arches`, `script`), `missing`, `args`, `protocol`, `languages` by extension,
  `capabilities`, `configuration` (`"{settings}"`), `configure`) and `examples`. A local adapter
  cannot have one (or `lsp`): the code is built in.
- **The code**: forge-ecosystems, declared as `code.types` (`ty` under pypi, `typescript` under
  npm) and `code.modules` (`python-modules`), registered by the build's macros like the forms:
  `python/types.rs` (ty's settings and configure, the bound expressions, hierarchy,
  site-packages/typeshed/-stubs, `typing.Any`/`ty_extensions`, import spans), `python/untyped.rs`
  (from forge-helpers), `python/modules.rs`, `typescript/types.rs` (both servers' requests,
  tsserver's protocol), `typescript/tsscan.rs`. The real-server tests moved with them
  (`forge-ecosystems/tests/{engine_servers,engine_daemon,spec_engine}.rs`).
- **The checker's config** is generic over the sections (the pinned tool, the package layout and
  its `missing` note, the runtime, `own_config` lines, the language's environment) and calls the
  code's `configure` (python's lists the untyped packages, reading its pack's forge.yaml section).
- **The hub** (`claude-forge lsp`) runs the built-in adapter whose `lsp` lists the language:
  `run`/`init` templates and `paths` candidates (`project` + `version`, `tool` + `file`,
  `program`). ty, typescript-language-server, typescript-native.
- **Unresolved imports**: ty's adapter's `diagnostics.unresolved: {pattern, ecosystem,
  relative}`; `forge-check/src/missing.rs` (was pydeps.rs) reads the ecosystem's dependency
  sources and its `modules` code only when a line matches (it used to read the manifests and
  site-packages on every typecheck stage's output).
- **Examples' projects**: `types_engine.examples` (ty: pyproject.toml; tsc: package.json with
  TypeScript 5.9.3 by default and tsconfig with the `@types`); `EXAMPLES_TYPESCRIPT` is gone.
- **forge.yaml sections**: pack.yaml `settings: {<section>: <shape>}` (a JSON Schema subset),
  indexed at build time, merged into the generated `schemas/forge.schema.json` (python's,
  docker/compose's `docker`); a local pack's section checked at load; own keys and (locally)
  built-in sections refused. `ProjectConfig.settings` keeps them as written.
- **Guard wrappers**: grammar `wrapper: {value, chdir, split, operand, lookup}` on the shell
  adapter's 15 commands; `WRAPPERS` and `wrapper_option` are gone.
- **Left**: the guard's grammar vocabulary (`does: venv`, option classes: generic); cd/eval/
  find -exec/export (shell syntax); the capability engine's URL (Forge's own service, already a
  machine-config override); DeprecationWarning categories; public_api_ts's resolution order.
- **Behaviour.** Release builds of 80182d9b (A) and this stage (B), `forge check --all --json`
  with every typed Python and TypeScript rule on hand-made repositories (a .venv with SQLAlchemy,
  an untyped package, a `-stubs` package, a declared missing import `requests`, an undeclared
  `numpy`, type errors; TypeScript 6.0.3 through tsserver, 7.0.2 native), cold and warm: outputs
  identical (timings aside); the guard on 12 wrapper commands: identical. The real servers' suites
  (ty 0.0.86, TypeScript 5.9.3, 6.0.3, 7.0.2) pass with the same verdicts. Invisible changes: the
  daemon's `want` hash (a running daemon of the old build is replaced), a TypeScript 7 server's
  name is its version's first word, the engine's package dirs for unresolved imports no longer
  look in `lib64`/`Lib` (a venv's `lib64` is a link to `lib`), a local adapter replacing ty's or
  tsc's tool takes its types engine away (a local adapter cannot declare one).
- **Budgets.** Release builds of 80182d9b (A) and this stage (B), the budget test run with each
  through `FORGE_TEST_BIN`, interleaved A B A B then B A B A, load 12 → 5: guard deny A
  6.1/7.0/8.0/8.0, B 6.4/6.3/6.8/7.0 ms; test-edit lookup A 12.2/11.4/13.2/12.1, B
  11.3/10.9/12.2/11.8 ms; Serena's `find_symbol` A 6.7/6.3/7.4/7.3, B 6.9/6.6/9.7/7.7 ms;
  post-tool-use overhead A 54.4/54.4/62.0/56.6, B 52.9/54.8/62.5/58.6 ms; tools A
  76/76/80/79, B 74/77/82/78 ms. `forge check --all` with every typed rule, A then B twice
  (daemon cold, then warm): Python cold 831/833 vs 726/731 ms, warm 557/732 vs 568/574 ms;
  TypeScript 6 (tsserver) cold 2363/2538 vs 2346/2501, warm 1668/1688 vs 1647/1684 ms;
  TypeScript 7 cold 1361/1436 vs 1343/1364, warm 697/716 vs 662/670 ms. No regression; the
  over-budget set is the baseline's (test-edit lookup's p99, post-tool-use's overhead, at times
  the guard's p99 under load).
- **Tests.** `cargo test --workspace`: 753 passed (747 before; new: `examples_render_their_dependencies`, `every_types_engine_names_its_code`, `forge_yaml_sections_are_the_packs`, `shapes_are_schemas`, `built_in_sections_are_the_packs`, `the_hub_runs_the_adapters_lsp`; the moved real-server suites pass against ty 0.0.86 and TypeScript 5.9.3, 6.0.3, 7.0.2). `forge test --builtin`: 3538 passed, 0 failed. clippy and fmt clean.

## Stage D "mcp": Serena is a pack's MCP server

Audit cluster 2 (`spec/notes/engine-audit.md`, ticked items).

- **The section.** An adapter's `mcp` (§17.8, `schemas/adapter.schema.json`), a built-in
  adapter's only and with a `provision: package` (Forge launches its pinned copy): `server`,
  `label`, `languages` (`pack` or root `files`, `exts`, a `version` condition, the `provider`:
  `server` or `{forge: [<pinned tools>]}`), `files` (templates: `{name}`, `{languages}`),
  `start` (`args` with the word `{project}`, `project`, `from_cwd`, `without_forge`), `home`
  (`variable`; `settings: {file, key, entry, required}`), `index`, `probe`, `paths`, `tools`
  (`read`, `edit`, `own`, `refused: [{tools, says}]`, `other`), `edits` (`replace`, `write`,
  `body`, `insert`) and `conflicts.plugins`. Serena's is `packs/code/adapters/serena.yaml`;
  `packs/code/serena.yaml`, forge-core's `serena.rs` and forge-packs' `serena.rs` are gone. The
  engine (forge-packs `mcp.rs`, about 450 lines with its tests) fills the templates, merges the
  home's one key, builds the launch command, and reads the kinds; Claude Code's `.mcp.json`,
  `enabledMcpjsonServers`, `mcp__<server>` names and Forge's launcher wrapper stay the engine's.
- **TypeScript's 6/7 split** is a language's `version: {ecosystem: npm, package: typescript,
  max: 6, absent: true}` (and `min: 7`): the installed version by the npm ecosystem's
  `installed` (`installed_version`, moved to forge-detect for the render layer), else the
  declared one from detection's dependencies. Not a fact: a fact is a place's named value with
  signals (§5.4), and nothing else asks for TypeScript's major; a package's version range is a
  condition any server can state.
- **The hot paths.** The build indexes each built-in server's name and section (JSON) in the
  adapters' index; `mcp::tool_of` tells a server's tools apart from the index alone (a
  `mcp__` prefix and a name), and parses the section once per process, only for a call of its
  tools. The hooks' matchers are `concat!` literals with the build's `mcp_tool_matchers!()`.
- **The test-edit ask** read Serena's tools by name (`replace_content`'s `needle`/`repl`/`mode`,
  `replace_symbol_body`'s `name_path`, …); it is the `edits` forms now, the engine keeping the
  replacement, the symbol-path rewrite (`/` → ` > `) and the block comparison.
- **Left.** The hub's language-server commands (`claude-forge lsp`: ty's `server`, Node with
  typescript-language-server and a `tsserver.js` path, the native compiler's `@typescript/*/lib/tsc`
  layout, the init options) are the types engine's servers (cluster 1, stage E), not Serena's
  data: Serena only names the language and Forge's hub answers. Only the hub's TypeScript
  version reads the ecosystem's `installed` now.
- **Behaviour.** The same, compared with dc3bfc1c (release builds) on hand-made repositories:
  `apply`, `plan`, `status`, `remove` and `apply --local` (Python with pytest, Go, a plain
  repository, the fastapi sample; TypeScript none, declared 7, installed 5, declared 7 with 5
  installed, declared 5 with 7 installed); the generated `.mcp.json`, settings, `.serena/` files
  and lock; Serena's tool calls under the hooks (shell and configuration refused, a read, the
  internals refusal on a read and a lock edit, the test-edit ask on `replace_symbol_body`,
  `replace_content` as a regular expression and `create_text_file`, an insertion, a rename,
  a memory, the reviewer's edit, the reminder and its reset); `claude-forge mcp serena` against
  a fake Serena in Forge's tool cache (its arguments, `SERENA_HOME`, `serena_config.yml`, the
  handshake passed through); `forge apply`'s check, index and plugin switch-off against it. All
  equal but commit hashes and repository ids. Invisible: the replayed handshake's id is
  `forge-mcp-replay` (it was `forge-serena-replay`; the proxy drops its answer), the settings'
  temporary file `.serena_config.yml.<pid>`. A local adapter with an `mcp` section is refused
  (there was no way to declare one before).
- **Budgets.** Release builds of dc3bfc1c (A) and this stage (B), the budget test run with
  each through the new `FORGE_TEST_BIN` (the same harness), interleaved A B A B then B A B A,
  load 21 → 3 (the last two rounds of the second set hit a load spike and are left out):
  post-tool-use overhead A 45.5/46.6/47.9 ms, B 46.1/49.3/46.0 ms; tools A 65.0/66.6/67.9,
  B 66.7/68.1/69.6 ms; guard deny A 5.4–5.5, B 5.6–5.9 ms; test-edit lookup medians A
  9.3/10.2/10.2, B 9.5/11.1/9.7 ms; the new case, Serena's `find_symbol`, A 5.9/6.2/6.2, B
  5.8/6.6/6.5 ms. hyperfine on one repository, 200 runs each, old/new/old/new: a Bash deny
  5.6/5.5/5.6/5.5 ms, `find_symbol` 6.1/5.7/5.8/5.6 ms, the refused shell 5.4/5.2/5.4/5.3 ms:
  no regression; an MCP call is slightly faster (the section is the index's JSON, where
  `serena.yaml` was parsed as YAML). The over-budget set is the baseline's (the test-edit
  lookup's p99, post-tool-use's overhead).
- **Tests.** `cargo test --workspace`: 747 passed (746 before; forge-core's and forge-packs'
  serena unit tests are forge-packs `mcp`'s seven, with `only_a_built_in_adapter_sets_up_an_mcp_server`
  and `an_mcp_section_is_checked`). `forge test --builtin`: 3538 passed, 0 failed.

## Stage "formats": tool output formats, hook managers, Docker sockets, offer and apply items

Audit clusters 5 and 6, with the offer and apply items (`spec/notes/engine-audit.md`, ticked items).

- **Step 0: the previous stage's budgets.** Release builds of 54ee32b9 (A) and 425affb9 (B), the
  budget test interleaved (A B A B, then B A B A) on a busy machine (load 4–20): post-tool-use
  overhead A 44.1/47.9/49.7/51.4 ms, B 47.0/49.5/52.0/51.5 ms; the tools' time (which holds each
  `forge_do` process) A 61.5–68.6, B 69.4–76.3 ms; the test-edit lookup's medians equal, its p99
  noise (A 11.4–15.4, B 10.3–25.1). Real: `forge internal do ruff lint` 17–20 ms (A) against
  23–24 ms (B), every `forge_do` and hook paying `ecosystem::builtin()`, which parsed the built-in
  ecosystem.yaml files and checked the merged data (its regular expressions compiled: ~3 ms of
  6–10 ms in a fresh process). Fixed first (c76c43d0): the built-in data is checked by the test
  suite, not at run time; `forge_do` 19.8 ms again, the budgets interleaved A C A C: overhead
  52.9/53.7 (A) against 50.6/54.0 ms, tools 69.8/69.3 against 68.7/72.8 ms.
- **Formats are the adapters' `diagnostics`** (§16.5): `lines` (a file's line, `error`; a
  `location`; a `header` and its indented lines; a failing `test`'s file) and `excerpt`
  (`summary`, `failures` with `section`, `most`, `block`). eslint (stylish), ruff (`Would
  reformat:`), biome (` format `), prettier (`[warn]` an error, `[error]`), tsc, vue-tsc and ngc
  (`path(line,col)`), vitest and jest (`FAIL  `), pytest (`FAILED|ERROR`; its sections, `E   `,
  `.py:N: …Error`), vitest (its FAIL block up to `⎯`, its frame `❯`). The engine keeps
  `path:line[:col]` and `-->`, Forge's own timeout line, the error-words fallback, placement,
  attribution and limits. Every adapter's forms apply to every check's output (a command may run
  any tool), as the engine's did; the built-in ones come from the build's index as JSON.
- **Hook managers are builtin data `hook_managers`** (§7.6): husky (typescript), lefthook (git),
  pre-commit (pre-commit pack). The YAML insertion is render's generic marked-block edit over the
  data's `list`/`item` or `map`/`key`/`entry`: the offers' `yaml_items` adds a key to each item of
  a list, a different edit, so it is not reused. `core.hooksPath` and `.git/hooks` stay git's.
- **Sandbox values are builtin data `sandbox_values`** (§7.2): `{<name>}` resolved by the entry's
  `code`, warned with its `missing`. The docker pack's `docker-socket` lists the sockets; its code
  (DOCKER_HOST, the context files, `GET /_ping`) is forge-ecosystems `docker`: the render layer
  plans the settings below forge-extensions (which depends on forge-check, which depends on
  forge-render), and already reaches forge-ecosystems through forge-detect.
- **Offer and apply items.** `settings` replaces the `pytest` action (a `layout` and `strict`
  forms as data; the INI/TOML editors generic); `switch_off` on Biome's adapter replaces
  apply.rs's Biome code and `ToolOff`'s enum; a rule's `notes: [{os, says}]` replaces
  project/mod.rs's Testcontainers note; an audit's `example: {config: {file, text}}` replaces
  `Tsconfig`; the examples' .gitignore is the ecosystems' environment directories.
- **Left.** The examples' manifests and tsconfig (examples.rs `project_files`): they are the types
  engine's project (chosen by `types.engine`, its default TypeScript, the `@types` it reads), best
  moved with cluster 1. The error-words fallback of an excerpt (`error`, `FAIL`, `Traceback`,
  `panic`, `refused`) and the attribution's `warning`/`error`/`0 errors` words stay the engine's
  heuristics, not one tool's format.
- **Behaviour.** In a workspace package's run, Prettier's `[warn] <path>` and `[error] <path>: …`
  now name the repository's path (`[warn] pkg/src/a.ts`; they named `src/a.ts`, which no changed
  file matched): every adapter form's path is prefixed, where the engine prefixed only some. The
  rule `testcontainers/sandbox-docker`'s hash changed (its `notes`): an applied repository's next
  `apply` lists it as changed. The lock's invalid-block message names the kind as its key
  (`a husky hook file`, it was `a Husky hook file`). Otherwise the same: compared with the
  previous binary on hand-made repositories (ESLint, tsc, Vitest, Prettier, Biome, ruff, pytest
  failures; apply and remove with pre-commit, lefthook, husky and lefthook `jobs`; the pytest
  offer on pyproject.toml and pytest.ini; the Docker socket entries), outputs and files equal.
- **Budgets.** Release builds, `FORGE_BUDGETS=1`, interleaved c76c43d0 (C, the step-0 fix) and
  this stage (N), C N C N, load 30 → 5: post-tool-use overhead C 45.3/44.6 ms, N 45.8/44.8 ms;
  tools C 68.5/67.0, N 69.2/67.6 ms; the guard 5.2–5.4 ms both (N's first run 10–11 ms under a
  load spike, its second 5.2 ms); test-edit lookup medians 9.1–10.6 ms both. The over-budget set
  is the baseline's (the test-edit lookup's p99, post-tool-use's overhead).
- **Tests.** `cargo test --workspace`: 746 passed (743 before; new: `the_forms_are_the_adapters`,
  `podman_machines_are_found_by_name`, `every_sandbox_value_has_its_code`). `forge test --builtin`:
  3538 passed, 0 failed.

## Stage "ecosystems": the parsers and the checker's environments

Audit clusters 3 (the parsers) and 4 (the checker's environments), with Compose and
Testcontainers (`spec/notes/engine-audit.md`, ticked items).

- **The parsers are the ecosystems' code.** A new crate, `forge-ecosystems`, one module per pack
  (`python`, `typescript`), holds the forms (PEP 508 `requirements`, `requirements-file`,
  Poetry/Pipenv `constraints`; npm `ranges`, the `pin`), the lock readers (`toml-packages`,
  `pipfile-lock`; `npm-lock`, `pnpm-lock`, `yarn-lock`, `bun-lock`) and the version forms they
  use (PEP 440, Poetry, npm ranges). Each ecosystem names them in `ecosystem.yaml`
  (`ecosystems.<id>.code: {forms, locks, prepare}`, a form with its `shape`); `forge-packs`'
  build script indexes the declarations and hands them to the crate as macros
  (`for_each_form!`, `for_each_lock_reader!`, `for_each_prepare!`), as `for_each_extension!`
  does for the extensions: a declaration without its function does not build. Detection
  dispatches by name (`deps::read_source`, `locks::locked`) and normalises names by the
  ecosystem's `names`; `LOCK_READERS`, `Form` and forge-detect's `versions.rs` are gone (the
  generic semver helpers and the JSONC reader are `forge_packs::{version, jsonc}`).
- **Why not the extension contract.** Extensions are `forge_*` builtins in `forge-extensions`,
  which sits above `forge-check` and `forge-detect`; detection, the guard and the hooks need
  the parsers below them, on their hot paths, before any pack is loaded. The parallel registry
  is generated the same way, costs a table lookup, and the parsers depend only on `forge-packs`.
- **Environments are ecosystem data.** `environment` (`label`, `rank`, `dir`, `bin`, `marker`,
  `variable`, `runtime: {exe, version, packages}`, `base: {as, prepare}`), `run_pinned`,
  `install`, and the ranked `launchers` (`lock` + `run`/`alone`; `manager` + `declared` + `run`)
  replace tools.rs's layouts and runners, engine.rs's Python environment, base_tree.rs's venv,
  node_modules and caches (now the role `tool-caches`), test_cmd.rs's install, probe.rs's
  message and the offers' installed npm version. Python's base-tree code (`.pth`, editable
  finders, `PYTHONPATH`, the leak check) is python's `prepare` code, `python-paths`.
- **Compose and Testcontainers** are the docker/compose pack's code
  (`forge-extensions/src/docker/compose/services.rs`) and builtin data `compose_services`
  (`compose` from docker/compose, `testcontainers` from testcontainers); the offers read them
  through that code.
- **Left.** forge.yaml's `python:` and `docker.compose` sections (pack-declared settings need a
  design of their own; `untyped-packages` belongs with the types engine), pydeps.rs's own
  environment reading (cluster 1).
- **Behaviour.** The guard's installers: `link:` only for pnpm, Yarn and Bun; `VIRTUAL_ENV` only
  for pip, uv, Poetry, PDM and Pipenv; `CONDA_PREFIX` for the conda family; none for pipx.
  `VIRTUAL_ENV=/opt/x npm install` (js.pm pnpm) is refused, `npm install link:../x` and
  `pip install link:../x` name a package, `CONDA_PREFIX=/opt/x conda install numpy` asks.
  A local pack's `ecosystem.yaml` can no longer carry `compose:` or `testcontainers:` (a
  project overrides `.forge/builtins/compose_services.yaml` instead). In a base tree, any entry
  of a `node_modules` matching `tool-caches` is left out (it was `.vite`, `.vitest`, `.cache` by
  name).

## Stage "languages": the foundation tables

Audit cluster 3, the enum part (`spec/notes/engine-audit.md`, ticked items), with the dead code
and the minor items. Later stages (ecosystem parsing, checker environments, diagnostics, Serena,
the types engine) build on these tables.

- **Languages are pack data.** `<pack>/languages/<name>.yaml` (§6.1, `schemas/language.schema.json`):
  `files`, `grammar` + `parses` (the extensions parsed with it), `example`, `ecosystem`,
  `modules` (`strip`, `index`, `roots`, `separator`: the `where` module rule), `types` (`engine`,
  `says`, `edits`, `deprecated`). python (python pack), typescript and tsx (typescript), yaml
  (code). `forge-packs/build.rs` indexes them (`$OUT_DIR/languages.rs`,
  `forge_packs::language`), so the hooks read them with no YAML. `model::Language` is a name
  (`Language(String)`), checked at load against the table (or `any`); a local pack's
  `languages/` is refused, as a local adapter's `provision` is. The engine keeps `GRAMMARS`
  (python, typescript, tsx, yaml: what forge-check links) and the types engine's two slots
  (`Lang::from_engine`). Replaced: scope.rs/lint.rs globs, astgrep.rs's two maps (and
  checker.rs's `lang_key` input), examples.rs/probe.rs extensions, engine.rs/hooks
  `engine_lang`/`lang_of`, detect's module rules, validate.rs's Python refusal (now
  `types.deprecated`), render's "with types (…)" (now `types.says`), probe's Python-only types
  engine (now any language's `types.engine` whose adapter declares `types_engine`), the
  extensions' test helper.
- **Ecosystems are declared.** `ecosystem.yaml` `ecosystems: {<id>: {description, label, names,
  manager, installed}}` (§5.3): `pypi` (python: `pep503`, `python.pm`, label PyPI), `npm`
  (typescript: `scoped`, `js.pm`, `installed: package.json name/version`). `model::Ecosystem`
  is an id (`Ecosystem(String)`), checked against the declarations (a local pack's
  `ecosystem.yaml` may add one). `DepFacts.deps` and adapters' `deps` / `packages` are maps by
  id; `environment: pypi`; `FACT_PYTHON_PM` / `FACT_JS_PM` are gone (the ecosystem's
  `manager`). The normalisers are a small enum (`exact`, `scoped`, `pep503`). The parsers
  (`deps.rs`, `versions.rs`, `locks.rs`, `Form`, `LOCK_READERS`) are the next stage's.
- **Roles.** `prose` (docs pack: what grep targets never read), `helm-charts`,
  `helm-templates`, `prisma-migration-sql`; `env-template` gains variants' templates
  (`.env.local.example`); `docs` reaches nested docs and READMEs; extensions read `test-files`
  (public_api_py/ts, drf_permissions, docs_mentions), `docs`, `env-template`.
- **Data.** builtin data `config-formats` (code; `.npmrc` from typescript/npm), `docs_mentions`
  (the common names), `new_deps` (the registries' URLs and variables), `tflint` (`used`,
  `plugin.dir`, `plugin.block`); lint-imports' `config.places`; command grammars' `shell`
  (`script`, `files`, `applets`: the shells, `su`, `busybox`), `local` (`file:`, `link:`),
  `environment_var` (`VIRTUAL_ENV`) and `templates: GitHub`; forge-core's build script lists the
  rules' grep `table:` files as internals (`models.tsv`); the env-file note names the pins with
  `provision.path`; `forge_lock` alone reads the ranked locks' manifests.
- **Deleted.** `HELPER_RUNTIME` (forge-detect), `strip_script` and `util::Lang`
  (forge-helpers), the `new_deps.py` / `new_deps.mjs` names.
- **Behaviour.** The guard parses `fish -c` / `mksh -c` text and a heredoc or piped text fed to
  fish or mksh (`fish -c '<command>'` is judged as `<command>`, as `bash -c` was); every other guard decision is
  the old one (the installers keep `file:`, `link:` and `VIRTUAL_ENV`, su and busybox their
  forms). `where deprecated` in a Python rule is refused with `… is not answered for python by
  its types engine (ty) (§15.7)`. A `.env.<variant>.example` is a template, no env file (the
  roles `env-template` / `env-files`, so the credential rules leave it alone). The extensions'
  test files are the role `test-files`: a non-test-named file under a nested `tests/` (or
  `test/`, `e2e/`) directory is now read by public_api_py/ts, drf_permissions and
  docs_mentions; their docs are the role `docs` (`**/docs/`, `**/README*`: as their regex
  was). kube_manifests skips any YAML under `templates/` below a chart (it was only the
  chart's own `templates/`); helm's chart is the nearest directory holding a `helm-charts`
  file. prisma_drops reads the role `prisma-migration-sql` (a forge.yaml `files:
  prisma-migrations` change no longer moves it). forge_lock alone skips a manifest in
  `installed-dependencies` (`.venv/`, `node_modules/`), and the engine's edit-time typecheck
  every such file (it was node_modules only). A `where` module of a language without
  `modules` (yaml, any) is its path (it was TypeScript's rule).
- **Budgets.** Release build, `FORGE_BUDGETS=1`, a busy machine (tests and other builds): before,
  the guard 5.6 ms median, user-prompt-submit 28.5 ms, post-tool-use overhead 43.5 ms; after
  (two runs), 5.3–5.7 ms, 28.3 ms, 43.5–44.1 ms. The over-budget set is the baseline's
  (capability selection's p99, the test-edit lookup's p99, post-tool-use's overhead), noise and
  standing items, not this stage's.
- **Tests.** `cargo test --workspace`: 730 passed (725 before; new: the language table's units,
  `languages_are_built_in_pack_data`, `ecosystems_are_declared`, `doc_probes_are_prose`,
  `shells_run_their_script_and_input_as_grammar_says`; `a_helpers_runtime_is_not_a_tool`
  went with HELPER_RUNTIME). `forge test --builtin`: 3538 passed, 0 failed.

## Stage 8c: tool pins and `runs_stdin` are data

The two leftovers the cleanup stage judged too large (below, under mechanisms I, H and K's "Left").

- **Tool pins → `provision:`.** Each pinned tool's adapter has a `provision` section (§16.2,
  §17.2): `version` (default `pinned` / `fallback`), then `release: {url, files, assets: {<platform>:
  {file, sha256}}}` (`{version}` in `url` and `file`) or `package: {from: pypi|npm, name, binary,
  sha256}`; uv's adds `path: [uv, uvx]` and `installs` (its `uv tool install` arguments, env,
  unset variables, `bin`, and the `runtime` Python 3.12 the lock pins), Bun's `installs` (the
  `package.json` manifest, `bun install` arguments, the `bun --bun <script>` launcher). New
  provision-only adapters: `serena` (code), `typescript`, `typescript-native`,
  `typescript-language-server` (typescript), `tflint-ruleset-{aws,google,azurerm}` (terraform; the
  tflint extension now declares them as tools it runs). forge-packs' `build.rs` indexes the
  sections into a static table (`$OUT_DIR/provision.rs`, `forge_packs::provision::builtin_pins`);
  forge-tools depends on forge-packs (no cycle: forge-packs depends only on forge-core, every
  binary already links both) and is a generic downloader and verifier: no tool name, URL, hash,
  uv or Bun command line is left in it. Only built-in adapters pin: the table is built from
  `packs/` alone, and a local adapter with `provision` is refused at load (even a copy of the
  built-in section). Integrity is unchanged: a release's sha256 is checked while it streams and
  before anything is extracted or run; a repackaged binary's (hadolint) after the install and
  before its marker. `forge.lock`'s pins and §17's generated table are the same (28 tools,
  `python`, `jev`; a script compared every version, URL, file and sha256 with the old table). Rust
  deleted: ~740 lines of catalog data and the uv/Bun-specific install code (forge-tools' `src/`
  2,379 → 1,721 lines, tests included); added: ~310 in `forge-packs/src/provision.rs` (model and checks),
  ~125 in `build.rs`. Serena's `.mcp.json` command takes its package, version and Python from the
  pins (`forge_core::serena::PACKAGE` is gone). Verified end to end with real downloads
  (`FORGE_TEST_NETWORK=1 FORGE_TEST_NETWORK_ALL=1`, a temporary cache): uv into `path/`, ty
  through uv, hadolint (upstream sha256), lockfile-lint through Bun, actionlint, osv-scanner.
- **`runs_stdin` → grammars.** A command grammar's `stdin` (§9.7: `value`, `program`, `reads`,
  `clusters`, `before`; `+` options where a list names one; `--x=v` is `--x`) says when an
  interpreter runs its program from stdin. Command-only adapters `shell` (code: sh, bash, zsh,
  dash, ksh, ash, mksh, fish) and `node` (typescript: node, nodejs); `stdin` added to bun's,
  deno's and python's/pypy's grammars. The guard reads them from the build-time index, so a hook
  loads no pack. A differential run of the old and new functions over ~794,000 generated command
  lines (18 command names, three words from 35 tokens) differed only on lines with `+o` / `+O`
  (now taking a value, as `-o` does) or `--print=…` / `--command=…`.
- **Behaviour.** `curl x | bash +o pipefail` is now denied (it was allowed: `pipefail` was taken
  as the script); `curl x | node --print=1` and `… | fish --command=ls` are now allowed (they run
  no program from stdin; only `--eval=` was read that way). A package install that leaves no
  executable says `bun installed …` / `has no … executable` where it said `Bun installed …` / `has
  no … command`; an installer that cannot run is named by its tool (`bun`). Nothing else.

Left, and why:

- **The capability engine's model** (`jev`, `CAPABILITY_MODEL`): Forge's own, not a tool's, so it
  stays in forge-tools and the lock.
- **The shells' own ways of running text** (`sh -c`, `eval`, `find -exec`, `xargs`) and the
  wrappers stay in the guard's parser (§9.7): shell syntax, not a command's grammar.
- **`forge test`'s example projects** run `uv sync` / `bun install` by name
  (`forge-cli/src/test_cmd.rs`), and the checker's runner logic names uv and Bun
  (`forge-check/src/tools.rs`): runner behaviour, not provisioning; out of this stage.

## Stage 8b: mechanism E is done

Item 11 of the plan. A whole-project tool's attribution is its adapter's reader (§16.5), and the
audits read through the same readers: one reader system.

- **JSON reports.** `format: json`: the output's first JSON document with the shape of
  `json.items` (a path: `summary.violations[]`, `[].messages[]`, `*` an object's values), each
  item's `json.fields` read in order: a path or the first of several, `{at, join}` a list field
  (a cycle's members), `except` (empty when another field's value: a module's own path), `quoted`
  (the line of the finding's file quoting another field: an import's specifier), `lookup` (a
  value of another list of the document: a rule's comment). `read`'s patterns then match an
  `on` text of the fields; `adds` patterns add fields, `sets` gives fields as texts (`why: "
  ({c})"`), the first other pattern gives `says`.
- **Severity as data.** `severity: {field, error, advice}` (`*` any level; `status` the run's
  exit status) replaces `levels`: an error fails, advice is given at Stop once per turn, any other
  level is no finding.
- **Attribution as data.** `attribute: {key, about, rerun, touched, all, swap}`: a finding in or
  about a touched file counts; `rerun` repeats the run on the base copy (`base: {files}` copies,
  or `base: {tree: true}`, §10.1's base tree) when a finding is in no touched file and keeps what
  it did not have, by file and `key`, counts and moved code as `whole::counted` did; `touched:
  false` compares the touched files too; `all: false` skips `--all`; `swap` reads a two-place
  finding from its touched side. The findings are marked as the change's. Also `files: top`
  (top-level directories and root files git sees), `report: <name>` (a file in the directory
  `{report}`), `{cache}` (Forge's cache for the tool), `cannot` (files a tool cannot read: a
  note), `fails_on: environment`, `{status}` in `fails`.
- **Absorbed.** `forge_knip` (knip's codeclimate items, `major`/`minor`, the base tree; its
  message variants are patterns on `check`), `forge_depcruise` (and its builtin data
  `depcruise`: `--config` with no file name reads the project's config by dependency-cruiser's own
  lookup, verified 16.0.0 and 18.7.2; the paths are `files: top`), `forge_jscpd` (the
  `threshold` / `exitCode` decision is jscpd's own exit status, 1, so `severity: {field: status}`;
  the requires test is the config file or package.json's `"jscpd": {`), `forge_osv` (`each:
  file`, `touched: false`, `cannot: *.lockb`; osv-scanner 2.7.0 reads `requirements-dev.txt`
  without the `requirements.txt:` prefix), `forge_trivy_config` (`each: dir`, `base: {files:
  [*.tf, …]}`, `{cache}`). The audit readers `codes-json`, `biome-json`, `eslint-json`, `gitlab`,
  `error-lines` are the adapters' `audit.report` (a JSON reading and severity, or a line pattern;
  ESLint's `fatal` a `skips` entry). About 1,030 lines of extension code left (with their unit
  tests), and the `AuditReport` enum's readers; the engine gained about 1,100
  (`forge-check/src/jsonread.rs` ~310 with tests, the attribution and JSON reading in
  `readers.rs` ~420, the model and its checks in `forge-packs/src/reader.rs` ~320).
- **Behaviour.** Compared on hand-made repositories, old and new binaries, with the real tools
  (knip 6.45.1, dependency-cruiser 18.7.2, jscpd 5.4.3, the pinned osv-scanner 2.7.0 and trivy
  0.75.0): the same findings, notes and texts (a new misconfiguration in an untouched file of
  the directory, a module the change left an orphan, a file it left unused, advisories the base
  had). What differs: osv-scanner's comparison with the base copy is by count of (package,
  advisory) where it was a set (a second vulnerable copy of a package the base had under that
  advisory is now new); trivy's base is a copy of the repository's Terraform files (`*.tf`,
  `*.tofu`, their `.json` and `.tfvars`) where it was the directory's files alone, so a local
  module (`source = "../modules/x"`) resolves at the base too; a base run that fails leaves
  trivy's touched-file findings with a note (it gave none) and osv's a `not checked` note with
  another text; dependency-cruiser reads the config dependency-cruiser picks when several exist
  (`.json` first, where Forge picked `.js`); a jscpd config `exitCode` other than 1 is still a
  run that could not run; the ty audit's other levels are warnings (as before), Biome's and
  ESLint's too.

Left, and why:

- **`condor` stays an extension.** Its kind and privacy policy alone could be patterns setting
  `level` on `{kind} {name}` (no lookaround in Rust's regex, so the dunder exception is an
  alternation), but the same decision needs two facts no reader has: whether a class is nested in
  a class's body (`class Meta`, read from the source's indentation) and whether the file is in a
  Python library workspace (the project facts per workspace). Its run also merges the project's
  `[tool.condor]` / `[tool.vulture]` `exclude` with Forge's role patterns anchored at the tree
  (condor's `--exclude` replaces the project's) and passes `.` only when the config has no
  `paths`; it compares the files condor could not parse in the two runs (stderr lines) before
  comparing findings; and it drops the kinds another active check's tool reports (`left_to`:
  ruff's F401). Half the policy as data and the overrides in code would split one decision, so
  it is kept whole. Its attribution is already `whole::counted`.
- **`import_linter` stays an extension.** Its report is a grammar with context: a contract's
  name is the line before a line of dashes (a lookahead no line reader has), carried over every
  chain under it, with the `… is not allowed to import …:` line; a chain is several lines; and a
  module is placed by Python's import semantics (`a.b` as `a/b.py` or `a/b/__init__.py` under a
  source root, the shortest path). Whether the change edited the contracts compares the
  `[importlinter]` sections of three file formats, and an `acyclic_siblings` dependency is
  compared with the base without its import count.

## Stage 8b: mechanisms I, H and K

Items 8 to 10 of the plan, and the two fixes item 7 left (§6.2's attribution wording; a local
rule outside a pack calls the extensions of the active packs again).

- **I: table-expanded grep.** A grep target's `table` (a TSV beside the pack's `pack.yaml`, its
  header the comment line holding a tab) and `patterns` (each a `pattern` with `{<column>}`
  cells, `rows` it is rendered for by their cells, `says` with `{<column>}` and `{<n>}` groups,
  `unless` an allowlist: a group that is a column's cell of some rows). Rendered when the rule
  loads; the table is part of the rule's hash. `ai-models/deprecated-model-ids` is a grep advise
  rule rendered from `models.tsv` (one pattern and finding per deprecated row, the dated-Claude
  pattern with the table's Anthropic ids as its allowlist); `ai-models/model-ids` renders its
  forbid from the table too, with a `variants` column for the ids that cover their suffixed
  variants (the `*` of `gpt-4-turbo*`). The provider prefixes, the dated-Claude regex and the
  family names are the rule's. `model_ids` is deleted (~170 lines), and the test renderer keeps
  only the ast-grep `rejects` lines. Behaviour: the deprecated ids are advice after the edit
  (grep `advise`) instead of at Stop (`forge_advise`), and a line naming two ids gives two
  findings, as before.

- **H: related files.** A file target `related` (§6.2): the files asked (`files`, `named` file-name
  globs), the `names` each declares (sources in order, the first that applies: a pattern's group,
  in `within` blocks if given, or a block's own name when a line of it matches `has`; `new`
  against the base copy, with `known` patterns), its related files (path `templates` with
  `{file}`, `{dir}`, `{name}`, `{stem}`, `{module}`, or the project's `files` whose `same` template
  reads alike; `{module}` is the path below the outermost `package` directory), and what must
  hold: every name in each related file, or the file's `mention` in one of them (`established`:
  where the first related file already names another file of the set that declares names). And
  a machinery builtin, `forge_related <tool> <file>…`, printing the related files the builtin
  data `related` describes (`named`, `related` templates, `turn`). They absorbed:
  `related_py_tests` (`python/pytest`'s `related` data: a test file is its own test, a module's
  are `tests/**/test_{name}`; the rule calls `forge_related 'pytest' {files}`), `stub_sync`
  (`python/stub-sync`: `__all__`'s entries or the top-level defs, new against the base, in each
  `.pyi` of the same `{module}`), `models_registered` (`python/sqlalchemy/alembic/model-registered`:
  a class whose body sets `__tablename__`, its `{stem}` named in `{dir}/__init__.py` or
  `alembic/env.py`, outside comments, where `__init__.py` names another model module). About 320
  lines of extension code left (`stubs.rs` ~125, `pytest/` ~80, `models_registered` ~105 with
  its helpers) for ~620 of engine (`forge-check/src/builtins/related.rs` ~300, the target in
  `files.rs` ~150, the model and validation ~165). Prisma's migrations layout is the role
  `prisma-migrations` (the extension reads its `migration.sql` files, the rule's scope and
  fallback use the role); `alembic/env.py` is the model rule's template. Behaviour: the registry
  test reads "`__init__.py` names (as a word, outside comments) another module of the package that
  maps a table" where the extension parsed its import statements and took any module containing
  `__tablename__`; `forge_related` lists the project's files (tracked, untracked but not ignored)
  where the extension walked `tests/` on disk (a git-ignored test file is no longer run); a
  model file under a directory named `test_*` is now asked.

- **K: Dockerfile records.** ast-grep 0.45.3 (the repository's) has no Dockerfile grammar, and
  none is vendored, so K is the grep variant: `records: <name>` reads logical records as the
  builtin data `records` describes the syntax (`dockerfile`, the docker pack's: `continued`,
  `comment`, `head` whose group 1 is the key, `stage`); `key` keeps records of these keys,
  `after: {key, pattern}` those after such a record in the stage; a pattern's `at` group places
  the finding, `{key}` is the record's key. `installs` reads a record's commands with the
  guard's parser and asks the adapters' command grammars (§9.7) what each installs: `any` (the
  project's dependencies: `sync`, `requirements`) or `unlocked` (`packages`, `option`,
  `instead`), from a new option class `locked` (pnpm and yarn `install`, yarn alone, bun
  `install`, uv's new `sync` subcommand). They absorbed `docker_secrets` (two patterns, an
  `unless: {group, matches: '_FILE$'}`), `docker_locked` and `docker_copy_order`, and deleted the
  builtin data `docker_installs` (six files) and `docker`'s secret keys (~360 lines of extension
  code and data, for ~450 of engine in `forge-check/src/grep.rs`). `docker_nonroot` stays: its stage graph (a final stage's USER inherited
  through named stages) is no pattern. Behaviour: the secret and lock rules now run after an
  edit too (grep forbid), and the copy-order advice after the edit (grep advise) instead of at
  Stop; `pnpm add`, `yarn add` and `npm install <pkg>` say they add packages (pnpm's and yarn's
  were not reported; npm's said "use npm ci"); the fixes read "add --locked or --frozen", "add
  --immutable or --frozen-lockfile", and a package added says "the project's manifest and lock
  file" for every manager; the copy-order advice is at the install command's line, once per
  RUN; an `ARG`/`ENV` whose later `NAME=value` names a secret is reported (`ARG A=1 B_TOKEN=2`,
  and `ENV KEY value` whose value holds `x_TOKEN=`); `yarn` with options other than
  `--immutable`/`--frozen-lockfile` and no subcommand is no install for the grammar; the guard
  now knows `uv sync` (a `sync`): in a Poetry or Pipenv project it is refused as `uv add` is.

- **The offers' test-runner editors.** Vitest's, Jest's and Bun's keys left
  `forge-helpers/src/test_setup.rs` for the offer's data (`runners`' `edit`: `object`,
  `created`, `table`, `under`, `setup`, `shuffle`, `skip`): one generic editor
  (`with_runner_setup`) inserts members in code, edits a TOML table, or edits JSON in place, by
  the config's kind; the `editor: vitest|bunfig|jest` enum is gone. Its tests are the old ones,
  driven by the offer's data, with the same outputs; no behaviour changed.

## Stage 8b: the extension contract is done

Item 7 of the plan. Every builtin that is not engine machinery is an extension (§6.4): code that
belongs to a built-in pack, which declares it in its `pack.yaml`:

```yaml
# packs/terraform/pack.yaml
extensions:
  - name: tflint
    description: "Forge's pinned tflint with Forge's config and the providers' pinned rulesets (plugin provisioning)."
    data: [tflint]
    tools: [tflint]
    rules: [terraform/tflint]
```

- **Declared, indexed at build time.** `forge-packs/build.rs` indexes the declarations as it
  indexes adapters (`forge_packs::extension::builtin()`) and checks them: names unique and not
  the machinery's; each data name some pack's `builtins/<name>.yaml` and one pack's extensions'
  only (other packs give keys of it: `docker_installs`); roles and tools existing; `rules`
  exactly the rule files that call `forge_<name>`. It also generates `for_each_extension!`, from
  which forge-extensions builds its registry: a declaration without its function does not
  compile. `BUILTIN_NAMES` is gone: the preamble's shell functions are the machinery
  (`forge_packs::extension::MACHINERY`, 19 names) and the index's names (30); the crates' `ALL`
  tables are gone.
- **Refused at load.** A check command calling a `forge_<name>` that is neither machinery nor
  declared, or an extension of a pack not active wherever the rule's pack is (its own, its
  ancestors, what they require, transitively), is an invalid rule; a local pack declaring
  `extensions` is refused. A local rule (`.forge/rules/`) is its id's pack's; one outside any
  pack calls any active pack's extensions (planning decides which are active).
- **One crate, a module per pack.** `crates/forge-extensions`, its modules the pack tree
  (`src/python/sqlalchemy/alembic/`, `src/typescript/prisma/`, `src/supply_chain/`…), replaces
  `forge-builtins-{data,infra,code}` and the helper half of `forge-helpers` (which keeps the
  engine's shared code: `keys`, `edits`, `untyped`, `util`, and the offers' `test_setup`). One
  crate rather than one per pack: ~11,000 lines, and a crate per pack would be 23 small crates
  each depending on forge-check, with the shared views (`support/`) a crate of their own; one
  crate keeps one registry, one dependency edge for the CLI, and its shared code private.
- **The contract.** An extension is `fn(&Ext, &[String]) -> Report`, `Ext` holding
  `BuiltinCtx`, `CheckCtx` and the options. `support::data_of` reads only the data names its
  pack declared for it (another is a Forge failure note), parsed into the extension's own serde
  types; `support::Declared` runs only the tools declared for it that have an adapter (a
  tflint ruleset, pinned without one, is its own data); `support::read_op` likewise for adapter
  readers. The roles it lists are documentation and checked to exist, not enforced at run time
  (roles are a global vocabulary, §15.4). No extension names a rule id (tests aside).
- **Moves.** `env_example` split by owning pack: `env_example_py` (`python`) and
  `env_example_ts` (`typescript`), the `.env` template core shared in `support/env.rs`;
  `public_api` split into `public_api_py` (`python/library`) and `public_api_ts`
  (`typescript/library`); the helpers are called by name (`forge_new_deps pypi|npm`,
  `forge_drf_permissions {files}`), and `forge_helper` is gone. `related_py_tests` left the
  checker for `python/pytest`; `forge_lock`, generic over the `lock` data, moved from
  forge-builtins-data to the checker's machinery. `prisma_drops` left `sql.rs` for
  `typescript/prisma`; `helm` left `kubernetes.rs` for `kubernetes/helm`.
- **Documented with its pack.** Each pack's §13 page lists its extensions (generated): what
  each decides, what it reads, the rules that call it.

The extensions, by pack:

| Pack | Extensions |
|---|---|
| `docker` | `docker_nonroot` |
| `docker/compose` | `testcontainers_advice` |
| `docs` | `docs_mentions` |
| `kubernetes` | `kube_manifests` |
| `kubernetes/helm` | `helm` |
| `openapi` | `openapi_specs` |
| `python` | `condor`, `env_example_py` |
| `python/django/drf` | `drf_permissions` |
| `python/import-linter` | `import_linter` |
| `python/library` | `public_api_py` |
| `python/pip` | `pinned_requirements` |
| `python/sqlalchemy/alembic` | `squawk_alembic`, `alembic_fk_index` |
| `supply-chain` | `new_deps` |
| `terraform` | `tflint` |
| `typescript` | `snapshot_stale` (Vitest's and Jest's rules), `env_example_ts` |
| `typescript/library` | `public_api_ts` |
| `typescript/prisma` | `prisma_drops` |

Class (2) builtins waiting for their mechanism (`pinned_requirements`; the roles by content
`kube_manifests`, `openapi_specs`; **E**'s `osv`, `trivy_config`, `knip`, `depcruise` and
`jscpd` are data since the E stage) are extensions too until then: what the engine keeps is
machinery only. (The table above is as item 7 left it; the E stage removed those five.)

The machinery, and why each is: `do`, `exec_tool`, `pinned` (a tool through its adapter, §16);
`once`, `advise`, `accept_hint` (advice and accepted changes, §10.7); `role`, `role_files`,
`scope_files`, `state_file` (roles and the check's files); `keys`, `files` (the `keys` and file
targets); `lock` (generic over the `lock` data); `large_files`, `new_files`, `test_edits` (the
change's files and tests, generic over roles and `test-blocks.yaml`); `toml_get`, `pkg_deps`,
`fact` (readers of the project: a TOML key, the ecosystem data's sections, a fact).

Left, and why:

- **Rule ids in data.** `condor`'s `left_to.rule: python/lint` and the `lock` data's `kept_by`
  name rule ids; both are data a project can replace, in the pack that owns the rule. Naming a
  tool operation instead (`ruff lint` run by an active check) needs the active checks' commands
  in the check context; not done.
- **Hardcoded layouts in extension code**: Prisma's `prisma/migrations/*/migration.sql`,
  pytest's `tests/**/test_<module>.py`, `alembic/env.py`. Done with **H** (above): pytest's is
  the `related` data, `alembic/env.py` the model rule's template, Prisma's the role
  `prisma-migrations`.
- **The offers' test-runner editors** (`forge-helpers/src/test_setup.rs`) still held Vitest's,
  Jest's and Bun's keys. Done in the next stage: the offer's `runners` data.
- **WASM or subprocess extensions** for local packs: a sentence in §6.4, no code.
- **The forbid and advise attribution.** §6.2 said a match counts on a line the change added;
  §10.3 and §10.8 say every line of a changed file, and the checker does that on every path. That
  is the owner's design of commit 954dead4 ("Attribution by touched file"). Done in the next
  stage: §6.2's `forbid` and `advise` now say a match in a file the change touched counts, and
  `--all` counts every file; no behaviour changed.
- **A local rule outside a pack** (`nowhere/x`) called no extension after this stage. Done in the
  next stage: it calls the extensions of any active pack again (as before this stage); it loads,
  and planning leaves it not enforced where the pack of one it calls is not active.

## Stage 8b: mechanism G is done

Item 6 of the plan. A rule's `when.facts` (§6.1) gates it on facts (§5.4), and the database and
dialect sniffing left Rust for ecosystem data:

- **The gate.** `when: {facts: {<fact>: value | [values]}, note}` beside `when.deps`. It is
  judged when the rule runs, on this machine, never when the repository is planned: `db.url`
  reads `DATABASE_URL` and `.env`, so a plan-time gate would make the lock and the rules files
  differ between machines (a fresh clone without `.env`, CI without a local database). The rule
  stays in the plan and the lock; the checker leaves it out where its facts do not hold
  (silently, or with `skipped: <note>` for a check that was due); `forge status` lists it under
  `Left out here (facts on this machine):` (`gated_here`), `forge explain` says why. Only the
  facts a gate names are computed, from the ecosystem data, once per place and check run, and
  only when one of the rule's targets is about to run: the hooks' cached plan holds no fact, so
  nothing is added to its key. A project overrides a fact with a local pack's signal (a lower
  rank decides first). Names and values are validated like the guard's `fact`.
- **The facts** (ecosystem data): `db.url` (`none`, `postgresql`, `mysql`, `sqlite`, `other`:
  `DATABASE_URL` in the environment, `.env`, `alembic.ini`'s `sqlalchemy.url`), `db.host`
  (`none`, `local`, `remote`: the local hosts as regular expressions), `sql.dialect` (Supabase's
  directory, Flyway, Sqitch, Atlas, drizzle.config's `dialect`, then `db.url`), `alembic.sqlite`
  (`render_as_batch=True`, a sqlite URL). Signals gained `env:` (a variable, with `regex`), a
  `file` list, and a directory (`supabase/migrations/`). `forge_fact <name>` prints a fact to a
  command (better-auth's adapter-or-local-database test).
- **Absorbed.** `db_url`, `local_db` and the check field `requires_local_db` (the four
  migration checks gate on `db.host: local` with the note `no local database`); `squawk_role`
  and its Postgres deciders (the `squawk` data's `postgres`: `sql/migration-lint` gates on
  `sql.dialect: postgresql` and runs `forge_do squawk lint`); `drizzle_squawk` and Drizzle's
  dialect reader (the same gate, the role's files); `alembic_files` (the rule's
  `grep -lE "^revision…"` over `forge_role_files @alembic-migrations`); `alembic_batch` and its
  data (an ast-grep forbid gated on `alembic.sqlite`, `op.<op>` from the list in the rule, not
  under an `if`/`elif` on the dialect); `alembic_data_downgrade` (an ast-grep advice: a
  `downgrade()` that neither changes rows nor raises in a module whose `upgrade()` does, or no
  `downgrade()`; the composition held, no code was needed); the helper `fk_index` (an ast-grep
  advice on `mapped_column(...)` / `Column(...)` with a `ForeignKey(...)` and no `index`,
  `unique` or `primary_key=True`, gated on `db.url` not `mysql`); `alembic_fk_index`'s MySQL
  test (the rule's gate).

`BUILTIN_NAMES` 53 → 47 (`forge_fact` added; `alembic_batch`, `alembic_data_downgrade`,
`alembic_files`, `db_url`, `drizzle_squawk`, `local_db`, `squawk_role` deleted); the helper
builtins 4 → 3 (`new_deps`, `public_api`, `drf_permissions`). About 640 lines of Rust left
(`sql.rs` ~430, the helper ~260, the machinery's ~75, `ctx.rs`' ~40) for ~150 of engine
(`forge-check/src/facts.rs`, the signals' `env`, lists and lazy listing, the status lines).

Left, and why:

- **`alembic_fk_index` stays code** (class 3), not merged with the `fk_index` rewrite: it
  correlates columns across statements of `upgrade()` (a `ForeignKeyConstraint` or
  `create_foreign_key` naming a column, an `op.create_index` or `CREATE INDEX` leading with it
  later). An ast-grep rule sees one call at a time: on what autogenerate writes
  (`sa.Column("author_id", …)`, `sa.ForeignKeyConstraint(…)`, then
  `op.create_index(op.f("ix_posts_author_id"), …)`) it would advise on every indexed column, and
  miss the constraint forms. Only its MySQL test moved to the gate.
- **`drf_permissions`**: G covers no part of it. Its gate ("the settings Django runs with set a
  restrictive `DEFAULT_PERMISSION_CLASSES`") needs the settings module resolution
  (`DJANGO_SETTINGS_MODULE` from manage.py, wsgi.py or asgi.py, star imports followed), which no
  signal condition expresses: a regular expression over settings files would pick
  `tests/settings_test.py` or `settings/prod.py` instead of the module Django runs with (its
  examples hold both cases). The view-class walk through the project's ancestors is the
  `where` supertype question (§15), not G. It stays class (3)-ish, as the plan said.
- **Plan-time conditions do not name a machine's fact.** `detect.facts_any`, a context item's
  `when.facts` and a capability's `when` are judged when the repository is planned; the
  built-in packs name no `db.*` or `sql.dialect` there (stated in §5.4, not enforced).
- **The added-lines filter of `forbid` and `advise`.** §6.2 says a forbid or advise match
  counts on a line the change added; the checker takes every match in a changed file (it did
  before this stage too). `python/sqlalchemy/fk-index`, an advice now, therefore names a foreign
  key column already in an edited model (the helper named only the columns the change added).
  That is the design of commit 954dead4, attribution by touched file; §6.2 says so since the
  stage after item 7.

## Stage 8b: J, L and the cleanups are done

Item 5 of the plan, and the leftovers of B, A and the earlier engine stages. Each moved a fact
out of Rust into pack data, under a generic mechanism:

- **L.** A tool a check command names is wrapped where its adapter says Forge finds it (the
  project's, Forge's pinned release, or the tool its `pick` chooses); `forge_exec_tool` resolves
  it. `pick` is data (`[{tool, files, contains, missing}]`): OpenTofu's detection and kustomize's
  fallback to kubectl left Rust (`opentofu_pick`, the `Pick` enum). `forge_ty`,
  `forge_terraform` and `forge_kustomize` are deleted; no copy of `tf_bin` was left.
- **J.** `forge_pkg_deps` and the lock check read package.json's sections from the ecosystem
  data (`peerDependencies` now counts); `new_deps` reads pyproject.toml's dependency entries
  (PEP 621, groups, uv's and Poetry's tables, their skips) from it; the changeset command is the
  project's: a file target's text may say `{<data>[<fact>].<key>}`, and the JS lock data gains
  `exec` (`{lock[js.pm].exec} changeset`).
- **One lock builtin.** `forge_lock <tool>` replaces `forge_uv_lock` and `forge_js_lock`;
  `forge_lockfile_updated` is `forge_lock` alone, beside them on the same lock data: the
  changed-lines fallback where no active lock-sync check keeps the lock (`kept_by`).
- **helm** runs kubeconform's adapter `validate`; the builtin data `kubeconform` is deleted.
- **Test blocks** name themselves (`$NAME` in `test-blocks.yaml`): `DEF_NAME`, `DECL_NAME` and
  `VI_MOCK` are deleted.
- **Comments by language**: the builtin data `comments` (python's, typescript's) and
  `compare: {comments: true}`; the untested-change rules use it.
- **Keys leftovers.** uv's minimum version has one source: a `version-at-least` without
  `version` takes it from the target's `setup` step (`{setup}` in its text). pytest's places
  have one source: the adapter `config` gains ordered `places` (INI sections), read by
  `config: pytest` (the three deprecation rules, the ratchet) and by `forge apply`'s pytest
  setup; the builtin data `pytest` is deleted. `hint: accept` is the engine's text. A generic
  `in-set` op (names read from another file's keys, or from each workspace package's file;
  `unless` on that file; `allowed` values) absorbs pm_policy's pnpm-catalog and pnpm-workspace:
  `pm_policy` is deleted.
- **Engine leftovers.** `named: forge-do` (a tool only `forge_do` names, never a shell function);
  the facts a guard target's `fact` and an adapter's commands name are validated (built-in ones
  at load and in tests, local ones against the repository's facts).

`BUILTIN_NAMES` 58 → 53; the helper builtins 5 → 4 (`new_deps`, `public_api`, `drf_permissions`, `fk_index`).

Left, and why:

- **Tool pins** (`forge-tools/src/catalog.rs`, ~800 lines of versions and sha256 per platform)
  stayed in Rust: a stage of its own. Done in stage 8c (above).
- **`runs_stdin`** (the guard's shells and interpreters reading their program from stdin) stayed:
  a grammar stage. Done in stage 8c (above).
- **typescript/drizzle/migration-present** keeps its own `//` skip: its block comments are a
  compare block, which a line skipped as a comment would not start.
- **The dependency sections in the pnpm rules' key paths** (`{dependencies,…}.*`) are written in
  the rules; a key path cannot name the ecosystem data's sections yet.

## Stage 8b: mechanism B is done

The `keys` target (§6.2, §10.5) asserts what config files say against the change's base, from
pack data: a file (glob, format, table, or a tool's adapter `config`), a key path, an operation,
the text the agent reads. It absorbed:

- the config ratchet (`forge_ratchet`, both halves) and its three `ratchet` data files;
- `forge_openapi_ratchet`;
- pm_policy's npm-scripts, pnpm-builds, yarn-scripts and pnpm-overrides;
- `forge_cooldown <pm>` (and the four `cooldown` data files), `forge_uv_cooldown` (and its data);
- `forge_trusted_deps`, `forge_version_changed`, `forge_ci_jobs`, `forge_dep_major_match`;
- the helpers `pytest_filterwarnings` and `node_version`.

Left, and why:

- **pm_policy's pnpm-workspace and pnpm-catalog.** Both hold a dependency of a changed
  package.json to a set read from elsewhere: the names of the workspace's packages (globs of
  directories, each package.json's `name`) or the catalog's keys, under `catalogMode`. That is a
  set-membership question across files, with a gate on another key and a value prefix
  (`workspace:`, `catalog:<name>`) the message chooses; none of B's operations is it, and making
  one would be pnpm's logic in the engine.
- **chart_version.** Its trigger is "a file of the chart changed" (a paired change, **C**); its
  `ct.yaml` keys are gates (`check-version-increment`, `chart-dirs`), not assertions. Done with
  **C** (below): the gates are a role, the Chart.yaml side a need's `key`.
- **The test-runner editors' keys** (`test_setup.rs`). They are offers' code-shape editors; B's
  edit side is only the `setup` of a created file (the offers' edits, now shared from
  `forge-helpers`). Moving their keys into the offer's `runners` is offers work. Done later in 8b
  (the I, H and K stage): the `runners`' `edit`.


## Stage 8b: mechanism A is done

An adapter's `findings.<op>` (§16.5) says how the operation's output becomes a check's findings:
the files (the caller's, the check's, a role, names, a config test), Forge's own files for the
run (a text, a builtin data entry, blocks of the project's YAML), copies with suppressions
neutralised, a base copy (`{base}`), runs once, per file or per directory, shared by a check run,
an operation that must succeed first, exit statuses (`ok`, `found`), output that says it cannot
judge (`skips`), GitHub annotations or line patterns with named groups, blocks (`start`, `adds`,
`end`), the codes kept (the caller's, a builtin data list), the check's own files, a hint. A rule
calls `forge_do <tool> <op>`. Adapters get a JSON schema (`schemas/adapter.schema.json`); a local
adapter is validated against it when it loads. It absorbed:

- `hadolint`, `zizmor`, `actionlint` (and its `actionlint` builtin data: the adapter's
  `blocks`), `editorconfig`, `gitleaks`, `lockfile_lint` (a new pinned adapter), `sqlfluff` (and
  its `sqlfluff` builtin data: the adapter's `requires`), `squawk_files`, `tf_validate` (and
  `tf_bin`), `typeorm_pending` (the data source's CLI is picked in the rule's shell),
  `oasdiff`, `openapi_lint` (the linter is picked in the rule's shell: Redocly's and Spectral's
  readers), `kube_linter` (its ignore annotation is the grep rule `kubernetes/no-lint-ignores`);
- the readers, arguments and messages of `osv`, `trivy_config` and `tflint`, and Squawk's for
  `squawk_role`, `drizzle_squawk` and `squawk_alembic`, which now read through
  `forge_check::builtins::read_op`.

About 1,770 lines left the builtin crates; the reader is about 1,500 (`forge-check/src/readers.rs`,
`forge-packs/src/reader.rs`), generic, and what E builds on.

Left, and why:

- **Which YAML is an OpenAPI document or a Kubernetes manifest** (`forge_openapi_specs`,
  `forge_kube_manifests`): read from the content (an `openapi:` key near the top; the first
  document's top-level `apiVersion` and `kind`, outside a chart's `templates/`), which no file role
  says. A role by content is not A; the two builtins only list files for `forge_do`.
- **`squawk_role`'s and `drizzle_squawk`'s Postgres deciders** (**G**), and Drizzle's config
  reader: they pick the files, then read through Squawk's reader. Done with **G** (above).
- **`squawk_alembic`'s revision range** (class 3): `down_revision` parsing and merge revisions.
- **The attribution of `osv` and `trivy_config`** (**E**), and **tflint's plugin provisioning**
  (class 3): they compare or prepare the runs; the runs are read by the adapters.

## Stage 8b: mechanisms C, D and F are done

Three file targets (§6.2) hold what a change does to files, from pack data: `pair` (C: files of
`changed`, as their `compare` reads them, need a changed file in each set of `needs`, by group
(`nearest`) and under preconditions (`if`); or each file has its `companion`), `immutable` (D:
files the base had, whose base copy passes the `content` test, are not modified, as `compare`
reads them, or deleted) and `forbidden` (F: files of the change, narrowed by a git attribute, a
header, a marker file above them, a sibling git ignores, or matched by directory). A rule's file
targets run as one check, `forge_files`. Role config gained a `yaml` source, `.` for the whole
document, booleans and numbers as text, and `extract`, so a role reads drizzle.config's text and
ct.yaml. They absorbed:

- C: `drizzle_migration_present` (roles `drizzle-schema`, `drizzle-migrations`), `chart_version`
  (role `chart-testing-charts`, and the `version` key as a need's `key`), `release_notes` (roles
  `changesets`, `towncrier-fragments`), `openapi_sync` (and its builtin data), `docker_ignore`
  (and the docker data's `env_excluded`), and `untested_change`;
- D: `applied_migrations`, `drizzle_applied`, `adr_edits` (MADR's status is the content test and
  the compare's skip);
- F: `credential_files` (its `.npmrc` line is the rule's grep forbid), `env_files`, `artifacts`,
  `generated_edits`, and their builtin data (`credential_files`, `artifacts`, `generated_edits`).

About 1,250 lines left the builtin crates (13 builtins; `BUILTIN_NAMES` 70 → 58 with
`forge_files`); drizzle.config's parser went with them (`drizzle_squawk` reads the role and the
dialect). The engine is about 1,300 lines (`forge-packs/src/files.rs`,
`forge-check/src/builtins/files.rs`, the role vocabulary), generic.

Left, and why:

- **The changeset command in the release note's text** (`npx`, `pnpm`, `yarn`, `bunx changeset`
  by lock file): the text names all four. Picking the project's is **J** (the package managers'
  commands from the ecosystem data).
- **Drizzle's `dialect`** stays read by `drizzle_squawk`, a Postgres decider (**G**). Done with **G** (above): a signal of `sql.dialect`.
- **Which YAML is an OpenAPI document** is the pair's content test now; `forge_openapi_specs`
  (the linters' file list) still sniffs it in Rust, as A left it.

| Class | Builtins | Helpers |
|---|---|---|
| M: engine machinery | 19 | – |
| (1) existing targets | 8 | 1 (`fk_index`) |
| (2) a new small mechanism | 48 | 5 |
| (3) a tool-specific extension | 13 | 2 (`new_deps`, `public_api`) |
| total | 88 | 8 |

Mechanisms: the 8b plan below orders them by value and effort.

- **B**: config-key assertions.
- **A**: adapter-declared output readers for checks.
- **C**: paired change.
- **D**: immutable at the base.
- **F**: forbidden files by role.
- **G**: `when.facts` gates on content facts.
- **J**: locks and dependency sources from ecosystem data.
- **L**: preamble wrappers derived from adapters.
- **I**: table-expanded grep.
- **H**: related-file templates.
- **K**: Dockerfile record grep.
- **E**: declarative whole-project attribution.

The first five items of the plan:

1. Mechanism **B**, in slices.
2. Mechanism **A**. Done in 8b (above).
3. Mechanisms **C** and **D**. Done in 8b (above).
4. Mechanism **F**. Done in 8b (above).
5. Mechanisms **J** and **L**, with the duplicate cleanups.

Stage 8a left these out of its moves, on purpose:

- **The per-tool comparators** of the ratchet and of pm_policy. Their *keys* are data now; their *logic* is mechanism B.
- **The test-runner config editors** (`test_setup.rs`: Vitest `setupFiles` / `sequence.shuffle`, bunfig `[test] preload` / `randomize`, Jest `setupFilesAfterEnv` / `randomize`). They are code-shape editors, and the keys only mean something to them. Moving the keys into the offer's `runners` is part of B's "edit" side (done in the I, H and K stage: the `runners`' `edit`). pytest's config places are data now (`pytest.config`).
- **SQL and Python idioms inside parsers**: the Alembic call names, the Prisma redefinition idiom, the env readers. Moving these is class (3) work.
- **`docs_mentions`' stop words and doc/test regexes.** This builtin's place is questioned below.
- **The spectral config names, the Kubernetes API group rule and the helm messages** in infra.
- **`untyped`'s site-packages suffixes.** They belong to the engine's §15.2, not to a builtin.

## A. Engine machinery (`crates/forge-check/src/builtins/machinery.rs`)

| Builtin | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `do` | ~75 | runs `<tool> <op>` through its adapter; the types-engine shortcut (§15.8) | 30+ (python/lint, typescript/*/run, terraform/fmt, …) | none | M |
| `exec_tool` | ~15 | the project's own dashed tool | the preamble's wrappers | none | M |
| `pinned` | ~20 | Forge's pinned tool (adapter `pinned`) | none directly | none | M |
| `helper`, `ratchet` | ~45 | dispatch to forge-helpers; the ratchet hint | the config-ratchet rules, the helper rules | none | M |
| `accept_hint`, `once`, `advise` | ~100 | the accept hint; output lines as findings; advice once per turn at Stop | typescript/npm/allow-scripts, …; 24 `forge_advise` rules | none | M |
| `role`, `role_files`, `scope_files`, `state_file` | ~55 | file roles; the check's files; a per-repository state path | typescript/angular/typecheck, typescript/better-auth/schema-check, typescript/typecheck, … | none | M |
| `toml_get` | ~40 | a one-line TOML value | python/project-table | none | M |
| `pkg_deps` | ~30 | package.json dependencies as `section\tname\tspec` | typescript/{astro,mcp,nestjs,npm,react}/… | three hardcoded sections (not `peerDependencies`) | done (8b, **J**): the ecosystem data's sections; `peerDependencies` counts |
| `ty`, `terraform`, `kustomize` | ~20 | named wrappers (`forge_pinned ty`, the picked Terraform CLI, `forge_do kustomize build`) | none | `terraform.rs::tf_bin` repeats the adapter's `pick: opentofu` | done (8b, **L**): deleted; the wrappers come from the adapters' `runner` / `pick`, and `pick` is data |
| `db_url`, `local_db` | ~65 | DATABASE_URL from the environment, `.env`, `alembic.ini`; whether its host is local | python/sqlalchemy/fk-index, typescript/better-auth/schema-check | `DATABASE_URL`, `.env`, `alembic.ini` `sqlalchemy.url`, the local hosts | done (8b, **G**): the facts `db.url` and `db.host`; `requires_local_db` is `when.facts: {db.host: local}`; `forge_fact` for commands; deleted |

## B. The checker's own (`crates/forge-check/src/builtins/{repo,tests}.rs`)

| Builtin | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `large_files` | ~55 | a file the change added or took over the limit, not a lock, not in LFS | git/large-files | none (8a: lock names come from the role and builtin data `lock`) | M |
| `lockfile_updated` | ~110 | a package.json whose dependencies changed needs lock lines naming each | typescript/lockfile-updated | none (8a: builtin data `lock`: rank, install, kept_by) | done (8b): `forge_lock` alone, beside the sync check on the same data |
| `new_files` | ~90 | new files, or those that name an existing sibling once rewritten | code/no-versioned-duplicates | none | M |
| `test_edits` | ~180 | tests existing at the turn's start keep their text | */no-test-edits | name regexes `DEF_NAME`, `VI_MOCK`, `DECL_NAME` | done (8b): `$NAME` captures in `test-blocks.yaml`; the regexes are deleted |
| `untested_change` | ~55 | code changed, no test changed | */untested-change | comment prefixes by extension | done (8b, **C**): a `pair` (the rule's files, comment lines skipped, need a test file); the builtin is deleted |
| `related_py_tests` | ~55 | the tests of the changed modules (`tests/**/test_<module>.py`) | python/pytest/run | pytest's naming, `conftest.py`, `tests/` | done (8b, **H**): `forge_related 'pytest'` over the builtin data `related`; deleted |

## C. `crates/forge-builtins-data` (now `crates/forge-extensions`, by pack)

| Builtin | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `sqlfluff` | ~80 | the project's sqlfluff lint where it is configured | sql/sqlfluff | the GitHub-annotation reader (config places: data) | done (8b, **A**): `forge_do sqlfluff lint`, an annotations reader; its config test is the reader's `requires` |
| `squawk_files`, `squawk_role`, `drizzle_squawk` | ~130 shared | the pinned Squawk, `squawk-ignore` neutralised, gcc output, blocking rules only; on Postgres targets | typescript/prisma/migration-lint, sql/migration-lint, typescript/drizzle/migration-lint | the gcc reader, the pragma neutralising, Drizzle's `dialect` (rules and Postgres deciders: data) | done (8b, **A**, **G**): `forge_do squawk lint` (copies, `squawk-ignore` neutralised, gcc lines from 0, `keep: squawk.blocking`); the Postgres deciders and Drizzle's dialect are the fact `sql.dialect`, the rules' gate; `squawk_role` and `drizzle_squawk` are deleted |
| `alembic_files` | ~30 | revision ids on stdin → their files | python/sqlalchemy/alembic/migration-lint | the `revision =` line | done (8b, **G** stage): the rule's `grep -lE` over `forge_role_files @alembic-migrations`; deleted |
| `squawk_alembic` | ~80 | `alembic upgrade down:rev --sql` piped to Squawk | python/sqlalchemy/alembic/migration-lint | down_revision parsing, merge revisions | (3) small; done for **A**: it reads through Squawk's reader (the rendered SQL as the copy's text); the range computation stays |
| `alembic_batch` | ~95 | on a SQLite-run project, ops outside `batch_alter_table` | python/sqlalchemy/alembic/sqlite-batch | `render_as_batch`, the sqlite URL, the dialect-`if` heuristic (op list: data) | done (8b, **G**): an ast-grep forbid on `op.<op>` (the list in the rule), not under an `if` on the dialect, gated on `alembic.sqlite`; the data and the builtin are deleted |
| `alembic_fk_index` | ~170 | an FK column of upgrade() gets a leading index | python/sqlalchemy/alembic/fk-index | SQLAlchemy/Alembic call names, `CREATE INDEX`, MySQL | (3); its MySQL test is the rule's gate (8b, **G**); not merged: it correlates columns across statements |
| `alembic_data_downgrade` | ~90 | an upgrade() that changes rows has a downgrade() that does or raises | python/sqlalchemy/alembic/data-migration-downgrade | row-changing calls and SQL | done (8b, **G** stage): an ast-grep advice (a downgrade() without row changes or raise in a module whose upgrade() changes rows); deleted |
| `models_registered` | ~110 | a module mapping tables is imported by the registry `__init__.py` or `alembic/env.py` | python/sqlalchemy/alembic/model-registered | `__tablename__`, the registry heuristic, `alembic/env.py` | done (8b, **H**): a `related` target (`mention: "{stem}"`, `established`); deleted |
| `prisma_drops` | ~240 | DROP COLUMN/TABLE through Prisma's SQLite redefinitions | typescript/prisma/destructive-migration | Prisma's migration layout and idiom, DDL parsing | (3); its layout is the role `prisma-migrations` (8b, **H** stage) |
| `drizzle_migration_present` | ~230 | a schema change that reaches the database comes with a migration | typescript/drizzle/migration-present | drizzle.config keys `out` / `schema` / `dialect`, 0.x and 1.x layouts, `relations()` | done (8b, **C**): roles `drizzle-schema` and `drizzle-migrations` read from drizzle.config's text; `relations()` is a `compare` block; the builtin and the config parser are deleted |
| `drizzle_applied` | ~35 | applied migrations are not edited | typescript/drizzle/applied-migrations | the out folder's layout | done (8b, **D**): `immutable` on `@drizzle-migrations` (read from `out`), `matching` its SQL and snapshots; deleted |
| `applied_migrations` | ~30 | role files at the base are immutable | 4 applied-migrations rules | none | done (8b, **D**): the `immutable` target; deleted |
| `typeorm_pending` | ~80 | `migration:run` then `migration:generate --check` | typescript/typeorm/migration-present | the three TypeORM bins by module kind, its output text | done (8b, **A**): `forge_do <cli> migrations-check`, `first: migrate`; the CLI picked in the rule's shell |
| `stub_sync` | ~125 | new public names of a module appear in its `.pyi` | python/stub-sync | `__all__`, the package walk | done (8b, **H**): a `related` target (`new` names, `same: "{module}"`); deleted |
| `condor` | ~500 | pinned condor now and at the base, attribution, kind policy | python/no-dead-code | the blocking policy by kind and privacy, `class Meta`, condor's JSON (kinds, roles, tables, hook prefixes, ruff dedup: data) | (3); stays after **E** (8b): nested classes and library workspaces are facts no reader has, the exclude merge and the unparsed-file comparison are its own |
| `uv_cooldown` | ~140 | `exclude-newer` ≥ cooldown, `required-version`, base-relative; fills a created pyproject | python/uv/exclude-newer | the two key names, the uv.toml-or-pyproject choice (settings: the offer's) | done (8b, **B**): a `keys` target; the builtin is deleted (`setup` makes the offer step's edit) |
| `pinned_requirements` | ~50 | an added requirement pins `==` where the file does | python/pip/pinned-requirements | requirements syntax (forge-detect's) | (2) a grep forbid on added lines gated on "the base file's lines all match" |
| `uv_lock`, `js_lock` | ~145 shared | the lock kept in sync (adapter `lock-check` / `lock`), advice or refusal by mode | python/uv/lock-sync, typescript/*/lock-sync | none (8a: builtin data `lock`) | done (8b): `forge_lock <tool>` |
| `env_example` | ~220 | pydantic-settings / Zod env fields appear in `.env.example` | python/env-example, typescript/env-example | `BaseSettings`, `env_prefix`, aliases, `createEnv`, `z.` chains | (3); the key extraction could become ast-grep + **H** |
| `version_changed` | ~95 | a changed manifest's version differs from the base | release/no-hand-version | package.json `version`, pyproject `[project] version` | done (8b, **B**): a `keys` target; the builtin is deleted (`unchanged`) |
| `release_notes` | ~85 | Changesets / towncrier fragments for a changed package | release/changeset-present | `.changeset/`, `private`, `[tool.towncrier] directory`, the four changeset commands | done (8b, **C**): two `pair`s (by the nearest package.json unless private; Python code); roles `changesets`, `towncrier-fragments`; deleted. The command is the text's (**J**) |
| `adr_edits` | ~100 | an accepted ADR changes only its status | docs/adr-immutable | MADR `status:`, `## Status` | done (8b, **D**): `immutable` with a `content` test on the base (accepted) and a `compare` leaving the status out; deleted |
| `docs_mentions` | ~290 | doc lines naming identifiers the change removed | docs/changed-identifiers | stop words (~150), definition regexes, doc/test path regexes | (3) heuristic advice. Question it: it decides on names, not facts ("rules are structural") |

## D. `crates/forge-builtins-code` (now `crates/forge-extensions`, by pack)

| Builtin | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `cooldown <pm>` | ~280 | a release-age setting ≥ cooldown, a package manager pinned new enough, base-relative | typescript/{npm,pnpm,yarn,bun}/release-age | the formats' readers, package.json pins (`packageManager`, `devEngines`) (settings: data since 8a, one builtin instead of four) | done (8b, **B**): a `keys` target; the builtin is deleted (`at-least`, `version-at-least`); the four data files are deleted |
| `trusted_deps` | ~45 | package.json gains no `trustedDependencies` | typescript/bun/trusted-deps | the key | done (8b, **B**): a `keys` target; the builtin is deleted (`no-new-entries`) |
| `lockfile_lint` | ~105 | pinned lockfile-lint: npm host, https, sha512 | typescript/npm/lockfile-lint | its arguments, its block report | done (8b, **A**): a pinned adapter, per-file runs, a block reader |
| `dep_major_match` | ~70 | `<pkg>` and `@types/<pkg>` share a major | typescript/express/types-match | semver range lowest | done (8b, **B**): a `keys` target; the builtin is deleted (`same-major`) |
| `osv` | ~175 | pinned osv-scanner on changed locks, new advisories | supply-chain/vuln-audit | its arguments, the markdown table reader | done (8b, **A**, **E**): the adapter's reader, per file, compared with the base copy by (package, advisory) in the touched lock too (`touched: false`); deleted |
| `gitleaks` | ~140 | pinned gitleaks on copies with Forge's config | secrets/gitleaks | its arguments and template (config: data) | done (8b, **A**): copies, `writes` (config from `gitleaks.config`, the template), the report file |
| `credential_files` | ~50 | credential containers, literal credentials in configs | secrets/no-credential-files | none (role `@credential-files`, `.npmrc` line: data) | done (8b, **F**): `forbidden` on the role, the `.npmrc` line a grep forbid; deleted |
| `env_files` | ~50 | tracked dotenv files; templates whose `.env` is not ignored | secrets/env-not-committed | `git check-ignore` of a sibling | done (8b, **F**): two `forbidden` targets, the second a `sibling` and `depends_on` .gitignore; deleted |
| `artifacts` | ~50 | output in the change (role, marker dirs) | git/no-build-artifacts | none (markers: data) | done (8b, **F**): `forbidden` by `directories` and by `marker`; deleted |
| `generated_edits` | ~35 | a changed file marked generated | git/generated-files | `linguist-generated` (header: data) | done (8b, **F**): `forbidden` by `attribute` and by `content` (advice); deleted |
| `editorconfig` | ~100 | pinned editorconfig-checker on files no format check covers | git/editorconfig | arguments, gcc reader | done (8b, **A**): `unformatted`, `requires`, a gcc reader |
| `model_ids` | ~170 | deprecated / unknown model ids on added lines | ai-models/deprecated-model-ids | provider prefixes, the dated-Claude regex and family names (table: `models.tsv`) | done (8b, **I**): a grep advise rule whose patterns `models.tsv` renders; deleted |
| `snapshot_stale` | ~175 | output code changed, its snapshot tests did not | typescript/{jest,vitest}/snapshot-stale | snapshot matchers, test paths, TS node kinds | (3); its regexes could be pack data |
| `knip`, `depcruise`, `jscpd` | ~140 / ~215 / ~175 | the project's tool, its JSON, attribution against the base | typescript/knip/unused, typescript/dependency-cruiser/rules, code/jscpd/duplicates | JSON shapes, severities, jscpd's `threshold` / `exitCode` (depcruise configs: data) | done (8b, **E**): JSON readers, `severity`, `attribute` (the base tree for knip and dependency-cruiser; jscpd's decision is its exit status); deleted with the `depcruise` data |
| `import_linter` | ~365 | lint-imports' text report placed on files | python/import-linter/contracts | its report grammar, config locations | (3); stays after **E** (8b): a grammar with context and lookahead, modules placed by Python's import semantics |

## E. `crates/forge-builtins-infra` (now `crates/forge-extensions`, by pack)

| Builtin | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `hadolint` | ~135 | pinned hadolint once per run, filtered by codes | 7 docker rules | its output reader, parse errors | done (8b, **A**): `forge_do hadolint lint <codes>`, `shared` (one run per check run), the parse error `once` |
| `docker_nonroot` | ~70 | the final stage runs as a non-root USER | docker/non-root-user | the stage graph, `root`/`0` (exempt images: data) | (3); no Dockerfile grammar for ast-grep (8b, **K**) |
| `docker_secrets` | ~40 | no ARG/ENV named like a secret | docker/no-secret-arg-env | the record walk (names: data) | done (8b, **K**): a grep forbid over `dockerfile` records; deleted |
| `docker_locked`, `docker_copy_order` | ~100 | installs from the lock; dependencies before `COPY .` | docker/locked-install, docker/deps-before-copy | the stage logic (commands: data) | done (8b, **K**): grep `installs` over `dockerfile` records, from the adapters' `commands` and their `locked` class; deleted with `docker_installs` |
| `docker_ignore` | ~55 | a `.dockerignore` that excludes `.env` | docker/dockerignore | the three locations (pattern: data) | done (8b, **C**): a `pair` with a `companion`; deleted |
| `chart_version` | ~110 | a changed chart bumps its version | kubernetes/helm/version-bump | `ct.yaml` keys, `charts` | done (8b, **C**): role `chart-testing-charts` (ct.yaml), a `pair` by the nearest Chart.yaml needing its `version` key changed; deleted |
| `kube_linter` | ~165 | pinned kube-linter with Forge's config | kubernetes/kube-linter, kubernetes/rbac-advice | the reader, manifest sniffing, the ignore annotation | done (8b, **A**): the config rendered from the codes, `own_files`; the manifests listed by `forge_kube_manifests` (a role by content); the annotation is the grep rule `kubernetes/no-lint-ignores` |
| `helm` | ~160 | `helm lint --strict`, `helm template` piped to kubeconform | kubernetes/helm/lint | helm's messages, Kubernetes' own API groups (schema locations: data). The kubeconform adapter's `validate` op holds the same locations, but the builtin does not use it | (3); done (8b): it runs the kubeconform adapter's `validate` |
| `tf_validate` | ~90 | `validate` per directory | terraform/validate | the init-needed messages; `tf_bin` | done (8b, **A**): per-directory runs, `skips` for `init`, a block reader; the adapter's `pick` replaces `tf_bin` |
| `tflint` | ~115 | pinned tflint, Forge's config and provider rulesets | terraform/tflint | the plugin layout (config, rulesets: data; pins: the ruleset adapters' `provision`, 8c) | (3) (plugin provisioning); its reader and arguments are the adapter's (8b, **A**) |
| `trivy_config` | ~120 | pinned trivy now and at the base, new HIGH/CRITICAL | terraform/misconfig | its template, severities | done (8b, **A**, **E**): per directory, compared with a base copy of the Terraform files (`attribute`, `all: false`); deleted |
| `zizmor`, `actionlint` | ~130 | pinned, offline, readers | github-actions/zizmor{,-advice}, github-actions/actionlint | flags, readers (actionlint's kept blocks: data) | done (8b, **A**): annotations with the location dropped; actionlint's config from the project's kept `blocks`, `unmatched` lines |
| `ci_jobs` | ~100 | jobs of push/PR workflows are not removed | github-actions/no-removed-jobs | `on:` triggers, `jobs:` | done (8b, **B**): a `keys` target; the builtin is deleted (`no-removed-entries` with `if`; a job moved to another workflow is not removed) |
| `openapi_lint` | ~135 | Redocly and/or Spectral on every spec | openapi/lint | config names, spec sniffing, two readers | done (8b, **A**): Redocly's and Spectral's readers, the linter picked in the rule's shell; the documents listed by `forge_openapi_specs` (a role by content) |
| `openapi_ratchet` | ~170 | Redocly/Spectral rules not lowered | openapi/config-ratchet | levels, file names | done (8b, **B**): a `keys` target; the builtin is deleted (`no-loosen` on levels, `no-removed-entries`, `no-new-entries`) |
| `oasdiff` | ~105 | breaking changes against the base | openapi/no-breaking | its arguments | done (8b, **A**): `{base}`, per-file runs, a `hint` |
| `openapi_sync` | ~110 | spec ↔ generated client changed together | typescript/openapi/{regenerate,no-generated-edits} | none (generators, header, configs: data) | done (8b, **C**): two `pair`s (content tests, `if` on the generator script, `any` of the alternatives, `compare: only` on package.json); deleted |
| `testcontainers_advice` | ~90 | Compose's services ⇒ tests use Testcontainers | docker/compose/tests-use-testcontainers | Compose service reading (mostly ecosystem data already) | (3) small |

## F. Helpers (`crates/forge-helpers`)

| Helper | LOC | What | Rules | Left | Class |
|---|---|---|---|---|---|
| `ratchet` | ~950 | loosened settings of changed tool configs | python/config-ratchet, typescript/config-ratchet | the comparators: ruff selector coverage by prefix, pytest addopts, mypy overrides by module, Biome groups, tsconfig `extends` (files, tables, keys, levels, patterns: data) | done (8b, **B**): a `keys` target; the builtin is deleted; the three `ratchet` data files are deleted |
| `pm_policy` | ~490 | npm/pnpm/Yarn script approvals, workspace and catalog protocols, overrides | 6 typescript/{npm,pnpm,yarn} rules | every key (`allowScripts`, `onlyBuiltDependencies`, `enableScripts`, …) (dependency sections: ecosystem data) | done (8b): the last two modes are `in-set` keys targets; deleted |
| `pytest_filterwarnings` | ~110 | filterwarnings has the entry or `error` | 3 python/pytest/*-deprecations-error | none (places: data) | done (8b, **B**): a `keys` target; the builtin is deleted (`contains-any`, `pick: first`) |
| `node_version` | ~90 | `.nvmrc` satisfies `engines.node` | typescript/node-version-file | the files and keys | done (8b, **B**): a `keys` target; the builtin is deleted (`satisfies`) |
| `drf_permissions` | ~360 | DRF views set permissions unless the default is restrictive | python/django/drf/permission-classes | DRF classes, decorators, settings resolution | (2) a `where` supertype question; G covers none of it (8b): the gate needs the settings module resolution, (3)-ish |
| `fk_index` | ~260 | a new FK column has a leading index | python/sqlalchemy/fk-index | SQLAlchemy calls | done (8b, **G**): an ast-grep advice gated on `db.url`; deleted. Not merged with `alembic_fk_index` |
| `new_deps` | ~690 | new dependency names exist, are not deprecated, not too new | supply-chain/new-{pypi,npm}-dep-exists | registry protocols, pyproject tables (npm sections: ecosystem data) | (3); done (8b, **J**): its pyproject tables are the ecosystem data's |
| `public_api` | ~750 | names leaving the public API keep a deprecation shim | python/library/deprecation-shim, typescript/library/deprecation-shim | deprecation idioms, exports | (3) |

## Mechanisms

| Id | Mechanism | Absorbs | Rust removable | Effort |
|---|---|---|---|---|
| **B** | Config-key assertions: a file (and its format: json, jsonc, yaml, toml, ini, npmrc; its place from the adapter's `config`), a key path, an op (no-loosen on ordered levels, no-new-entries, no-removed, stays-on/off, unchanged, ≥ duration in a unit, version ≥, contains-any, satisfies, same-major, coverage-by-prefix), base-relative ("what the change broke"); the setup's edit side shared with offers | ratchet, pm_policy, pytest_filterwarnings, node_version, cooldown, uv_cooldown, trusted_deps, version_changed, openapi_ratchet, ci_jobs, chart_version, dep_major_match; the test-runner editors' keys | ~2,600 | M–H |
| **A** | done in 8b (above). Output readers for checks declared in adapters (GitHub annotations, named-group regex lines, blocks; no JSON path was needed), codes filtered from data, a Forge-owned config from pack data, pragma neutralising, per-file/dir/project runs, a `{base}` placeholder, markers by exit status. The audit readers (`codes-json`, `biome-json`, `eslint-json`, `gitlab`, `error-lines`) stay the audits' own: four of five read a JSON report whole into a set of codes (§11), and the check readers read no JSON yet; **E**'s JSON readers are where they fold in (done in the E stage) | hadolint, sqlfluff, the squawk builtins, zizmor, actionlint, editorconfig, gitleaks, lockfile_lint, kube_linter, openapi_lint, tf_validate, oasdiff, typeorm_pending; the readers of osv, trivy, tflint | ~1,400 | M |
| **C** | done in 8b (above): `pair`. Paired change: files of A changed (meaningfully) ⇒ files of B changed or added; a companion file exists and matches | drizzle_migration_present, release_notes, openapi_sync, docker_ignore, chart_version (with B) | ~450 | L |
| **D** | done in 8b (above): `immutable`, its `compare` the `allow_diff`, its `content` the base precondition. Immutable at the base on a role | drizzle_applied, adr_edits | ~180 | L |
| **F** | done in 8b (above): `forbidden`, the predicates the target's. Forbidden files by role (git attribute, header regex, an ancestor's marker file, a sibling git-ignored) | credential_files, env_files, artifacts, generated_edits | ~200 | L |
| **G** | done in 8b (above): `when.facts` on rules, judged when they run, with content facts in the ecosystem data (sql.dialect, alembic.sqlite, db.url, db.host) | the Postgres deciders, Drizzle's dialect, db_url, local_db, requires_local_db, alembic_files, alembic_batch, alembic_data_downgrade, fk_index | ~640 | L–M |
| **J** | Locks and dependency sources from the ecosystem data | pkg_deps' sections, new_deps' pyproject tables, release's changeset commands | ~100 | L |
| **L** | Preamble wrappers from the adapters' `runner` / `pick` | ty, terraform, kustomize, `tf_bin` | ~35 | trivial |
| **I** | done in 8b (above). Table-expanded grep (a pack TSV rendered into patterns, an allowlist for unknown ids) | model_ids | ~170 | L |
| **H** | done in 8b (above). Related-file templates ("names must appear in the related file") | related_py_tests, stub_sync, models_registered | ~300 | M |
| **K** | done in 8b (above). Dockerfile logical-record grep (continuations joined, keyed by instruction, stage context) | docker_secrets, docker_locked, docker_copy_order | ~150 | L–M |
| **E** | done in 8b (above). Declarative whole-project attribution: a JSON reader → {path, key, about, severity}, a severity policy, an optional base rerun; the audit readers folded in | knip, depcruise, jscpd, osv, trivy_config (condor and import_linter stay) | ~1,030 | H (after A) |

## Extensions owned by packs (class 3)

Done in 8b (item 7, above): the proposal below is what was built, with every non-machinery
builtin an extension, not only class (3).

These are the builtins that stay code:

- squawk_alembic
- alembic_fk_index (fk_index is an ast-grep rule; the two did not merge)
- prisma_drops
- condor (E left it: nested classes, library workspaces, its exclude merge)
- env_example
- docs_mentions
- import_linter
- snapshot_stale
- docker_nonroot
- helm
- tflint
- testcontainers_advice
- new_deps
- public_api

The proposal makes them declared, pack-owned extensions instead of engine code:

- **Grouped by owning pack.** Each one moves to a crate or module named after the pack that owns it: `packs/python/sqlalchemy` → `forge-ext-sqlalchemy`, and so on. That pack declares it in an `extensions:` list in `pack.yaml`, giving each extension's name, what it reads (its builtin data names, the roles, the tools) and its rules. The loader then refuses:
  - a rule calling an extension no pack declares;
  - an extension whose pack is not the rule's own pack or a pack it `requires`.
- **Registered from the declaration.** `BUILTIN_NAMES` and the crates' `ALL` tables go away. Forge's build generates the registry from the packs' `extensions:` lists, the way it indexes adapters. An extension is "pack code": documented in the pack's spec/13 page, not in §6.4 or §10.
- **One contract.** An extension receives `BuiltinCtx` and `CheckCtx`, plus its builtin data, already parsed and typed by the schema the extension ships. It may not:
  - read another pack's data;
  - name a rule id.

  This removes the leftover rule-id couplings (`python/lint` in condor is data since 8a; `kept_by` replaces the `typescript/<pm>/lock-sync` string).
- **Overridable like any data.** A project changes an extension's data in `.forge/builtins/`, or disables its rules. It cannot replace the code. A local pack could, later, declare a WASM or subprocess extension behind the same contract.

## Ranked plan for 8b (value ÷ effort)

1. **B config-key assertions, in slices.** Done in 8b (above).
   1. `no-new-entries`, `stays-on/off`, `unchanged`, `≥ duration`: pm_policy (4 modes), trusted_deps, version_changed, cooldown + uv_cooldown, pytest_filterwarnings.
   2. Ordered levels: openapi_ratchet, and the ty, Biome and pyright parts of the ratchet.
   3. The bespoke comparators: ruff coverage, pytest addopts, mypy overrides.

   About 14 builtins and helpers, ~2,600 lines.
2. **A adapter-declared readers for checks.** Done in 8b (above): 15 builtins became `forge_do <tool> <op>` with a declared reader; osv, trivy and tflint read through them. It is a prerequisite of E.
3. **C paired change and D immutable-at-base.** Done in 8b (above): 9 builtins (with `untested_change`); the framework layouts are roles.
4. **F forbidden files by role.** Done in 8b (above): credential_files, env_files, artifacts and generated_edits are `forbidden` targets, their predicates the target's rather than the roles'.
5. **J and L, with the duplicate cleanups.** Done in 8b (above):
   - pkg_deps' sections from the ecosystem data;
   - `uv_lock` = `js_lock uv`;
   - `tf_bin` → the adapter's `pick`;
   - helm runs the kubeconform adapter's op;
   - lockfile_updated folds into the lock-sync checks.
6. **G `when.facts` gates.** Done in 8b (above): alembic_batch, alembic_data_downgrade and fk_index are ast-grep rules, the database and dialect sniffing is ecosystem data.
7. **The pack-owned extension contract** for class (3). Done in 8b (above): moves and a build-time registry; no behaviour change.
8. **I table-expanded grep** (model_ids). Done in 8b (above).
9. **H related-file templates** (related_py_tests, stub_sync, models_registered). Done in 8b (above).
10. **K Dockerfile records.** Done in 8b (above); ast-grep has no Dockerfile grammar, so docker_nonroot stays.
11. **E declarative whole-project attribution.** Done in 8b (above): knip, depcruise, jscpd, osv and trivy_config are readers' data, the audits read through the same readers; condor and import_linter stay extensions (reasons above).
