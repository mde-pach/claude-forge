# Engine audit: tool knowledge left in Rust (branch forge/engine-provision, f1bbfbd4)

Independent read-only audit. Classes:
- a = leak, should be pack data;
- b = arguably engine-level (git, Claude Code protocol, Forge's own files, shell syntax);
- c = extension holding a table or layout that should be data.

Line numbers are as of f1bbfbd4.

Ticked items (`[x]`) are cleared; the note says where they went. Stage "languages"
(branch forge/engine-languages): the language table, ecosystem ids, the prose role, the dead code
and the minor items. Stage "ecosystems" (branch forge/engine-ecosystems): clusters 3 (the parsers,
now `forge-ecosystems`, by pack, declared in `ecosystem.yaml` `code`) and 4 (the checker's
environments, now each ecosystem's `environment`, `launchers`, `run_pinned` and `install`), and
Compose/Testcontainers (the docker/compose pack's code and builtin data). Stage "formats" (branch
forge/engine-formats): clusters 5 (the tool output formats, now adapters' `diagnostics`) and 6
(the hook managers, builtin data `hook_managers`; the Docker sockets, builtin data
`sandbox_values` and the docker pack's code in forge-ecosystems), and the offer and apply items. Stage D "mcp" (branch forge/engine-mcp): cluster 2. Stage E "types" (branch forge/engine-types): cluster 1 (the types engine: adapters' `types_engine` and `lsp`, the packs' types code in forge-ecosystems), forge.yaml's pack-declared sections, the guard's wrappers.

## forge-core
- [x] serena.rs:8-15,105-110 SERVER/TOOL_PREFIX/.serena files (a → serena adapter `mcp:` section) — done (the serena adapter's `mcp`: `server`, `files`; `mcp__<server>__` is Claude Code's naming, the engine's; forge-core's serena.rs is gone)
- [x] serena.rs:113-147 project_yml keys (a → template in packs/code) — done (`mcp.files` templates with `{name}`, `{languages}`)
- [x] serena.rs:152-183 serena_config.yml (a → serena data; YAML merge may be a code extension) — done (`mcp.home.settings: {file, key, entry, required}`; the one-key line merge is generic, no extension needed)
- [x] serena.rs:191-226 start-mcp-server args, uvx command (a → serena adapter) — done (`mcp.start: {args, project, from_cwd, without_forge}`; the `command -v claude-forge … exec claude-forge mcp <server>` wrapper is Forge's launcher)
- [x] serena.rs:43-75,85-102 TypeScript ≤6/≥7 gating, reads node_modules/typescript/package.json (a → typescript ecosystem fact ts.major) — done (a language's `version: {ecosystem, package, min, max, absent}`: the installed version by the ecosystem's `installed`, else the declared one from detection's deps; `installed_version` moved to forge-detect)
- [x] docker.rs:45-151 DOCKER_HOST/CONTEXT/CONFIG, context meta.json, socket paths for Docker/Podman/Desktop/OrbStack/Colima/Rancher (a → docker pack data + docker extension) — done (the sockets are builtin data `sandbox_values` `docker-socket.sockets` (docker pack); `DOCKER_HOST`, the context files and the ping are the docker pack's code in forge-ecosystems `docker`, reached by the render layer below the extensions' crate)
- [x] docker.rs:219-235 Docker API /_ping (a → docker extension) — done (forge-ecosystems `docker::answers`; forge-core's docker.rs is gone)
- [x] internals.rs:12 `models\.tsv` (a → derive from packs' table files) — done (forge-core's build script lists the rules' `table:` files)

## forge-render
- [x] plan.rs:134-200,295-310 Serena's .mcp.json entry, enabledMcpjsonServers, mcp__serena allow, pin, --local warning (a → generic pack-provided MCP server) — done (`mcp_setup` over `forge_packs::mcp::servers()`)
- [x] changes.rs:102-103 .serena/* owned paths (a) — done (the servers' `files`)
- [x] hooks.rs:88,91,101 matchers mcp__serena__.* (a) — done (`concat!` with the build's `mcp_tool_matchers!()`)
- [x] rules.rs:335-339 " with types (ty)" / "(the project's TypeScript)" (a → types-engine adapter name) — done (the language table's `types.says`)
- [x] rules.rs:480-509 {docker-socket} placeholder + Docker runtimes error (a → value supplied by docker pack) — done (any `{<name>}` of the builtin data `sandbox_values`: its `code` by name, its `missing` warning)
- [x] precommit.rs:35-41,99-138,142-168,219-282,367-437,515 husky/lefthook/pre-commit detection, install commands, block layouts (a → hook-managers table in a pack; insertion via offers' YAML editing). .git/hooks, core.hooksPath = b. — done (builtin data `hook_managers`: `husky` (typescript), `lefthook` (git), `pre-commit` (pre-commit pack): `rank`, `detect`, `name`, `file`, `installed`, `install`, `block: shell | {yaml: {list, item} | {map, key, entry, unless}}`; the insertion stays render's generic marked-block YAML edit, since the offers' `yaml_items` adds a key to each item of a list, not an item or a nested key; `BlockKind` is the data's key, `hooks` git's)

## forge-cli
- [x] mcp.rs:25-115 MCP proxy knows only serena; SERENA_HOME; index command; forge-serena-replay (a → generic MCP proxy over pack server data) — done (`claude-forge mcp <server>` over the servers; `home.variable`, `index`)
- [x] mcp.rs:117-230,259-300 .serena/project.yml parsing, probe get_symbols_overview, serena_config.yml (a) — done (the languages file is the `files` entry holding `{languages}`; `probe`, `paths`)
- [x] mcp.rs:392-443 language servers python_ty/typescript/typescript_tsgo commands, init options, paths (a → `lsp:` entries in python/typescript packs) — done (stage E: adapters' `lsp: {languages, run, init, paths: {<name>: {candidates: [{project, version} | {tool, file} | {program}], missing}}}` on ty, typescript-language-server, typescript-native; the hub fills the templates)
- [x] test_cmd.rs:357-378 pyproject⇒Python; .venv vs node_modules; uv sync vs bun install (a → ecosystem.yaml install command + env dir) — done (the manifest's ecosystem's `install`, its environment's `dir`)
- [x] project/apply.rs:222-310 Serena index/check; disables serena@marketplace plugin (a) — done (per server set up; `conflicts.plugins`)
- [x] project/apply.rs:530-560 biome.json linter.rules switch-off (a → biome adapter `switch_off`) — done (`switch_off: {expects, files, path, value}`)
- [x] project/mod.rs:383-392 rule id testcontainers/sandbox-docker + Linux note (a → rule data, note with OS condition) — done (the rule's `notes: [{os: linux, says}]`)
- [x] offers/mod.rs:284-292,360-364 match Ecosystem::Npm/Pypi, norm_py (a) — done (`declared(<ecosystem id>)`, names normalised by the ecosystem's `names`)
- [x] offers/mod.rs:295-307,645-665 Compose services, Testcontainers modules, forge.yaml docker.compose (a) — done (the builtin data `compose_services` through the docker/compose pack's code; forge.yaml `docker.compose.not-dependencies` stays, see forge-packs model.rs below)
- [x] offers/named.rs:20-130 named op `pytest` (a → runners-style data like the JS runners, or pytest extension) — done (the action `settings` with `tool: pytest` and a `layout`; the strictness forms are `strict[].set`, the plugins' ecosystem the tool's adapter's `environment`)
- [x] offers/named.rs:141-148 node_modules/{name}/package.json version (a) — done (the ecosystem's `installed` in its environment's `dir`)

## forge-check
- [x] tools.rs:13-17,64-78 VIRTUAL_ENV/bin (a → ecosystem env data) — done (`environment.variable`, `bin`)
- [x] tools.rs:88-131 `uv run -q --frozen|--isolated` by python.pm (a → runner per pm value) — done (python/uv's `launchers` with a `manager`)
- [x] tools.rs:141-182 node_modules/.bin, .venv/bin, bun.lock ⇒ bun run --bun, uv.lock, hoisting (a) — done (the environments by `rank`; bun's and uv's `launchers` with a `lock`, uv's `alone`)
- [x] tools.rs:200-228 fallback `uvx -q --from` (a → provision data) — done (the ecosystem's `run_pinned`)
- [x] engine.rs:25,207-233 DEFAULT_PY 3.12, venv, site-packages (a) — done (`environment.runtime`, `variable`, `dir`; the ecosystem of the language whose `types.engine` is python)
- [x] engine.rs:36-42,125-132,261-345 engine languages Python/TypeScript, ty, node_modules/typescript, node else bun (a) — done (stage E: generic over the adapters' `types_engine`: `run: [pinned]`, `package` (the ecosystem's `environment`/`installed`, its `missing` note), `runtimes: [node, bun]`, the pack code's `configure`)
- [x] pydeps.rs:132-247 ty unresolved-import text, deps from pyproject/Pipfile/requirements, .dist-info top_level/RECORD (a; runs every typecheck) — done (stage E: ty's `diagnostics.unresolved: {pattern, ecosystem, relative}`, the ecosystem's dependency sources, python's `code.modules` `python-modules`; forge-check `missing.rs` reads nothing unless a line matches)
- [x] base_tree.rs:155-175,200 pyvenv.cfg, node_modules linked, .vite/.vitest/.cache skipped (a → env dirs, tool-caches role) — done (`environment.marker`, `dir`, `base.as`; the caches are the role `tool-caches`, `**/node_modules/.cache` added to js-tool-caches)
- [x] base_tree.rs:233-347; checker.rs:1550-1562 PY_LEAKS script, .pth, __editable__ finder, PYTHONPATH (a → python extension) — done (python's `code.prepare` `python-paths` in forge-ecosystems, named by `environment.base.prepare`; the checker sets the variables it returns)
- [x] diagnostics.rs:21-35,119-147 ESLint stylish, "Would reformat:", Biome, Prettier, tsc (l,c) (a → adapter readers) — done (adapters' `diagnostics.lines`: eslint `header`, ruff, biome, prettier (`error`), tsc/vue-tsc/ngc `location`, vitest/jest/pytest `test`; the engine keeps `path:line[:col]` and `-->`)
- [x] diagnostics.rs:262-310,377-380 Vitest and pytest failure excerpts (a → test adapters' excerpt patterns) — done (adapters' `diagnostics.excerpt`: `summary`, `failures` with `section`, `most`, `block`; the engine keeps Forge's timeout line and the error-words fallback)
- [x] examples.rs:105-112; probe.rs:280-288 Language → extension (a → language table) — done (the language table's `example`)
- [x] examples.rs:193,379,403-441 example-project .gitignore, requires-python, TypeScript 5.9.3, tsconfig (a → example templates in packs) — done (the `.gitignore` is the ecosystems' environment `dir`s; stage E: the types engine's `examples: {files: {<path>: {text} | {json}}, requirement, defaults, types}`, ty's pyproject.toml, tsc's package.json (TypeScript 5.9.3 default) and tsconfig)
- [x] probe.rs:101-110,203,232-239 types-engine only for Python (a) — done (any language's `types.engine` whose adapter declares `types_engine`)
- [x] probe.rs:578-588 (+ forge-packs adapter.rs:268-278) AuditExample::Tsconfig (a) — done (`example: {config: {file, text}}`, tsc's tsconfig as data)
- [x] probe.rs:649-654 message node_modules/.bin, .venv/bin (a) — done (the environments' `bin_dir`, the adapter environment's `label`)
- [x] scope.rs:300-311 (dup forge-packs lint.rs:244-249) language → globs (a → one language table) — done (the language table's `files`)
- [x] astgrep.rs:30-38 extension → grammar (a; linked grammars themselves b) — done (the language table's `grammar` and `parses`; `GRAMMARS` stays)
- [x] scope.rs:399-412 (dup lint.rs:168-178) prose globs (a → docs/prose role) — done (the role `prose` (docs pack); the lint's probe paths stay, a test checks each is prose)
- [x] builtins/lock.rs:158-190 changed-lines fallback only package.json, skips node_modules (a) — done (the ranked locks' manifests; `installed-dependencies`)
- [x] builtins/machinery.rs:100 skip node_modules (a → role) — done (`installed-dependencies`)
- [x] builtins/machinery.rs:418-423; helpers util.rs:464 dependency_keys("package.json") (a minor) — done (`manifest_sections(manifest)`: `forge_pkg_deps` passes its file's name; the npm extension names package.json)
- [x] adapters.rs:157-174 npm version from package.json (a minor) — done (the ecosystem's `installed`; adapters' `package` is `packages: {npm: …}`)

## forge-engine (types engine)
- [x] python.rs:33-110 ty server, init options, languageId (a) — done (stage E: ty's `types_engine.servers`: `run`, `args`, `protocol: lsp`, `languages`, `capabilities`, `configuration: {ty: "{settings}"}`; the settings are python's code `ty`)
- [x] python.rs:290-350,410 site-packages, typeshed, src/, -stubs (a) — done (stage E: python's types code, forge-ecosystems `python/types.rs`)
- [x] python.rs:519-523,677-735 typing.Any, ty_extensions, Python text scanning (a) — done (stage E: python's types code)
- [x] typescript.rs:30-80 node_modules/typescript, native tsgo platform paths (a) — done (stage E: tsc's `types_engine.package` and `run: [{native, platforms, arches}, {script}]`, found by forge-engine `types::choose`)
- [x] typescript.rs:100-237 (+ rpc.rs Framing::TsServer) languageIds, tsserver protocol, tsc --lsp (a; Framing::Lsp is b) — done (stage E: `languages` by extension, `version` gates, `configure`; rpc's `Protocol` trait, LSP the engine's, tsserver's typescript's code `TsServerProtocol`)
- [x] typescript.rs:715-735,785-820,884,1172,1195 extensions, .d.ts, tsconfig, node_modules (a) — done (stage E: typescript's types code, forge-ecosystems `typescript/types.rs`: its preload, declaration modules and importers are its own TypeScript knowledge)
- [x] tsscan.rs (672 lines) TS declaration scanner (a → typescript extension; parsing allowed there) — done (stage E: forge-ecosystems `typescript/tsscan.rs`)
- [x] daemon.rs:247-261,293-360,449-451,510,549-555; lib.rs:50-58; config.rs:29-62 fixed python/typescript slots, PythonConfig/TypeScriptConfig (a → registry keyed by pack-declared languages) — done (stage E: `Lang` is the engine's name, `EngineConfig.servers` by it, `ServerConfig {section, command, runtime, package, settings}`, slots of `Box<dyn TypesServer>`, the code by `code.types` name)

## forge-hooks
- [x] events.rs:567-573; rules.rs:284-288 py/pyi, ts/tsx extensions, Language → engine Lang (a) — done (the language table's `types.edits` and `types.engine`, from the build-time index)
- [x] guard.rs:77-125,217-224,451-456; agents.rs:342-343 Serena tool handling, relative_path (a → MCP tool-kind data) — done (`tools: {read, edit, own, refused, other}`, `paths`; testedit.rs's per-tool simulation is `edits` forms `replace`, `write`, `body`, `insert`)
- [x] behaviour.rs:110 (and capabilities digest.rs:141-144) relative_path (a minor) — done (the servers' `paths`)

## forge-packs
- [x] model.rs:40 Language enum (a → language table; grammars stay engine) — done (`Language(String)`, checked against `<pack>/languages/*.yaml`)
- [x] model.rs:49 Ecosystem {Pypi, Npm} (a → ecosystems declared in ecosystem.yaml) — done (`Ecosystem(String)`, `ecosystems:` in ecosystem.yaml)
- [x] model.rs:189-199 ToolOff.tool ["biome"] (a → adapter-declared switch-offs) — done (any tool whose adapter has `switch_off`, the name matched against its `expects` when the packs load)
- [x] model.rs:1226-1250 forge.yaml `python:` untyped-packages, `docker.compose.not-dependencies` (a → pack-declared settings sections) — done (stage E: pack.yaml `settings: {<section>: <shape>}`, indexed at build time and merged into the generated schema; a local pack's section checked at load; python's and docker/compose's)
- [x] adapter.rs:98-105,337-345,417-420 Environment::Python, PlaceDeps{npm,pypi}, pypi field (a → maps keyed by ecosystem id) — done (`environment: <ecosystem id>`, `PlaceDeps` a map, `packages: {<id>: …}`)
- [x] ecosystem.rs:26-33 LOCK_READERS (a → parsers as extensions) — done (each ecosystem's `code.locks`, code in forge-ecosystems)
- [x] ecosystem.rs:170-184 Form: PEP 508, requirements, npm ranges, Poetry/Pipenv (a → extensions; dispatcher generic) — done (each ecosystem's `code.forms`, with a `shape`; forge-detect's `read_source` dispatches)
- [x] ecosystem.rs:60-63,318-375 compose:, testcontainers: schema sections (a) — done (the builtin data `compose_services`, typed by the docker/compose pack's code)
- [x] serena.rs (whole) serena.yaml schema (a → generic MCP-server schema) — done (forge-packs `mcp.rs`, an adapter's `mcp`, in schemas/adapter.schema.json; packs/code/serena.yaml is gone)
- [x] offer.rs:194,233,595 step action pytest (a) — done (`settings`: `SettingsOp`, `SettingsLayout`)
- [x] validate.rs:556-560 `where deprecated` refused for Python (a → language capability flag) — done (`types.deprecated`)
- cli.rs:35-70; validate.rs:509 grammar vocabulary Venv, requirements, editable (b weak) — left (stage E): it is the guard's vocabulary of what a package command does (`does: venv`, option classes), which every tool's data uses; no tool's name or option is in it

## forge-detect
- [x] compose.rs (whole) image reference grammar, Compose, Testcontainers (a → docker/compose extension) — done (forge-extensions `docker/compose/services.rs`)
- [x] deps.rs:22-37,115-182,216-300 PEP 503/508, manifest readers, requirements syntax (a → ecosystem extensions) — done (forge-ecosystems `python`, `typescript`; PEP 503 stays a data-selected normaliser, `names: pep503`)
- [x] versions.rs:9-60 PEP 440, Poetry, npm ranges (a) — done (forge-ecosystems; Forge's own semver helpers, `coerce`, `lowest`, `satisfies`, `compare`, are forge-packs' `version`)
- [x] locks.rs:19-230 lock parsers (a) — done (forge-ecosystems; `locks.rs` keeps the rank-ordered dispatcher)
- [x] facts.rs:31-32,53-54,128-140,195,251; place.rs:101-109 DepFacts{npm,pypi}, FACT_PYTHON_PM, FACT_JS_PM, @scope (a) — done (`DepFacts.deps` by ecosystem; the ecosystem's `manager` fact and `names: scoped`)
- [x] roles.rs:888-910,970 module-path rules per language (a → language table) — done (the language table's `modules`)
- [x] tools.rs:62-66 forge_(helper|ratchet) runtimes (dead code: delete) — done (deleted)

## forge-helpers
- [x] untyped.rs (whole) PEP 561, dist-info, ty.toml, ty --python, revealed-type regex (a → python extension) — done (stage E: forge-ecosystems `python/untyped.rs`, python's types code's `configure`)
- [x] test_setup.rs:14-500 pytest half (a → runners-style data or pytest extension) — done (a tool's INI/TOML settings, generic over the layout: `Settings`, `settings`, `with_settings`)
- [x] util.rs:104-122 strip_script (legacy: delete) — done (deleted, with `util::Lang`)
- [x] keys/doc.rs:18 .npmrc ⇒ format (a minor → file-name→format table) — done (builtin data `config-formats`)

## forge-guard
- Stage "ecosystems": the installers' `local` and `environment_var` narrowed to their managers (`link:` for pnpm, Yarn and Bun; `VIRTUAL_ENV` for pip, uv, Poetry, PDM and Pipenv; `CONDA_PREFIX` for the conda family; pipx none).
- [x] parse.rs:898-934 shells and their -c (a → shell adapter grammar beside its stdin; list also misses fish, mksh) — done (grammar `shell` in code's `shell` adapter, with fish, mksh, su, busybox)
- [x] parse.rs:1085-1180 WRAPPERS and option tables (b weak; chronic/caffeinate and option tables are grammar-shaped data) — done (stage E: grammar `wrapper: {value, chdir, split, operand, lookup}` in code's `shell` adapter)
- parse.rs:884-897,935-950; rule.rs:331 cd/eval/find -exec/export (b)
- [x] checks/package.rs:142 VIRTUAL_ENV= (a) — done (grammar `environment_var` of Python's installers)
- [x] checks/package.rs:50 file:/link: (a) — done (grammar `local`)
- [x] checks/ephemeral.rs:324 "fetches the template from GitHub" (a minor) — done (grammar `templates: GitHub`)

## forge-tools, forge-capabilities, forge-launcher
- [x] forge-tools env_file.rs:1-6,77 "Forge's uv" text (a minor) — done (the pins with `provision.path`)
- jev / Forge release / typesafe URL (b; typesafe URL is a hardcoded third-party endpoint) — left (stage E): the capability engine is Forge's own service (§20), not a pack's tool; its base URL is already the machine configuration's `base` override (forge-capabilities machine.rs). An owner question whether it should move further

## forge-extensions (c)
- [x] lib.rs:67-68 pypi.org, registry.npmjs.org (→ supply-chain data) — done (builtin data `new_deps`)
- [x] supply_chain/mod.rs:15-19 new_deps.py/.mjs (legacy: delete) — done (deleted)
- [x] terraform/tools.rs:62-99 lock hcl, registry and GitHub layouts, HCL plugin block (→ tflint data) — done (builtin data `tflint`: `used`, `plugin.dir`, `plugin.block`)
- [x] docs/mentions.rs:13,17,19-22,97-99 test/doc path regexes, stop words, extension lists (→ roles, docs data, language table) — done (roles `test-files` and `docs`, builtin data `docs_mentions`, `language::matches`)
- [x] python/library/public_api.rs:46; django/drf/permissions.rs:28 test path patterns (→ roles) — done (role `test-files` (a `migrations/` directory stays theirs))
- python/library/public_api.rs:40-44 DeprecationWarning categories (weak)
- [x] python/import_linter/contracts.rs:231 config places (→ adapter config.places) — done (lint-imports' `config.places`)
- typescript/library/public_api.rs:28 extensions (→ language table) — left: its module-resolution order (`.ts` before `.tsx` … no `.cjs`) is the extension's own TypeScript knowledge, not a language's files; its test-path regex is the role `test-files` now
- [x] support/env.rs:27 env template regex (→ env-templates role) — done (the existing role `env-template`, widened to variants' templates)
- [x] kubernetes/manifests.rs:27-30; helm/lint.rs:24 templates/, Chart.yaml (→ helm roles) — done (roles `helm-charts`, `helm-templates`)
- [x] typescript/prisma/drops.rs:94 /migration.sql (→ prisma-migrations role) — done (role `prisma-migration-sql`, part of `prisma-migrations`)

## Biggest clusters
1. The types engine (~3,000+ lines: forge-engine python/typescript/tsscan, checker engine.rs, untyped.rs, pydeps.rs, mcp.rs language servers). (Cleared: stage E "types".)
2. Serena (core, packs, render, cli, hooks). (Cleared: stage D "mcp"; the hub's language-server commands stay with cluster 1.)
3. Ecosystem parsing in forge-detect, plus the Language/Ecosystem enums spread over ~15 files, with the extension lists duplicated four times. (Cleared: stages "languages" and "ecosystems".)
4. Python/JS environments in the checker (tools.rs, base_tree.rs, test_cmd.rs). (Cleared: stage "ecosystems"; pydeps.rs's own environment reading stays with cluster 1.)
5. Tool output formats in diagnostics.rs. (Cleared: stage "formats".)
6. Hook managers (precommit.rs) and Docker socket discovery (docker.rs). (Cleared: stage "formats".)

## Re-audit (stage F, branch forge/engine-final, from 9d7599b3)

A second read-only sweep after stage E found the items below; stage F cleared them.

### a: leaks
- [x] forge-check checker.rs `ruff_fixes` (ruff's `--show-fixes` summary parsed in the engine) — done (ruff's adapter `diagnostics.fixes: {start, file, code}`, read generically by `Formats::fixed`)
- [x] forge-check missing.rs `requirements/` — done (the directories the ecosystem's dependency sources' globs name)
- [x] forge-guard package.rs `" -r "` — done (the manager's `requirements: "-r"`, uv's and Pipenv's data)
- [x] forge-guard package.rs default pin `==` and the PEP 508 split — done (`declared.pin` and `declared.spec`, pip's `[<>=!~;]`, required for `{pinned}`; the requirement before its constraint, extras kept)
- [x] forge-cli offers/named.rs `"npm"` — done (the code moved to the typescript pack; the op names its `ecosystem`)
- [x] forge-cli offers/mod.rs `[extras]` — done (`add.services.extras` is a template, `"{package}[{modules}]"`)
- [x] forge-cli offers/mod.rs imports `forge_extensions::docker::compose` by path — done (pack.yaml `offer_code.services`, docker/compose's `compose-services`, reached through the build-generated registry)
- [x] forge-packs language.rs `ENGINES` — done (the engines the built-in adapters' `types_engine` serve, from the build index)
- [x] forge-packs ecosystem.rs `Names::Pep503` / `Names::Scoped` — done (ecosystem code of kind `names`, `pep503` (python) and `scoped` (typescript), selected by `names:`)
- [x] forge-packs keys `npmrc` format — done (the generic `kv-lines`; `.npmrc` mapped to it in npm's `config-formats` data)
- [x] forge-detect roles.rs `%(here)s` — done (a role value's `here`, alembic's data; the other interpolations are refused by its `matches`)
- [x] Cluster A, the offers' named operations (named.rs, forge-helpers test_setup.rs, offer.rs SettingsOp/SettingsLayout/TestRunnersOp/RunnerEdits) — done: pack.yaml `offer_code: {actions, services}`, indexed at build time (`for_each_offer_action!`, `for_each_offer_services!`); a step whose key names an action hands its value to the pack's function in forge-extensions (`python::pytest::settings`, `typescript::test_runners`, with the JS object-literal writer), which reads it with its own serde types through `offer::Env` and returns `offer::Part` (writes, dependency adds, texts). The engine keeps the generic forms and the file editors (INI keys and an object's members moved to `forge_helpers::edits`). The offer YAML is unchanged but for `extras` and the runners' `ecosystem`.

### c: tables in the extension crates
- [x] forge-ecosystems typescript/types.rs `DEPRECATED_CODES` — done (tsc's servers' `deprecated: [6385, 6387]`)
- [x] forge-ecosystems python/untyped.rs ty's config places — done (ty's adapter `config.places`)
- [x] forge-extensions supply_chain `Registries {pypi, npm}` and the `pypi|npm` argument — done (registries by ecosystem id from `new_deps` data; the argument names one; the protocols table keyed by id)
- python modules' `*.py` filters, condor's `pyproject.toml`, kubernetes/openapi/terraform extension lists, `SKIP_SUFFIXES`, public_api's `migrations/` and categories — left (weak: the extensions' own format knowledge)

### Decided engine-level (not leaks)
- The role-name vocabulary the engine names (`installed-dependencies`, `prose`, `tool-caches`, `test-files`, `formatter-configs`, `type-environment`, `lockfiles`, `vendored`, `non-sources`, `generated-sources`, `packaging-files`): slots of the engine's contract, filled by packs.
- The guard's package-manager model (`EphemeralExec`, `PackageAdd`, `PackageManager`; `Does`, option classes): a generic grammar every manager is data of.
- node-semver as Forge's range language (`forge_packs::version`): Forge's own normal form; ecosystems convert to it.
- The terminal escape (`TERM_PROGRAM` → OSC 9 / 777): terminal knowledge, not project tooling.
- The grammar list and TypeScript compiled as TSX: linked grammars.
- The environment model (interpreter, prefix, packages): every value is the ecosystems' data.
