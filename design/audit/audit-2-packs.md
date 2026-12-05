# Audit 2: the pack content model (what pack authors write)

Repository: /Users/maximedepachtere/project/claude-forge, `main` at 3525c260. Read-only audit.
Counts are from `find`/YAML parsing over `packs/` (1420 files, 1414 YAML; 52 root packs, 230 `pack.yaml` in total; tree depth: 52 roots, 161 depth-2, 17 depth-3).

---

## 1. Inventory of file kinds

### 1.1 Table

| # | Kind (path pattern) | Files | Packs using it | Schema | Loader (Rust) | Purpose |
|---|---|---|---|---|---|---|
| 1 | `<pack>/pack.yaml` | 230 | 230 | `schemas/pack.schema.json` (generated from `model::Pack`) | `forge-packs/src/loader.rs:395` (`walk`) + `validate::validate_pack`; build-time pass in `forge-packs/build.rs:828` (extensions, offer_code, settings) | id, description, level, detect, context, requires, tool_off, extensions, offer_code, settings |
| 2 | `<pack>/rules/<name>.yaml` | 817 | 162 pack dirs (20 root packs) | `rule.schema.json` (87 KB) | `loader.rs:117` (`load_rule_file`) + `validate::validate_rule` + `lint::lint_rule` | one rule, 12 target kinds |
| 3 | `<pack>/capabilities/<name>.yaml` | 146 | 62 dirs (31 root packs) | `capability.schema.json` | `loader.rs:204` | on-demand/injected agent procedures |
| 4 | `<pack>/adapters/<tool>.yaml` | 96 | 49 dirs | `adapter.schema.json` (132 KB, the largest) | build-time partial parse `build.rs:91` (`adapters`, panics) + runtime `adapter.rs:1288` (schema) and `adapter.rs:1363` (`pack_adapter_files`). **Not** loaded by `loader.rs::walk` | tool runner / guard command grammar / provisioning / LSP / MCP / types engine |
| 5 | `<pack>/roles/<name>.yaml` | 64 | 12 dirs | `role.schema.json` | `loader.rs:280` (`load_role_file`), walked separately by `pack_roles` `loader.rs:301` | file roles (`@python-tests`) |
| 6 | `<pack>/offers/<name>.yaml` (+ non-YAML templates beside them) | 15 YAML + 2 templates (`typescript/offers/no-network.{ts,cjs}`) | 6 dirs | `offer.schema.json` | `loader.rs:234` | setup proposals for `forge apply` |
| 7 | `<pack>/languages/<name>.yaml` | 4 (`python`, `typescript`, `tsx`, `yaml`) | 3 (python, typescript, code) | `language.schema.json` | runtime `loader.rs:575` (validates, **discards** result) + build-time index `build.rs:363` (what rules actually read) | file globs, grammar, modules, types engine |
| 8 | `<pack>/builtins/<name>.yaml` | 24 files, 15 distinct names | 12 dirs | **none** (only "is a map", `builtin_data.rs:47`) | `forge-packs/src/builtin_data.rs:20-60` (merged by top-level key across packs); listed at build time `build.rs:434` | data tables read by Rust builtins/extensions |
| 9 | `<pack>/ecosystem.yaml` | 15 | python, typescript, sql, release + 11 sub-packs | **none** (serde `deny_unknown_fields`, `ecosystem.rs:58`) | `forge-packs/src/ecosystem.rs:24` (read before packs, separately); build-time `build.rs:634` (`code:` section) | ecosystems, facts, signals, dependency sources, locks, launchers, workspaces, libraries |
| 10 | `<pack>/init/*` (any format) | 3 (`python/init/ruff.toml`, `typescript/init/{tsconfig,biome}.json`) | 2 | none | `loader.rs:534` sets `pack.init_dir`; read by `forge-cli/src/project/apply.rs:738-814` | `forge init` templates |
| 11 | `python/import-names.yaml` | 1 | 1 | none | `forge-ecosystems/src/python/modules.rs:11` (ad hoc, language-specific) | PyPI distribution → import name |
| 12 | `<pack>/test-blocks.yaml` | 2 (`typescript/`, `python/pytest/`) | 2 | none (raw multi-document ast-grep rules; not parseable as a single YAML doc) | `forge-check/src/builtins/tests.rs:23-25` via `forge-packs/src/lib.rs:145` (data file by name) | what a "test block" is for `forge_test_edits` |
| 13 | `ai-models/models.tsv` | 1 | 1 | none (TSV, column contract in a test: `forge-packs/tests/models_tsv.rs:33`) | load-time: `loader.rs:158` `render_tables` → `forge-packs/src/table.rs` (grep targets with `table:`); **test-time bless** rewrites ast-grep rules after `# models.tsv:` comments (`tests/models_tsv.rs:90-143`) | model-id data rendered into rules |
| 14 | `context.md` | 0 | – | – | `loader.rs:512-524` refuses it | legacy kind kept only as an error |

Also embedded in `pack.yaml` (sub-kinds with their own semantics): `extensions:` (20 declarations in 17 packs), `offer_code:` (3 packs), `settings:` (2 packs: python, docker/compose), `tool_off:` (1 pack: typescript/nestjs), `level: user` (1 pack: safety; the other 229 are `project`).

### 1.2 Kinds with no schema / ad hoc parsing

- **No JSON schema**: `builtins/*.yaml` (24), `ecosystem.yaml` (15; typed by serde only, so no editor support and no `schemas/` file), `init/*` (3), `import-names.yaml` (1), `test-blocks.yaml` (2), `models.tsv` (1), offer templates (2). 48 files, 9 % of non-rule content.
- **Parsed ad hoc / by name** rather than by the pack loader: `import-names.yaml` (hard-coded file name in a Python-specific Rust module), `test-blocks.yaml` (hard-coded file name in forge-check), `models.tsv` (two mechanisms: load-time table rendering for grep, test-time text rewriting for ast-grep).
- **Parsed twice, differently**: adapters (build.rs reads selected keys with `panic!`s, `build.rs:91-186`; runtime validates the schema), languages (`loader.rs:575` validates and drops; `build.rs:363` indexes), pack.yaml (`build.rs` reads `extensions`/`offer_code`/`settings` untyped; loader types it).
- **Two different "reserved directory" lists**: `loader.rs:19-28` RESERVED = 8 dirs (rules, init, capabilities, roles, adapters, languages, offers, builtins); `build.rs:439-448` data_files excludes only 6 (no `offers`, no `builtins`), so offer templates and builtins are "data files" while also being reserved dirs. Adding a kind means editing both lists plus `lib.rs`/`schema.rs`.

### 1.3 Kinds used by only 1-3 packs

`languages/` (3), `init/` (2), `test-blocks.yaml` (2), `import-names.yaml` (1), `models.tsv` (1), `settings:` (2), `offer_code:` (3), `tool_off:` (1), `level: user` (1), `detect.library_any` (2), `detect.always` (3). Rule-level fields: `history` (1), `notes` (1), `after_edit` (1), `deprecated` (2). Rule targets: `related` (2), `sandbox` (5 targets / 3 rules), `immutable` (6), `forbidden` (7). Adapter fields used once: `plugin`, `fallback`, `path_names`, `session_path`, `node`, `present`, `engine`, `mcp`; twice: `pick`, `types_engine`, `switch_off`, `label`.

### 1.4 Usage statistics

- `pack.yaml` keys: id 230, description 230, level 230, detect 229, context 110 (260 items, 30 with `when`, 5 with `id`), extensions 17, offer_code 3, settings 2, tool_off 1.
- `detect` keys: deps_any 144, files_any 73, content_any 48, facts_any 9, sources_any 4, always 3, library_any 2.
- Rules (817): examples 767, when 65, review 23. `scope.language`: any 294, typescript 284, python 172, tsx 16, yaml 15. 815 of 817 rules use one target kind.
- Rule targets (1148): ast-grep 440, tool 285 (in 49 rules: ruff 131, biome 64, oxlint 39, eslint 32, ty 14, tsc 5), check 121, grep 86, guard 76, permission 75, keys 34, pair 11, forbidden 7, immutable 6, sandbox 5, related 2.
- Adapters (96) by sections present: 31 have only `commands` (pure guard grammar: sed, grep, git, aws, gcloud, conda …), 57 have `ranges` (real tool runners), 28 `provision`, 3 `lsp`, 2 `types_engine`, 1 `mcp`.
- Content is concentrated: typescript 658 files (452 rules, 88 sub-packs), python 344 (226 rules, 55 sub-packs). 32 of 52 root packs have **zero rules** (go, java, rust, php, dart, swift, kotlin, elixir, dotnet … : no language file exists for them) (only capabilities/context); `rust` is a single `pack.yaml` with detect only.

---

## 2. Structural inconsistencies

### 2.1 One tree, three unrelated axes

The pack tree is documented as "language first, then package, then sub-package" (`docs/src/content/docs/contributing/writing-packs.mdx`), but root packs mix three axes:

- **Language/platform**: python, typescript, go, java, kotlin, rust, dart, swift, php, elixir, dotnet, godot.
- **Technology/service, cross-language**: docker, kubernetes, terraform, sql, graphql, openapi, mcp, ai-models, supabase, neon, mongodb, firebase, netlify, azure, grafana, prometheus, datadog, k6, dbt …
- **Concern/policy**: code, safety, secrets, supply-chain, release, toolchain, docs, git, pre-commit.

Consequences with paths:
- Same technology in three places: `packs/mcp` (root, 1 capability, detects pypi+npm+composer+Cargo+Swift+Gradle), `packs/python/mcp`, `packs/typescript/mcp`. Same for `openapi` (`packs/openapi`, `packs/typescript/openapi`, `packs/go/go-swagger`), GraphQL (`packs/graphql/apollo-*`, `packs/typescript/apollo`, `packs/typescript/graphql-yoga`, `packs/go/gqlgen`, `packs/swift/apollo-ios`), Anthropic/LangChain/Redis/Temporal/OpenTelemetry (python/X and typescript/X each; 12 pack names appear twice or more: anthropic, asyncio, langchain, library, mcp ×3, openapi, opentelemetry, react ×3, redis, sqlalchemy, stripe, temporal).
- Migrations: `packs/sql/atlas` (root sql), `packs/python/sqlalchemy/alembic`, `packs/typescript/drizzle`, `packs/typescript/prisma`, Django in `python/django/rules/makemigrations.yaml` — five places, five shapes; `applied-migrations.yaml`, `migration-present.yaml`, `migration-lint.yaml` each exist 4-5 times.
- Cloud CLIs: `az` adapter in `packs/azure/adapters/az.yaml`; `aws`, `gcloud`, `doctl`, `flyctl`, `railway`, `redis-cli` in `packs/safety/adapters/`; `cdk` in `packs/typescript/aws-cdk/`; `psql`/`mysql` in `packs/sql/adapters/`.

### 2.2 Nesting means three different things

1. language → library: `python/django`, `typescript/react`.
2. library → its sub-feature: `python/django/drf`, `python/sqlalchemy/alembic`, `python/pydantic/settings`.
3. **intersection of two libraries**, arbitrarily parented: `typescript/nextjs/react` (detects react>=19 under nextjs), `typescript/astro/react`, `python/flask/sqlalchemy`, `typescript/cloudflare-workers/stripe`, `python/pytest/asyncio`, `python/sqlalchemy/asyncio`. `typescript/react` exists too, so React rules live in three pack ids. An intersection is a condition (`packs: [nextjs, react]`), not a parent/child relation; nesting forces a choice of "owner" and duplicates the child under each parent.

### 2.3 Same idea, different layout

- Package managers: `python/uv` is a sub-pack (ecosystem.yaml, builtins/lock.yaml, offers, rules) but **uv's adapter is in `python/adapters/uv.yaml`**, while `python/poetry/adapters/poetry.yaml`, `python/pdm/adapters/pdm.yaml`, `python/pip/adapters/pip.yaml` are in their sub-packs; `conda`, `hatch`, `pixi`, `rye`, `pipx` have adapters in `python/adapters/` and no sub-pack. Same in TypeScript: `typescript/{npm,pnpm,yarn,bun}` sub-packs, `deno` adapter in `typescript/adapters/`.
- Linters: `ruff`, `ty` in `python/adapters/`; `biome`, `tsc` in `typescript/adapters/`; but `eslint`, `oxlint`, `prettier`, `knip` each have a sub-pack (`typescript/eslint/adapters/eslint.yaml`). Docker's own adapter is in `docker/compose/adapters/docker.yaml`, not `docker/adapters/`.
- Lock-file knowledge for one manager is written three times: `python/uv/ecosystem.yaml` `locks: [{lock: uv.lock, reader: toml-packages}]`, the same file's `launchers: [{lock: [uv.lock]}]`, and `python/uv/builtins/lock.yaml` `uv: {files: [uv.lock], default: uv.lock, manifest: pyproject.toml, command: uv lock}` (same for npm, pnpm, yarn, bun: 5 `builtins/lock.yaml`).
- "Python" as a platform is split over `python/pack.yaml` (detect), `python/ecosystem.yaml` (pypi, `environment.label: Python`, facts), `python/languages/python.yaml` (files, grammar, `ecosystem: pypi`, `types.engine: python`), `python/import-names.yaml`, `python/builtins/comments.yaml` (`python: {files: ["*.py","*.pyi"]}` — the glob list repeated from the language file) and `python/init/`.
- Data-like content in four forms: `builtins/*.yaml` (keyed map merged across packs), `ecosystem.yaml`, root-level named files (`import-names.yaml`, `test-blocks.yaml`), and a TSV (`models.tsv`).

### 2.4 Naming conventions

- Builtin data names: snake_case `hook_managers`, `compose_services`, `sandbox_values`, `new_deps`, `docs_mentions` vs kebab-case `config-formats`; keys inside are tool names, globs (`'*.json'`, `.npmrc`) or concepts (`common`, `kinds`, `excluded_roles`).
- Extension names snake_case (`env_example_py`, `public_api_ts`, `squawk_alembic`) while rule ids, roles, ecosystem code names (`toml-packages`, `python-paths`, enforced lower-kebab in `build.rs:667`) and adapter ops (`format-check`) are kebab-case.
- Identity is declared four ways and always redundant with the path: `id` (pack, rule, capability, offer: must equal path, `loader.rs:408,462,482,503`), `name` (role, language: must equal file stem, `loader.rs:289,594`), `tool` (adapter: must equal file stem, `build.rs:113`). ~1 300 redundant fields. Offers also have a `name` that is **not** an identity but a display group (`name: Docker`), and roles' `name` is global while rule ids are path-scoped (`loader.rs:357-371`).
- Rule file names reused across packs: 31 names appear in ≥3 packs (143 files), e.g. `biome.yaml` ×9, `banned-api.yaml` ×9, `ruff.yaml` ×7, `no-test-edits.yaml` ×6, `no-new-skip.yaml` ×6, `no-query-in-loop.yaml` ×6.

### 2.5 Duplicated content between packs

- Per-test-runner copies of one policy: `no-test-edits` in `python/pytest`, `typescript/{vitest,jest,bun,playwright,node-test}` — same `forge_test_edits` check, same `review:` text, differing only in `scope.files` and examples. Likewise `no-new-skip`, `no-snapshot-update`, `no-mock-increase`, `no-pass-with-no-tests`, `no-fewer-expects`, `no-conditional-expect`, `no-tautological-expect` (4-6 copies each). The roles system (`@ts-tests`, `@python-tests`, umbrella roles through `part_of`) could already scope a single rule.
- `deprecation-shim.yaml` in `python/library/rules/` and `typescript/library/rules/`.
- Tool-target rules repeat the same `snippet` once per code: `python/django/rules/ruff.yaml` has 5 targets with the identical snippet `extend-select = ["DJ001","DJ003","DJ006","DJ007","DJ013"]`, 2 with `["S608","S610","S611"]`. 285 tool targets carry 285 snippets.
- Context is mostly unique (1 duplicated text), and `id` dedup exists but is used by 5 of 260 items.

### 2.6 Same meaning, different field names (condition grammars)

Five condition languages coexist for "does this apply here":

| Where | Field | Keys |
|---|---|---|
| pack activation | `detect` | `files_any`, `deps_any`, `facts_any`, `content_any`, `sources_any`, `library_any`, `yaml_keys`, `always` |
| context item, capability | `when` (`ContextWhen`) | `deps`, `files`, `facts`, `packs` |
| rule | `when` (`When`) | `deps`, `facts`, `note` |
| offer | `when` (`OfferWhen`) | `rules`, `packs`, `facts`, `exists`, `exists_any`, `absent`, `roles`, `lacks`, `pins`, `services`, `after` |
| ecosystem signal | `signals.<fact>[].any` | `{file, toml, is}`, `in`, `rank` |

`files_any` / `files` / `exists_any` / `{file:}` all mean "a file exists"; `deps_any` / `deps` the same dependency spec; `facts_any` / `facts`. Rule `when` cannot say `files` or `packs`; context `when` cannot say `rules`; the target-level `when_changed` (62 uses) is a sixth thing.

### 2.7 Overloaded names

- `examples`: rule fixtures (`match`/`no_match` as strings, commands, or `{head, files}` repos) vs capability prompts (`selected`/`not_selected`) vs language `example` (an extension, `py`).
- `needs`: capability `{tools: [...]}` vs target `[{ecosystem, name}]` (stub packages).
- `config`: role (16, how a tool's config moves it), adapter (8, config places), target (6), builtins key (2).
- `run`: check target command line vs adapter `lsp.run` vs ecosystem `launchers[].run`.
- `tool`: adapter identity, a rule target kind (`target: tool`), and a field of that target (`tool: ruff`).
- `name`: offer display group vs role/language identity vs extension name.
- **Adapter** is six concepts in one file: version-ranged operations (`ranges`, 57), guard command grammar (`commands`, 31 files have nothing else), provisioning (`provision`, `pinned`, `fallback`, `packages`), project config audit (`config`, `forge_config`, `audit`, `switch_off`), output readers (`findings`, `diagnostics`), and long-running servers (`lsp`, `mcp`, `types_engine`, `environment`). 33 top-level keys, 132 KB schema.
- **Rule** is five concepts: code checks (ast-grep, grep, tool, keys, check), file-change policy (pair, immutable, forbidden, related), Claude Code permissions (`permission`, 75 targets; essentially `settings.json` lines), command guard (`guard`, 76), sandbox settings (`sandbox`), plus behaviour monitoring via rule-level `history`/`notes`/`after_edit`. `scope.language` is required on all of them, so 294 rules write `language: any` (including every permission/guard rule, where language is meaningless).

### 2.8 Ignored or weakly-checked fields

- Typed kinds are strict: schemas have `additionalProperties: false`, and `deny_unknown_fields` appears 51× in `model.rs`, 23× in `adapter.rs`, 16× in `offer.rs`, 20× in `ecosystem.rs`; `parse_file` (`loader.rs:94-114`) errors when the schema allows something serde does not.
- Unchecked: any key in `builtins/*.yaml` that no extension reads (the shape is checked only when the consuming Rust code deserialises it, at run time); `test-blocks.yaml` content; `init/` templates; offer templates.
- `languages/*.yaml` is validated at load and its value discarded (`loader.rs:592-599`): what rules read is the build-time index, so a local edit cannot matter and local packs are refused (`loader.rs:579`).
- 13 pack roles are never named by any rule/offer/adapter/extension and exist only to feed umbrella roles via `part_of` (e.g. `python/roles/python-packaging-files.yaml`, `typescript/roles/js-tool-caches.yaml`): two composition mechanisms (`default: ["@x"]` inclusion and `part_of` contribution) for one concept.
- Extension ↔ rule binding is inferred by searching the rule's text for `forge_<name>` (`build.rs:462-470, 584-602`): a shell-string DSL inside YAML, checked by substring.

---

## 3. Boundary problems (engine vs pack content)

### 3.1 The core engine is mostly clean

Scanning string literals in non-test Rust (code before `#[cfg(test)]`, excluding `tests/` and `tests.rs`) for python, ruff, eslint, uv, poetry, biome, typescript, pytest, django, mypy, ty, npm, pnpm, pyproject, package.json, tsconfig, docker, terraform, prettier: outside `forge-extensions` and `forge-ecosystems` there are only a handful of hits:

- `crates/forge-packs/src/language.rs:20` `GRAMMARS = ["python","typescript","tsx","yaml"]`: the languages a pack may declare are capped by linked ast-grep grammars; `forge-check/src/astgrep.rs:22-23,71` and `checker.rs:2340` map these names. This is why go/rust/java/… packs have no rules (only 4 language files exist; 294 rules are `language: any`).
- `crates/forge-packs/src/model.rs:129-157` `GuardCheck::{EphemeralExec, PackageAdd, PackageManager, PreTurnChanges}`: package-manager semantics ("Python or JavaScript", per the doc comment at :147) are engine vocabulary; `validate.rs:367` names the `python.pm` fact in an engine error message.
- `model.rs:114-117` `Stage {format, lint, codegen, typecheck, migration, test}`: a fixed pipeline vocabulary (`migration`, `codegen` are domain stages).
- `forge-packs/build.rs:775` and the `forge_*` machinery names (`machinery.rs`): fine, engine-owned.
- `forge-helpers/src/keys/tests.rs`: ruff/biome/pnpm/pytest literals, but test-only.

### 3.2 The real coupling: pack-addressed Rust code (≈13 900 lines)

Packs are not pure data. Four mechanisms bind pack files to Rust functions by name, each declared differently:

| Mechanism | Declared in | Bound by | Rust code |
|---|---|---|---|
| `extensions:` (20 in 17 packs) | `pack.yaml` | `build.rs:495-615` → `for_each_extension!`, module path = pack path (`python/sqlalchemy/alembic` → `python::sqlalchemy::alembic`) | `crates/forge-extensions/src/<pack path>/` (9 315 lines: e.g. `python/pytest/config.rs` 919, `supply_chain/new_deps.rs` 779, `typescript/runners.rs` 740, `python/condor.rs` 666) |
| `offer_code:` (3 packs) | `pack.yaml` | `build.rs:713-769` | `forge-extensions/src/offer.rs` + pack modules |
| `ecosystems.<id>.code.{forms,locks,prepare,types,modules,names}` (python, typescript) | `ecosystem.yaml` | `build.rs:619-706` (six macros) | `crates/forge-ecosystems/src/{python,typescript}/` (4 570 lines incl. `typescript/types.rs` 1 210, `python/types.rs` 823) |
| sandbox value `code: docker-socket` | `docker/builtins/sandbox_values.yaml` | **hand-written table** `forge-ecosystems/src/lib.rs:210` `VALUES = [("docker-socket", docker::docker_socket)]` | `forge-ecosystems/src/docker.rs` (418 lines) |

Plus language `types.engine: python` and adapter `types_engine` select code by name, and `test-blocks.yaml` / `import-names.yaml` are read by file name from Rust (`forge-check/src/builtins/tests.rs:23`, `forge-ecosystems/src/python/modules.rs:11`).

So the Rust crate tree mirrors the pack tree: moving or renaming a pack directory breaks compilation; a pack author without Rust cannot add any of these, and local packs are refused them (`docs/.../writing-packs.mdx`: local packs cannot declare `languages/`, `extensions`, `offer_code`, adapter `provision`/`types_engine`/`lsp`/`mcp`). This is a deliberate design (build-checked registry), but it means "the pack format" is really two formats: data any pack can use, and a privileged built-in subset backed by Rust.

### 3.3 Domain branching inside generic packs' code

Extensions of concern-level (cross-language) packs hard-code languages, contrary to "Forge is the engine":

- `forge-extensions/src/docs/mentions.rs:98-104`: `if language::matches("python") … else if matches("typescript") … else continue` — the docs pack only works for two languages, decided in Rust.
- `forge-extensions/src/supply_chain/new_deps.rs:91` `PROTOCOLS = [("pypi", pypi), ("npm", npm)]`, :302/:438 `pyproject.toml`, :548 `package.json`, :563 `npm:` specifiers: registry protocols and manifest names in Rust, though `ecosystem.yaml` already declares manifests.
- `forge-ecosystems/src/python/untyped.rs:246` default roots `[".", "src", "python", "tests"]`; `python/environment.rs:105` `bin/python` (ecosystem.yaml already declares `environment.bin`/`runtime.exe`).
- `forge-extensions/src/python/condor.rs:160,434` read `pyproject.toml` directly.

### 3.4 Content that lives only because Rust needs it

`import-names.yaml`, `test-blocks.yaml` and `builtins/*.yaml` exist as data **for** specific Rust functions; their schemas live implicitly in those functions' serde types. `builtin_data.rs` merges by "one key per pack: the pack that owns the tool" — a convention, not a checked ownership (only "no key twice", `tests/builtin_data.rs:7`).

---

## 4. Validation: how and when errors are caught

| Content | Build (`cargo build`) | Load (runtime, cached by `FORGE_PACKS_BUILD_ID`) | Tests (`cargo test --workspace`, run in CI `.github/workflows/ci.yml:64`) |
|---|---|---|---|
| pack.yaml | partial untyped read of `extensions`/`offer_code`/`settings` (panics) | strict YAML → JSON schema → serde → `validate_pack` → `lint_pack`; id = path; level = parent's; detect regexes compile; ecosystem ids declared | `tests/loading.rs`, `tests/lints.rs` |
| rules | extension ↔ rule `forge_<name>` cross-check | schema + serde + `validate_rule` (target-kind checks) + facts vocab + ecosystems declared + `render_tables` + lints | every example run through its enforcer (forge-check, forge-guard, forge-extensions, forge-engine); `spec_tables.rs` regenerates spec/13 |
| capabilities | – | schema + `validate_capability` + lints | `tests/capabilities.rs`; real-engine examples only in `upstream.yml` |
| adapters | key subset parsed with panics; one-pack-per-tool; file named after tool | schema at `adapter.rs:1288` when adapters load | `tests/adapters.rs:33, 384, 470` validate every built-in adapter |
| roles | names collected for extension checks | schema + name = stem + global uniqueness + defaults resolve (`loader.rs:357-393`) | `tests/roles.rs` |
| offers | `offer_code` names | schema + `offer::validate` | `tests/offers.rs` |
| languages | indexed (`build.rs:363`) | schema + `check()`, result discarded | `tests/loading.rs:865` |
| ecosystem.yaml | `code:` section only | serde `deny_unknown_fields`, rank collisions | `tests/loading.rs:903` |
| builtins | names listed; extension `data:` must exist | "is a map" only | `tests/builtin_data.rs` (parses, no duplicate key) |
| test-blocks, import-names, models.tsv, init | – | – / used when called | `models_tsv.rs` (TSV contract, rendering in sync); others: only indirectly via example tests |

Assessment:
- For typed kinds the pipeline is strong (schema generated from the Rust model, committed schema kept in sync by `tests/schemas.rs:11`, plus semantic validation and content lints). A broken built-in pack still **compiles**; it is caught by `cargo test` in CI, not at build. A user's local pack is caught at load (and by `claude-forge packs lint --repo .`).
- Validation logic is spread over four layers (build.rs panics, JSON schema, `validate.rs` 745 lines, `lint.rs` 718 lines) plus per-kind checks in `adapter.rs`, `offer.rs`, `roles.rs`, `language.rs`, `ecosystem.rs`. Rules on one kind can live in two layers (e.g. extensions: build.rs for names, loader for calls).
- Untyped content (builtins, test-blocks, import-names, init, offer templates) is caught only if a test happens to exercise it; a bad key in a builtin data file surfaces at run time as a `ForgeFailure` note (e.g. `forge-extensions/src/docker/dockerfiles.rs:101-104`).

---

## 5. Proposed simplified pack format

Goals: one layout, one condition grammar, identity from the path, one schema per kind (every kind has one), the Rust boundary declared in one place, and no nesting for intersections. No backward compatibility.

### 5.1 Canonical layout

```
packs/<pack>/                     # flat namespace for technologies: python, django, react, nextjs, uv, ruff …
  pack.yaml                       # manifest (schema: pack)
  rules/<name>.yaml               # code & change checks only (schema: rule)
  policies/<name>.yaml            # permission, guard, sandbox (schema: policy)   [split out of rules]
  capabilities/<name>.yaml        # (schema: capability)
  roles/<name>.yaml               # (schema: role)
  tools/<tool>.yaml               # renamed adapters: runner + config + audit + readers (schema: tool)
  commands/<cmd>.yaml             # guard command grammars split from adapters (schema: command)
  offers/<name>/offer.yaml        # + its templates beside it (schema: offer)
  templates/                      # renamed init/
  ecosystem.yaml                  # ecosystems, facts, signals, languages, locks, import names (schema: ecosystem)
  data/<name>.yaml                # renamed builtins/, each name with a schema declared by its consumer (schema: data/<name>)
```

Rules:
- **No `id`/`name`/`tool` fields**: identity = path (rule id `<pack>/<file>`, tool = file stem). Removes ~1 300 redundant lines and four "must equal" checks.
- **Every kind has a committed schema**, including `ecosystem` and each `data/<name>` (generated from the consuming Rust type, as now for the others). `test-blocks.yaml` becomes `data/test-blocks.yaml` with a schema (one document, a list of blocks); `import-names.yaml` becomes an `import_names:` section of `python/ecosystem.yaml`; `languages/*.yaml` become a `languages:` section of `ecosystem.yaml` (only 4 exist, all in packs that already have one); `models.tsv` becomes `data/models.yaml` with one rendering mechanism (load-time) instead of two.
- One reserved-directory list, in one place (`loader.rs`), used by `build.rs` too.

### 5.2 One condition grammar

A single `Condition` type used by `pack.yaml` `when` (replacing `detect`), context items, rules, capabilities, offers and ecosystem signals:

```yaml
when:
  any:                       # or all:
    - files: [manage.py, "*/manage.py"]
    - deps: [{ecosystem: pypi, name: django, version: ">=4"}]
    - facts: {python.pm: [uv, poetry]}
    - packs: [nextjs]        # intersections are conditions, not parents
    - content: {files: [Cargo.toml], pattern: "..."}
    - roles / rules / absent / library … (all usable everywhere; validation forbids only what a context cannot evaluate)
```

This removes `files_any`/`files`/`exists_any`, `deps_any`/`deps`, `facts_any`/`facts` and the five structs (`PackDetect`, `ContextWhen`, `When`, `OfferWhen`, signal `any`).

### 5.3 Modelling library-level content (python/django etc.)

- Packs are a **flat namespace of technologies** with explicit dependencies: `packs/django/pack.yaml` has `requires: [python]` and `when: {deps: [{ecosystem: pypi, name: django}]}`. Language is a dependency, not a directory. Cross-language technologies (mcp, openapi, graphql, temporal, langchain, anthropic, opentelemetry, redis, stripe) become **one pack** whose rules carry `scope.language` (or `when: {packs: [python]}`) instead of `python/X` + `typescript/X` + root `X`.
- **Sub-features** that are their own dependency stay separate packs (`drf`, `alembic`, `pydantic-settings`), with `requires: [django]` etc.
- **Intersections** (`nextjs/react`, `astro/react`, `flask/sqlalchemy`, `cloudflare-workers/stripe`, `pytest/asyncio`, `sqlalchemy/asyncio`) become rules inside the more specific pack gated by `when: {packs: [react]}` (or a small pack with `requires: [nextjs, react]`), never a copy under each parent.
- **Concern packs** (code, safety, secrets, supply-chain, release, docs, git, toolchain) remain, and own the cross-runner policies once: `no-test-edits`, `no-new-skip`, `no-snapshot-update`, … as one rule each scoped by umbrella roles (`@tests`, fed by each runner's role through `part_of`), with per-runner examples. Package managers and linters become ordinary technology packs (`uv`, `poetry`, `ruff`, `biome`, `eslint`) each owning its `tools/`, `ecosystem.yaml` signals and lock data in one file.
- Pack ids can stay path-derived; a flat tree makes them stable names that the Rust code registry can key on without mirroring directories.

### 5.4 The Rust boundary, declared once

Replace `extensions:`, `offer_code:`, `ecosystems.*.code` and the hand-written sandbox `VALUES` table with one `code:` list in `pack.yaml`:

```yaml
code:
  - {kind: check, name: condor, data: [condor], roles: [...], tools: [condor, ruff]}
  - {kind: lock-reader, name: toml-packages}
  - {kind: offer-action, name: test-runners}
  - {kind: sandbox-value, name: docker-socket}
```

with one generated registry, keyed by `(kind, name)` and the pack id rather than the directory path. Rules reference checks structurally (`target: check, code: condor`) instead of the build scanning shell strings for `forge_<name>`. Move the language/registry branches out of generic extensions (`docs/mentions.rs`, `supply_chain/new_deps.rs`) into ecosystem data (identifier syntax per language, registry protocol per ecosystem).

### 5.5 Smaller schema fixes

- `scope.language` optional (default `any`); policies have no scope language at all.
- Tool targets: `expects: [DJ001, DJ003, …]` with one `snippet`.
- `examples` → `cases` for rules and `prompts` for capabilities; capability `needs` → `tools`.
- Rename adapter sections into groups: `run` (ranges/ops), `config` (config, forge_config, audit, switch_off), `read` (findings, diagnostics), `provision`, `serve` (lsp, mcp, types_engine, environment).
- Naming: kebab-case everywhere (data names, code names).

### 5.6 Migration impact (rough)

| Change | Files touched | Nature |
|---|---|---|
| Drop `id`/`name`/`tool` | 230 pack.yaml + 817 rules + 146 caps + 15 offers + 64 roles + 4 languages + 96 adapters ≈ 1 370 | scripted (delete one line) |
| `detect`/`when` → one `Condition` | 229 pack.yaml + 65 rules + 30 context items + 8 caps + 9 offers | scripted key renames; Rust: `PackDetect`, `ContextWhen`, `When`, `OfferWhen` merged (forge-packs model, forge-detect `when.rs`/`activate.rs`) |
| `adapters/` → `tools/` + `commands/` | 96 files moved; 31 pure-`commands` files to `commands/`; ~10 with both split | scripted move; schema split |
| permission/guard/sandbox rules → `policies/` | 92 rule files (14 permission + 75 guard + 3 sandbox) | scripted move by target kind |
| builtins → `data/` with schemas | 24 files, 15 schemas (one per data name) | rename + one schema per consumer type |
| Fold lock data into ecosystem.yaml | 5 `builtins/lock.yaml` | manual |
| languages, import-names → ecosystem.yaml | 4 + 1 files | manual |
| test-blocks, models.tsv → `data/` | 3 files | manual; drop the bless-rewrite path in `tests/models_tsv.rs` |
| Flatten the tree (language dirs → `requires`) | ~178 sub-pack dirs re-rooted (python 55, typescript 88, others ~35); rule ids change accordingly; spec/13 regenerated | scripted `git mv` + id rewrite; forge-extensions/forge-ecosystems module paths re-keyed (≈30 modules) |
| De-nest intersections | ~6 packs (nextjs/react, astro/react, flask/sqlalchemy, cloudflare-workers/stripe, pytest/asyncio, sqlalchemy/asyncio) ≈ 15 files | manual |
| Merge per-runner duplicate policies | 143 files across 31 rule names → roughly 35-50 | manual, examples kept per runner |
| Merge cross-language duplicates (mcp, openapi, anthropic, langchain, redis, temporal, opentelemetry, stripe) | ~25 pack.yaml + their rules (~60 files) | manual |
| One `code:` declaration | 17 pack.yaml + 2 ecosystem.yaml + `build.rs` (extensions/offer_code/ecosystem_code collapse into one generator) + `forge-ecosystems/src/lib.rs:210` | Rust change (owner must approve per "say before changing the engine") |

The first five rows are mechanical and alone remove four of the five condition grammars, ~1 300 redundant lines and every schema-less YAML kind. Flattening and de-duplication are the larger content work. Everything except the `code:` unification and the condition-type merge stays within pack files plus loader/schema code in `forge-packs`.
