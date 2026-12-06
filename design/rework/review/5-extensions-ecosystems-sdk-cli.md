# Review 5: forge-extensions, forge-ecosystems, forge-sdk, forge-cli

Read-only review. Every file in scope was read in full. Line numbers refer to the tree on `forge/rework` as of this review.

## Coverage

85 files.

| Path | Lines | Verdict |
|---|---|---|
| crates/forge-sdk/Cargo.toml | 25 | clean |
| crates/forge-sdk/README.md | 58 | findings #12 |
| crates/forge-sdk/src/lib.rs | 50 | clean |
| crates/forge-sdk/src/action.rs | 450 | findings #7, #11 |
| crates/forge-sdk/src/data.rs | 33 | findings #11 |
| crates/forge-sdk/src/docker.rs | 112 | findings #13 |
| crates/forge-sdk/src/ecosystem.rs | 262 | findings #11 |
| crates/forge-sdk/src/error.rs | 80 | clean |
| crates/forge-sdk/src/files.rs | 101 | findings #11 |
| crates/forge-sdk/src/ports.rs | 38 | clean |
| crates/forge-sdk/src/registry.rs | 345 | clean (sound: a `Contract` per kind, typed `CodeRef<K>`) |
| crates/forge-sdk/src/sandbox.rs | 27 | clean |
| crates/forge-sdk/src/setup.rs | 113 | findings #7 |
| crates/forge-sdk/src/tools.rs | 177 | findings #11 |
| crates/forge-sdk/src/types.rs | 450 | findings #3, #11, #13 |
| crates/forge-sdk/src/version.rs | 168 | findings #13 |
| crates/forge-ecosystems/Cargo.toml | 24 | clean |
| crates/forge-ecosystems/README.md | 29 | findings #12 |
| crates/forge-ecosystems/src/lib.rs | 30 | clean |
| crates/forge-ecosystems/src/docker.rs | 144 | findings #13 |
| crates/forge-ecosystems/src/lsp.rs | 208 | findings #3 (this is where the shared server should live) |
| crates/forge-ecosystems/src/python/mod.rs | 153 | findings #1, #11, #20 |
| crates/forge-ecosystems/src/python/modules.rs | 59 | clean |
| crates/forge-ecosystems/src/python/environment.rs | 133 | clean |
| crates/forge-ecosystems/src/python/types.rs | 549 | findings #3, #11 |
| crates/forge-ecosystems/src/typescript/mod.rs | 214 | findings #11, #20 |
| crates/forge-ecosystems/src/typescript/tsscan.rs | 559 | findings #3 |
| crates/forge-ecosystems/src/typescript/types.rs | 857 | findings #3, #4, #16 |
| crates/forge-extensions/Cargo.toml | 34 | findings #17 |
| crates/forge-extensions/README.md | 48 | findings #12 |
| crates/forge-extensions/examples/load_catalog.rs | 72 | clean (fine as a dev tool; its own grep of `grammar:` lines is acceptable for an example) |
| crates/forge-extensions/src/lib.rs | 47 | findings #18 |
| crates/forge-extensions/src/support/mod.rs | 256 | findings #7, #11 |
| crates/forge-extensions/src/support/tools.rs | 28 | clean |
| crates/forge-extensions/src/support/text.rs | 52 | findings #14 |
| crates/forge-extensions/src/support/formats.rs | 55 | findings #17 |
| crates/forge-extensions/src/support/walk.rs | 51 | findings #2 |
| crates/forge-extensions/src/support/env_template.rs | 124 | findings #10, #14 (otherwise a good shared core) |
| crates/forge-extensions/src/support/pyast.rs | 284 | clean |
| crates/forge-extensions/src/docker/mod.rs | 12 | findings #18 |
| crates/forge-extensions/src/docker/nonroot.rs | 138 | clean |
| crates/forge-extensions/src/docker/compose/mod.rs | 14 | findings #18 |
| crates/forge-extensions/src/docker/compose/advice.rs | 112 | findings #1 |
| crates/forge-extensions/src/docker/compose/services.rs | 293 | findings #1, #11 |
| crates/forge-extensions/src/docker/compose/setup.rs | 83 | findings #7 (compose files from data here, from a role in advice.rs) |
| crates/forge-extensions/src/docs/mod.rs | 10 | findings #18 |
| crates/forge-extensions/src/docs/mentions.rs | 317 | findings #5, #9, #10 |
| crates/forge-extensions/src/kubernetes/mod.rs | 12 | findings #18 |
| crates/forge-extensions/src/kubernetes/manifests.rs | 115 | findings #5, #14, #19 |
| crates/forge-extensions/src/kubernetes/helm/mod.rs | 10 | findings #18 |
| crates/forge-extensions/src/kubernetes/helm/lint.rs | 136 | findings #8, #14 |
| crates/forge-extensions/src/openapi/mod.rs | 10 | findings #18 |
| crates/forge-extensions/src/openapi/specs.rs | 224 | findings #2, #5, #6, #9, #10, #15, #19 |
| crates/forge-extensions/src/python/mod.rs | 25 | findings #18 |
| crates/forge-extensions/src/python/whole.rs | 130 | findings #2, #11 |
| crates/forge-extensions/src/python/condor.rs | 330 | findings #6 (config tables: a third way to name a config place) |
| crates/forge-extensions/src/python/env_example.rs | 108 | clean |
| crates/forge-extensions/src/python/import_linter.rs | 350 | findings #6, #8 |
| crates/forge-extensions/src/python/public_api.rs | 308 | findings #2, #5, #10 |
| crates/forge-extensions/src/python/pinned_requirements.rs | 56 | findings #9, #10, #13 |
| crates/forge-extensions/src/python/drf_permissions.rs | 338 | findings #5, #14 |
| crates/forge-extensions/src/python/pytest_settings.rs | 574 | findings #1, #6, #7, #17 |
| crates/forge-extensions/src/python/alembic/mod.rs | 63 | findings #5 |
| crates/forge-extensions/src/python/alembic/fk_index.rs | 180 | clean (domain heuristics, legitimately pack code) |
| crates/forge-extensions/src/python/alembic/squawk.rs | 115 | findings #11 |
| crates/forge-extensions/src/supply_chain/mod.rs | 10 | findings #18 |
| crates/forge-extensions/src/supply_chain/new_deps.rs | 637 | findings #1, #10 |
| crates/forge-extensions/src/terraform/mod.rs | 10 | findings #18 |
| crates/forge-extensions/src/terraform/tflint.rs | 159 | findings #5, #8, #14 |
| crates/forge-extensions/src/typescript/mod.rs | 18 | findings #18 |
| crates/forge-extensions/src/typescript/env_example.rs | 37 | clean |
| crates/forge-extensions/src/typescript/snapshot_stale.rs | 162 | findings #2, #5, #10, #15 |
| crates/forge-extensions/src/typescript/public_api.rs | 315 | findings #5, #10, #15 |
| crates/forge-extensions/src/typescript/prisma_drops.rs | 249 | clean |
| crates/forge-extensions/src/typescript/test_runners.rs | 467 | findings #7, #17 |
| crates/forge-cli/Cargo.toml | 41 | clean |
| crates/forge-cli/README.md | 56 | findings #12, #19 |
| crates/forge-cli/src/main.rs | 249 | findings #19 |
| crates/forge-cli/src/cli.rs | 274 | findings #19 |
| crates/forge-cli/src/code.rs | 31 | clean |
| crates/forge-cli/src/internal.rs | 62 | findings #19 |
| crates/forge-cli/src/terminal.rs | 130 | clean (the `about` prefixing is a known item from the README) |

## Do the ecosystems and extensions follow one shape?

**Ecosystems: mostly yes, except the type services.** `python` and `typescript` follow the same shape: a `register` chain, forms, lock readers, a names const, write-deps, and a type service. `docker` registers a sandbox value, which is a different kind, as it should be. The type services break the shape. They are two parallel implementations of one skeleton, about 550 and 850 lines plus a 560-line scanner. The TypeScript one also carries a mode boolean (`tsserver`) through every method (#3, #4).

**Extensions: there is a normal path, and it is real.** It is `register → respond(req, ports, check) → Call`, with `call.role/data/with/read/before/read_tool/at_line`. About two thirds of the checks are written only in those terms (nonroot, prisma-drops, fk-index, env-example ×2, kube-manifests, condor). Two shared cores are good examples of designing for the normal path: `support/env_template` and `python/whole`. Each extension still makes its own choices in five places:

1. **Which files it looks at.** Some use roles. Many use hardcoded extensions, directory names and regexes (#5). Five walk the repository themselves, even though the request already lists the unit's files (#2).
2. **Where pack knowledge comes from.** Some use data (condor, tflint, docker, compose). Others hardcode what pack data already says: dependency keys, config places and installed layouts (#1, #6, #7).
3. **Whole-project and trigger handling.** Each check decides for itself (#10).
4. **What the change added.** It is taken from `Change.added` in some checks and recomputed by a multiset diff in others (#9).
5. **Tool output.** It goes through readers in most checks. import-linter and helm hand-parse it or match on the answer by hand, and tflint bypasses the Tools port (#8).

`new-deps` goes further: two extensions in one, switched by an enum (#1).

## Findings

Ordered by value. "Saved" is a rough count of lines.

### #1 Dependency manifests are re-read in three extensions, duplicating ecosystem data and code (≈ 200 lines saved)

- `supply_chain/new_deps.rs:41-53`: `REQUIREMENT_KEYS = ["project.dependencies", "project.optional-dependencies.*", "dependency-groups.*", …]`, `CONSTRAINT_KEYS = ["tool.poetry.dependencies", …]`, `NOT_PACKAGES = ["python"]` and `NPM_SECTIONS`. These copy, by hand, the `dependencies: read: [{key, form, skip: [python]}]` entries of `packs/python/ecosystem.yaml` and `packs/python/poetry/ecosystem.yaml`.
- The same file reads the manifests itself:
  - `at_key` / `items` / `table` / `constraint_tables` / `py_deps` (197-309)
  - `npm_deps` (396-412)
  - its own PEP 503 `norm` (192-195)
- `docker/compose/services.rs:234-293`: `manifest_dependencies` switches on file names (`"package.json"`, `"pyproject.toml"`, `"Pipfile"`, `starts_with("requirements")`) and returns the ecosystem ids `"npm"` / `"pypi"` as literals. `pyproject_names` repeats the pyproject keys yet again. `TestLanguage::is_testcontainers` (126-131) re-implements `NamesCode::wildcard` (`@scope/*`).
- `python/pytest_settings.rs:21,247-250`: `ECOSYSTEM = "pypi"`, plus another PEP 503 `normalise`. That makes three copies besides `forge-ecosystems/src/python/mod.rs:38`.

**Why it costs.** Three readers of the same manifests can disagree with each other and with project facts, for example on what counts as a dependency or how `*` keys expand. A new package manager has to be taught in four places, and "which keys" is pack data that was meant to live in exactly one place.

**General design.** The engine already computes each unit's declared dependencies through the ecosystems' forms. `SetupRequest` already carries them (`setup.rs:30`); `ActionRequest` does not.
- Give `ActionRequest` the unit's dependencies by ecosystem, now and at the base. For change-scoped work, also give each entry's file and line.
- Normalise names with the ecosystem's names code before handing them over.

new-deps then becomes "for each dependency the change added, ask its registry". compose-advice becomes "does the unit declare one of `declares`". pytest-settings uses names that are already normalised. Every `pypi` / `npm` / `package.json` / `pyproject.toml` literal in extensions disappears.

### #2 Extensions walk the repository even though the request already lists the unit's files (≈ 90 lines saved, and one exclusion policy fewer)

- `ActionRequest.listing` holds the unit's files, nested units included and excluded ones not, sorted (`action.rs:216-217`). The engine fills it (`forge-check/src/exec/action.rs:812`), and `ActionRequest::listed(glob)` exists.
- No extension uses it. `grep listing\|listed( crates/forge-extensions` finds nothing.
- Instead, `support/walk.rs` walks the disk with its own exclusion policy: `NOT_SOURCES = node_modules, __pycache__, site-packages`, a `pyvenv.cfg` marker, `MAX_DEPTH 32`, `MAX_FILES 5000`. Its module doc says the opposite of the SDK: "The request lists no repository files beyond the run's own".
- The users of that walk:
  - `python/public_api.rs:306` (`python_files`, also used by drf)
  - `typescript/snapshot_stale.rs:109` (`test_files`)
  - `python/whole.rs:104` (`walk` wrapper, for condor and import-linter)
- `openapi/specs.rs:208-224` (`search`) is a fourth walker, with its own `NOT_SEARCHED` and `MAX_DEPTH 12`.

**Why it costs.** There are two definitions of "the project's files". The engine's honours the project's excludes and nested units; the walker's hardcodes Python and npm directory names. It is also slower, and it can disagree with roles.

**General design.** Use `call.req.listing` / `listed(glob)` everywhere, and delete `support/walk.rs`, `whole::walk` and `openapi::search`. Where a real filter is needed (tests, migrations), it should be a role.

### #3 The two type services duplicate one LSP type-server skeleton (≈ 250-300 lines saved)

`forge-ecosystems/src/python/types.rs` and `typescript/types.rs` implement the same algorithm side by side:

| Concept | python/types.rs | typescript/types.rs |
|---|---|---|
| `sync` (show the file when it differs) | 85-92 | 321-328 |
| `changed` | 368-376 | 679-687 |
| `find`: group by file and question | 378-402 | 689-719 |
| `diagnose`: base text, then now | 404-426 | 721-741 |
| range dedup and `slot` | 209-219 | 434-444 |
| `declared`: last word, ask definition, drop imports, `declared_in`, dedup | 299-352 | 551-610 |
| hierarchy cache policy (outside root or under the dependency dir) | 193-196 | 421-424 |
| `type Item`, `failed` | both | both |

Two more pairs:
- The overlay builder appears twice: `python/types.rs:447-471` (`bind`) and `typescript/tsscan.rs:531-559` (`bindings`). Both sort open and close events the same way; only the wrapper strings differ.
- `python/types.rs:70-81` (`locations`) is the same code as the LSP branch of `typescript/types.rs:116-130`.

Three trait methods exist only to be answered trivially by Python: `TypeServer::check` (declined), `preload` (empty) and `module_separator` (`'.'`).

**General design.** Put one `LspTypeServer` in `lsp.rs`, generic over a small per-language trait with these hooks:
- `declared_in(path) -> (package, module)`
- `wrap(n) -> (open, close)` for the overlay
- `is_unknown(&decls)`
- `in_import(text, i)`
- `name_at(text, i)`

Give `TypeServer::check` (Declined), `preload` (empty) and `module_separator` default bodies. The separator could also be data in the tool's `serve.types` section.

### #4 `Server.tsserver: bool` switches every method of the TypeScript server

`typescript/types.rs:76` holds the flag. It is tested in:
- `start` (46)
- `locations` (107)
- `syntax_errors` (143)
- `inlay_hints` (156)
- `deprecated_ranges` (213)
- `deprecated_at` (233)
- `file_references` (256)
- `diagnostics` (268)
- `hierarchy` (413)

`file_references` returns `Option` only to say "TypeScript 7 has none".

**General design.** A `Protocol` trait with `Lsp` and `TsServer` implementations, chosen once in `start`. The `Lsp` implementation is the one shared with Python under #3. The branch count drops from nine to zero, and the TS7 case becomes the normal LSP path, where `file_references` declines.

### #5 File kinds are chosen by hardcoded extensions, directory names and regexes instead of roles

Examples:
- `docs/mentions.rs:47-63`: `Lang::of` maps `py|pyi` or `ts|tsx|…` to two separate parsers (`python_defs` / `script_defs`, 203-263).
- `terraform/tflint.rs:76`: `.tf|.tofu`.
- `kubernetes/manifests.rs:55,90`: `.yaml|.yml`.
- `openapi/specs.rs:75`: `.json|.yaml|.yml`.
- `python/public_api.rs:44` and `drf_permissions.rs:36`: `.py` plus a `(^|/)migrations/` regex.
- `python/alembic/mod.rs:44,55`: `.py`, even though the role `alembic-migrations` is already used.
- `typescript/snapshot_stale.rs:41,110`: the snapshot-file regex and the `.test.`/`.spec.`/`__tests__/` glob, written in code.
- `typescript/public_api.rs:22,165`: `SOURCE` extensions and the build-dir regex `(dist|lib|build|out|esm|cjs|es|types)/`.
- `new_deps.rs:182`: `node_modules`.

There are 13 `ends_with(".py"/".tf"/".yaml"/".json")` tests in all. The same checks use roles for other purposes (`test-files`, `docs`, `helm-charts`).

**Why it costs.** There are two mechanisms for "which files". Neither a project nor a pack can widen or narrow the hardcoded ones.

**General design.** Every file set an extension needs is a role declared in its pack (`terraform-modules`, `openapi-docs`, `js-tests`, `snapshots`, `python-migrations` …), and the code only calls `call.role(...)`. The data that varies by language (docs-mentions' definition patterns, the TS build directories) goes into the extension's data. Lines are about even; what this buys is one path for choosing files.

### #6 Tool config places are hardcoded in code (copying tool files' `config.locations`), and INI reading is re-implemented (≈ 80 lines saved)

Three ways to name "where a tool's settings are":
- `python/pytest_settings.rs:23-30`: `PLACES` with `At::Section{name, even_without}` / `At::Table`. The module doc admits it copies the tool file's `config.locations`, which the request does not carry.
- `python/import_linter.rs:31-36,49-85`: `PLACES` with `Within::Whole/Section/Table`.
- `openapi/specs.rs:28-30`: `REDOCLY_CONFIG`, `SPECTRAL_RULESETS`.
- `python/condor.rs:58,239-252`: `config_tables` as data. This is the third form.

INI is parsed by hand in two places:
- `pytest_settings.rs:417-452`: `ini_section`, `ini_keys`, `ini_value`
- `import_linter.rs:68-82`: section extraction

But `forge-core/src/ini.rs` is documented as "the one INI reader". The pytest writer needs line positions for editing; the readers do not.

**General design.**
- Pass the tool's resolved config location (file plus section or table) in the request, or give `Call`/`Setup` a `tool_config(tool)` helper that reads it through forge-core's `ini` and `toml_doc`.
- Delete the `PLACES` tables and the hand-written INI reading. Keep only the line-aware INI writer.

### #7 `ActionRequest` and `SetupRequest` diverge, and each gap is worked around by a special case

- `SetupRequest` has `dependencies` but no `active_rules`. `ActionRequest` has `active_rules` but no `dependencies` (`setup.rs:18-37` vs `action.rs:204-240`).
- Their shared accessors are written twice:
  - `unit_dir`, `role`, `settings` (`action.rs:243-291`, `setup.rs:40-63`)
  - `Call` and `Setup` in `support/mod.rs:102-256` (`unit`, `read`, `data`)

The workarounds this causes:
- `typescript/test_runners.rs:220-225`: `runner_package("typescript/vitest/run") → "vitest"` recovers a package name by parsing a rule id, because the setup request has no active rules. A fact is being derived from an id's spelling, which goes against "rules are structural".
- `typescript/test_runners.rs:227-241`: `version()` hardcodes `node_modules/{name}/package.json`. The general mechanism already exists in ecosystem data (`installed.manifest` / `installed.version`, read by `forge-app/src/servers.rs:380-383`).
- `docker/compose/advice.rs:81-95` re-reads manifests (#1) because the check request lacks dependencies.
- `docker/compose/setup.rs:55` finds the compose files through the data's `compose.files`, while `advice.rs:41` uses the role `compose`. These are two ways to find the same files in one pack.

**General design.**
- Give both requests one core struct: root, unit, roles, facts, data, tools, settings, dependencies, active rules, and installed versions.
- `SetupRequest` and `ActionRequest` add only their own fields (`value`; or trigger, change and `with`).
- `Call` and `Setup` share one base view.

This is roughly 60 lines saved in the SDK and support, plus the workarounds above.

### #8 Tool output is parsed or matched by hand despite the reader protocol

- `python/import_linter.rs:216-225,294-350`: `lint` uses `pass_tool`, then a 50-line `parse` of lint-imports' sectioned report. The SDK README invariant says "never a tool's diagnostics parsed by hand".
- `kubernetes/helm/lint.rs:64-79` matches `ToolAnswer` by hand. It is `read_tool` except that a skip becomes a note instead of an error. That is a near-identical path that differs in one detail; `read_tool` could take that policy as a parameter.
- `terraform/tflint.rs:90,150`:
  - It takes declared rulesets' `program` and `version` from `call.req.tool()`, bypassing `Ports::tools`.
  - It symlinks them with `std::os::unix::fs::symlink`, with no `cfg(unix)` guard. The SDK side is guarded (`docker.rs:85`), so this file is inconsistent with it.
  - The tool id is built as `format!("tflint-ruleset-{provider}")`, a naming convention written in code.

**General design.**
- Add a reader form (or a `report` reader) that lint-imports' output fits, or explicitly document "pass-through then parse" as an allowed pattern.
- Add `read_tool_or_note`, or a skip policy on `read_tool`.
- Express the tflint plugin layout as a tool-file feature ("plugins: tools laid out under `{dir}`").

Unsure: whether the reader forms can express lint-imports' report. The reader protocol itself is outside this scope.

### #9 "The lines the change added" is computed three ways (≈ 30 lines saved)

- `Change.added` (line ranges given by the engine) is used by `openapi/specs.rs:122-129` and `typescript/snapshot_stale.rs:135-139`.
- `python/pinned_requirements.rs:31-45` and `docs/mentions.rs:267-290` (`diff_lines`) each recompute a multiset line diff against the base copy.

**General design.** Add `Call::added_lines(file)` and `Call::removed_lines(file)`, both built on `Change.added` and the base copy, implemented once. mentions needs removed lines too, so the helper should give both sides.

### #10 Each extension decides its own mode for the whole project and for triggers (≈ 25 lines saved; and the facts become visible in pack data)

Eight checks open with "nothing for the whole project":
- `support/env_template.rs:49`
- `docs/mentions.rs:74`
- `python/pinned_requirements.rs:22`
- `python/public_api.rs:38`
- `typescript/public_api.rs:31`
- `supply_chain/new_deps.rs:145`
- `typescript/snapshot_stale.rs:42`
- `openapi/specs.rs:134`

`typescript/snapshot_stale.rs:45` checks `call.req.trigger != Trigger::TurnEnd` in code. The rule's description says "Checked at Stop", but no rule field says so. I found no trigger gating in spec 04 other than `advice-in-turn`.

**General design.** Declare it on the code entry or the enforcement step, for example `needs: change` or `runs: [turn-end]`, and have the engine skip the call. This is an engine change, so it should be raised with the owner first.

### #11 Dead or vestigial code (≈ 70 lines saved)

- `forge-sdk/src/ecosystem.rs:17-33,230`: `KeyAt` and `FormInput.at` are only ever `Exact`; `read_form` hardcodes it. That makes these branches dead:
  - `python/mod.rs:75-78` (`(Array, KeyAt::Star)`) and the list-of-lists case of `flat_strings` (48-59)
  - `typescript/mod.rs:42-45`
- `Pin.written` (`ecosystem.rs:49-50`) is filled (`typescript/mod.rs:63`) and never read: `read_form` keeps only the manager and the version.
- Unused SDK API:
  - `ResolvedTool::invocation` (`action.rs:185-190`)
  - `ToolCall::stdin` builder (`tools.rs:91-95`; the field is plumbed through forge-tools, but no caller sets it)
  - `FileView::sub` (`files.rs:54-57`)
  - `DataSet::iter` (`data.rs:29-32`)
  - `ActionResponse::failure` (`action.rs:431-435`). `support/mod.rs:74-83` (`ExtError::into_response`) re-implements it instead of calling it.
- `python/alembic/squawk.rs:28-38`: the `SquawkData.blocking` field carries `#[expect(dead_code)]`. The struct exists only to register a schema for data a reader consumes; a schema-only registration (`Registry::data` without a consumer type) would say that directly.
- One-line wrappers:
  - `python/whole.rs:104-107` (`walk`)
  - `docker/compose/services.rs:152-157` (`Settings::of`, which is `unwrap_or_default`)
- Python's trivial `TypeServer` methods (#3).

### #12 Docs that contradict the code

- `forge-sdk/README.md:20` says write-deps "is not in forge-packs' CodeKind yet, so it is not registered". `forge-ecosystems/README.md:20-22` says the same. In fact both are registered (`python/mod.rs:32`, `typescript/mod.rs:29`), `CodeKind::WriteDeps` exists, and forge-app calls them.
- `forge-extensions/README.md:42-43` says "Tools run only as the request's resolved command lines, through `Ports::proc`; the extension … reads the tool's output itself". That is the opposite of the SDK's `Ports::tools` invariant and of what the code does.
- `support/walk.rs:2-3` says "the request lists no repository files" (see #2).
- `forge-cli/README.md:15-16`: the list of commands exempt from the refusal omits `pack dump`, which `cli.rs:254` includes.

### #13 Language- and tool-specific helpers live in the language-neutral SDK

- `forge-sdk/src/version.rs` holds PEP 440, Poetry constraints, PEP 508 `Requirement`, `requirements_lines`, `unpinned_requirement`, `requirements_pinning` and `Pinning`. The pinning helpers have one user (`python/pinned_requirements.rs`); `Requirement` has two (forge-ecosystems python, and compose `services.rs`, which #1 removes).
- `forge-sdk/src/docker.rs` (112 lines) has one user, `forge-ecosystems/src/docker.rs`.
- `forge-sdk/src/types.rs:344-355`: `Environment { exe, prefix, packages, version }` is a Python virtualenv's shape inside the generic `ConfigureInput`.

**General design.**
- Move the PEP and Poetry code into `forge-ecosystems::python` (public). After #1, extensions no longer need it.
- Move the Docker lookup into `forge-ecosystems/src/docker.rs` and keep the socket rule as a lint or review rule.
- Make `Environment` an opaque `Value` the ecosystem's own code reads, or keep it and name it as the runtime of `environment.runtime`.

These are moves rather than deletions, but they leave the SDK purely a contract.

### #14 "The nearest X at or above a directory" is written four times (≈ 25 lines saved)

- `support/env_template.rs:77-90` (`nearest`)
- `terraform/tflint.rs:114-135` (`lock_texts`)
- `kubernetes/helm/lint.rs:55-57` (`chart_of`)
- `kubernetes/manifests.rs:93` (inline chart prefix test)

`drf_permissions.rs:115-128` builds its own candidate base directories as well.

**General design.** A `support::text::ancestors(dir)` iterator, plus `nearest_in(role_files, dir)`.

### #15 Path normalisation is copied three times next to forge-core's (≈ 35 lines saved)

`openapi/specs.rs:193-205`, `typescript/public_api.rs:80-104` and `typescript/snapshot_stale.rs:119-131` each normalise paths. `forge_core::relpath::normalize_rel` already does this; it errors on escape, where the openapi copy returns `None`.

### #16 A third repository walk inside the TypeScript type service

`typescript/types.rs:636-664` (`walk`, `PRELOAD_WALK_MAX`) finds tsconfig projects for `preload` by walking the disk itself, skipping `node_modules` and dot-directories. The units' listing is available upstream (forge-services / forge-app). Pass the unit's listing, or the tsconfig paths, in `ServerLaunch` instead.

### #17 Two YAML stacks, two TOML readers, and two add-only TOML editors (≈ 40 lines saved)

- `support/formats.rs:7-45` converts with full `saphyr`, while forge-core and forge-packs use `saphyr-parser` with their own converter. `forge-extensions/Cargo.toml:20` pulls in the second YAML library.
- `python/pytest_settings.rs:341,372-396` parses with the `toml` crate directly, while `formats::toml` uses `forge_core::toml_doc`.
- `pytest_settings.rs:511-574` (`toml_with`) and `test_runners.rs:316-343` (`toml_runner`) both implement "walk or create a dotted table and add keys, never overwrite". `pytest_settings` also re-parses its output to validate it.

**General design.** Lenient YAML goes through forge-core, with an option for anchors. Use one TOML reader. Add a shared `support::edit::toml_add(text, table, entries)`.

### #18 Registration boilerplate (≈ 120 lines saved)

- Ten per-pack `mod.rs` files only forward `register`:
  - docker, docker/compose, docs, kubernetes, kubernetes/helm, openapi, python, supply_chain, terraform, typescript
- There are 20 identical closures, `|req, ports| respond(req, ports, check)`.

**General design.**
- `lib.rs` lists every extension in one table: `check(r, "docker-nonroot", nonroot::check).data::<DockerData>("docker")`. A `Registry::add_check` helper, or a tiny local fn, adapts `fn(&Call) -> Answer`.
- Modules stay grouped by pack as directories, but there are no forwarding files.

### #19 CLI: `forge internal` overloads one namespace with fallbacks

- `internal.rs:21` string-compares the function name against `BACKGROUND_DOWNLOAD[1..]` to detect `download-forge`, a special entry inside the `<function>` namespace.
- `internal.rs:30-34`: when the name is not a registered pack check, the call falls back to an engine function. These are two namespaces tried in order.
- Pack extensions run under `internal` with `NoTools` (29). Any extension that runs a declared tool (most of them) fails when called this way, so this path is only half-supported.
- `internal.rs:51-57` (`engine_function`) loads its own `Catalog` from `Inputs::with_project`. This is one more copy of project loading (already listed in the brief's setup-copy finding).
- Each command's properties are spread across three separate matches (`refused_to_the_agent`, `renders_a_report`, `at_user_level`, `cli.rs:243-273`), plus an `is_hook` pre-parse of argv (`main.rs:52-54`) and the 12.51 decision, which the README itself says belongs in forge-launcher.

**General design.**
- Make `download-forge` its own hidden subcommand.
- Dispatch `internal <fn>` through `forge_check::Engine` only. The engine already reaches pack code through the registry, and it would supply real `Tools`.
- One `fn traits(&self) -> CommandTraits { refused, report, user_level }`.

### #20 Small asymmetries between the two write-deps functions

`python::pyproject_deps` (`python/mod.rs:136-153`) appends `name==version` even when the case's pyproject already declares that package. `typescript::package_json_deps` (`typescript/mod.rs:197-210`) skips packages that are already declared ("the case may test it"). These are the same concept with two policies. Pick one; skipping looks right. The Python version is also the only place that hand-writes a minimal manifest as a TOML string literal.

## Themes

- **Pack data and engine facts exist, but extensions re-derive them.** Dependencies, file listings, installed versions, tool config places and the change's added lines are all available through pack data or the request. Extensions re-derive them with hardcoded file names, keys and directory names (#1, #2, #5, #6, #7, #9). Making the request carry these facts uniformly, with one request core for checks and setups, is the single change that removes the most special cases.
- **Two languages have two copies of the same algorithm.** The type services, the TOML editors, the write-deps functions, path normalisers and walkers all come in pairs (#3, #4, #15, #17, #20). In each case a shared skeleton with small hooks is the normal path.
- **Language-neutral layers hold domain specifics.** The SDK holds Python and Docker helpers, and the extensions encode tool naming conventions (#8, #13).
- **Code decides modes that pack data should declare.** Whether a check runs for the whole project, which trigger it runs at, and how a tool's output is read are decided per extension in code (#8, #10).
- **The docs lag the code in four places** (#12). Two of them describe the opposite of the current invariants.
