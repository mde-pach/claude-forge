# Engine audit: tool knowledge left in Rust (branch forge/engine-provision, f1bbfbd4)

Independent read-only audit. Classes:
- a = leak, should be pack data;
- b = arguably engine-level (git, Claude Code protocol, Forge's own files, shell syntax);
- c = extension holding a table or layout that should be data.

Line numbers are as of f1bbfbd4.

## forge-core
- serena.rs:8-15,105-110 SERVER/TOOL_PREFIX/.serena files (a → serena adapter `mcp:` section)
- serena.rs:113-147 project_yml keys (a → template in packs/code)
- serena.rs:152-183 serena_config.yml (a → serena data; YAML merge may be a code extension)
- serena.rs:191-226 start-mcp-server args, uvx command (a → serena adapter)
- serena.rs:43-75,85-102 TypeScript ≤6/≥7 gating, reads node_modules/typescript/package.json (a → typescript ecosystem fact ts.major)
- docker.rs:45-151 DOCKER_HOST/CONTEXT/CONFIG, context meta.json, socket paths for Docker/Podman/Desktop/OrbStack/Colima/Rancher (a → docker pack data + docker extension)
- docker.rs:219-235 Docker API /_ping (a → docker extension)
- internals.rs:12 `models\.tsv` (a → derive from packs' table files)

## forge-render
- plan.rs:134-200,295-310 Serena's .mcp.json entry, enabledMcpjsonServers, mcp__serena allow, pin, --local warning (a → generic pack-provided MCP server)
- changes.rs:102-103 .serena/* owned paths (a)
- hooks.rs:88,91,101 matchers mcp__serena__.* (a)
- rules.rs:335-339 " with types (ty)" / "(the project's TypeScript)" (a → types-engine adapter name)
- rules.rs:480-509 {docker-socket} placeholder + Docker runtimes error (a → value supplied by docker pack)
- precommit.rs:35-41,99-138,142-168,219-282,367-437,515 husky/lefthook/pre-commit detection, install commands, block layouts (a → hook-managers table in a pack; insertion via offers' YAML editing). .git/hooks, core.hooksPath = b.

## forge-cli
- mcp.rs:25-115 MCP proxy knows only serena; SERENA_HOME; index command; forge-serena-replay (a → generic MCP proxy over pack server data)
- mcp.rs:117-230,259-300 .serena/project.yml parsing, probe get_symbols_overview, serena_config.yml (a)
- mcp.rs:392-443 language servers python_ty/typescript/typescript_tsgo commands, init options, paths (a → `lsp:` entries in python/typescript packs)
- test_cmd.rs:357-378 pyproject⇒Python; .venv vs node_modules; uv sync vs bun install (a → ecosystem.yaml install command + env dir)
- project/apply.rs:222-310 Serena index/check; disables serena@marketplace plugin (a)
- project/apply.rs:530-560 biome.json linter.rules switch-off (a → biome adapter `switch_off`)
- project/mod.rs:383-392 rule id testcontainers/sandbox-docker + Linux note (a → rule data, note with OS condition)
- offers/mod.rs:284-292,360-364 match Ecosystem::Npm/Pypi, norm_py (a)
- offers/mod.rs:295-307,645-665 Compose services, Testcontainers modules, forge.yaml docker.compose (a)
- offers/named.rs:20-130 named op `pytest` (a → runners-style data like the JS runners, or pytest extension)
- offers/named.rs:141-148 node_modules/{name}/package.json version (a)

## forge-check
- tools.rs:13-17,64-78 VIRTUAL_ENV/bin (a → ecosystem env data)
- tools.rs:88-131 `uv run -q --frozen|--isolated` by python.pm (a → runner per pm value)
- tools.rs:141-182 node_modules/.bin, .venv/bin, bun.lock ⇒ bun run --bun, uv.lock, hoisting (a)
- tools.rs:200-228 fallback `uvx -q --from` (a → provision data)
- engine.rs:25,207-233 DEFAULT_PY 3.12, venv, site-packages (a)
- engine.rs:36-42,125-132,261-345 engine languages Python/TypeScript, ty, node_modules/typescript, node else bun (a)
- pydeps.rs:132-247 ty unresolved-import text, deps from pyproject/Pipfile/requirements, .dist-info top_level/RECORD (a; runs every typecheck)
- base_tree.rs:155-175,200 pyvenv.cfg, node_modules linked, .vite/.vitest/.cache skipped (a → env dirs, tool-caches role)
- base_tree.rs:233-347; checker.rs:1550-1562 PY_LEAKS script, .pth, __editable__ finder, PYTHONPATH (a → python extension)
- diagnostics.rs:21-35,119-147 ESLint stylish, "Would reformat:", Biome, Prettier, tsc (l,c) (a → adapter readers)
- diagnostics.rs:262-310,377-380 Vitest and pytest failure excerpts (a → test adapters' excerpt patterns)
- examples.rs:105-112; probe.rs:280-288 Language → extension (a → language table)
- examples.rs:193,379,403-441 example-project .gitignore, requires-python, TypeScript 5.9.3, tsconfig (a → example templates in packs)
- probe.rs:101-110,203,232-239 types-engine only for Python (a)
- probe.rs:578-588 (+ forge-packs adapter.rs:268-278) AuditExample::Tsconfig (a)
- probe.rs:649-654 message node_modules/.bin, .venv/bin (a)
- scope.rs:300-311 (dup forge-packs lint.rs:244-249) language → globs (a → one language table)
- astgrep.rs:30-38 extension → grammar (a; linked grammars themselves b)
- scope.rs:399-412 (dup lint.rs:168-178) prose globs (a → docs/prose role)
- builtins/lock.rs:158-190 changed-lines fallback only package.json, skips node_modules (a)
- builtins/machinery.rs:100 skip node_modules (a → role)
- builtins/machinery.rs:418-423; helpers util.rs:464 dependency_keys("package.json") (a minor)
- adapters.rs:157-174 npm version from package.json (a minor)

## forge-engine (types engine)
- python.rs:33-110 ty server, init options, languageId (a)
- python.rs:290-350,410 site-packages, typeshed, src/, -stubs (a)
- python.rs:519-523,677-735 typing.Any, ty_extensions, Python text scanning (a)
- typescript.rs:30-80 node_modules/typescript, native tsgo platform paths (a)
- typescript.rs:100-237 (+ rpc.rs Framing::TsServer) languageIds, tsserver protocol, tsc --lsp (a; Framing::Lsp is b)
- typescript.rs:715-735,785-820,884,1172,1195 extensions, .d.ts, tsconfig, node_modules (a)
- tsscan.rs (672 lines) TS declaration scanner (a → typescript extension; parsing allowed there)
- daemon.rs:247-261,293-360,449-451,510,549-555; lib.rs:50-58; config.rs:29-62 fixed python/typescript slots, PythonConfig/TypeScriptConfig (a → registry keyed by pack-declared languages)

## forge-hooks
- events.rs:567-573; rules.rs:284-288 py/pyi, ts/tsx extensions, Language → engine Lang (a)
- guard.rs:77-125,217-224,451-456; agents.rs:342-343 Serena tool handling, relative_path (a → MCP tool-kind data)
- behaviour.rs:110 (and capabilities digest.rs:141-144) relative_path (a minor)

## forge-packs
- model.rs:40 Language enum (a → language table; grammars stay engine)
- model.rs:49 Ecosystem {Pypi, Npm} (a → ecosystems declared in ecosystem.yaml)
- model.rs:189-199 ToolOff.tool ["biome"] (a → adapter-declared switch-offs)
- model.rs:1226-1250 forge.yaml `python:` untyped-packages, `docker.compose.not-dependencies` (a → pack-declared settings sections)
- adapter.rs:98-105,337-345,417-420 Environment::Python, PlaceDeps{npm,pypi}, pypi field (a → maps keyed by ecosystem id)
- ecosystem.rs:26-33 LOCK_READERS (a → parsers as extensions)
- ecosystem.rs:170-184 Form: PEP 508, requirements, npm ranges, Poetry/Pipenv (a → extensions; dispatcher generic)
- ecosystem.rs:60-63,318-375 compose:, testcontainers: schema sections (a)
- serena.rs (whole) serena.yaml schema (a → generic MCP-server schema)
- offer.rs:194,233,595 step action pytest (a)
- validate.rs:556-560 `where deprecated` refused for Python (a → language capability flag)
- cli.rs:35-70; validate.rs:509 grammar vocabulary Venv, requirements, editable (b weak)

## forge-detect
- compose.rs (whole) image reference grammar, Compose, Testcontainers (a → docker/compose extension)
- deps.rs:22-37,115-182,216-300 PEP 503/508, manifest readers, requirements syntax (a → ecosystem extensions)
- versions.rs:9-60 PEP 440, Poetry, npm ranges (a)
- locks.rs:19-230 lock parsers (a)
- facts.rs:31-32,53-54,128-140,195,251; place.rs:101-109 DepFacts{npm,pypi}, FACT_PYTHON_PM, FACT_JS_PM, @scope (a)
- roles.rs:888-910,970 module-path rules per language (a → language table)
- tools.rs:62-66 forge_(helper|ratchet) runtimes (dead code: delete)

## forge-helpers
- untyped.rs (whole) PEP 561, dist-info, ty.toml, ty --python, revealed-type regex (a → python extension)
- test_setup.rs:14-500 pytest half (a → runners-style data or pytest extension)
- util.rs:104-122 strip_script (legacy: delete)
- keys/doc.rs:18 .npmrc ⇒ format (a minor → file-name→format table)

## forge-guard
- parse.rs:898-934 shells and their -c (a → shell adapter grammar beside its stdin; list also misses fish, mksh)
- parse.rs:1085-1180 WRAPPERS and option tables (b weak; chronic/caffeinate and option tables are grammar-shaped data)
- parse.rs:884-897,935-950; rule.rs:331 cd/eval/find -exec/export (b)
- checks/package.rs:142 VIRTUAL_ENV= (a)
- checks/package.rs:50 file:/link: (a)
- checks/ephemeral.rs:324 "fetches the template from GitHub" (a minor)

## forge-tools, forge-capabilities, forge-launcher
- forge-tools env_file.rs:1-6,77 "Forge's uv" text (a minor)
- jev / Forge release / typesafe URL (b; typesafe URL is a hardcoded third-party endpoint)

## forge-extensions (c)
- lib.rs:67-68 pypi.org, registry.npmjs.org (→ supply-chain data)
- supply_chain/mod.rs:15-19 new_deps.py/.mjs (legacy: delete)
- terraform/tools.rs:62-99 lock hcl, registry and GitHub layouts, HCL plugin block (→ tflint data)
- docs/mentions.rs:13,17,19-22,97-99 test/doc path regexes, stop words, extension lists (→ roles, docs data, language table)
- python/library/public_api.rs:46; django/drf/permissions.rs:28 test path patterns (→ roles)
- python/library/public_api.rs:40-44 DeprecationWarning categories (weak)
- python/import_linter/contracts.rs:231 config places (→ adapter config.places)
- typescript/library/public_api.rs:28 extensions (→ language table)
- support/env.rs:27 env template regex (→ env-templates role)
- kubernetes/manifests.rs:27-30; helm/lint.rs:24 templates/, Chart.yaml (→ helm roles)
- typescript/prisma/drops.rs:94 /migration.sql (→ prisma-migrations role)

## Biggest clusters
1. The types engine (~3,000+ lines: forge-engine python/typescript/tsscan, checker engine.rs, untyped.rs, pydeps.rs, mcp.rs language servers).
2. Serena (core, packs, render, cli, hooks).
3. Ecosystem parsing in forge-detect, plus the Language/Ecosystem enums spread over ~15 files, with the extension lists duplicated four times.
4. Python/JS environments in the checker (tools.rs, base_tree.rs, test_cmd.rs).
5. Tool output formats in diagnostics.rs.
6. Hook managers (precommit.rs) and Docker socket discovery (docker.rs).
