# Simplification ledger

Every finding of the whole-codebase review (design/rework/review/, 466 files read) and every item of the design
(https://claude.ai/artifact/P2pv1nD3hr98V3nsrHNVnQ), with the step that handles it. The work is finished when every
row is `done`, or `rejected` with the reason in the row, and `design/rework/simplicity.py` reports every target met.

Steps: 0 CI green · 1 delete what nothing uses · 2 one typed model · 3 one owner per concept · 4 one application layer ·
5 domain out of the engine · 6 tests.

| Id | Step | Item | Status |
|---|---|---|---|
| D.1 | 0 | Capability prompt cases removed from pack test, schema, packs, spec, docs | done |
| D.2 | 0 | Undriven tools never asked their version (dash `sh --version`) | done |
| D.3 | 0 | Equal sandbox values do not conflict | done |
| D.4 | 0 | ETXTBSY: a busy program is started again | done |
| D.5 | 0 | CI installs uv and bun; pack cases on Linux, behaviours on both | done |
| D.6 | 0 | CI green on PR #20 | done (run 47668623691) |
| D.7 | 1 | Criteria script (design/rework/simplicity.py) run by CI, every target met at the end | open (in CI, reporting; strict at the end) |
| D.8 | 1 | Schema fields used by no bundled pack and no behaviour: removed (311 today) | done: 42 removed, 8 kept in schema-kept.md |
| D.9 | 5 | Schema fields used by one pack: each becomes a general mechanism or pack code (391 today) | open |
| D.10 | 4 | forge-hooks merged into forge-app; one Invocation for commands, hook events and pack test | open |
| D.11 | 4 | One Claude Code host adapter: no tool-name literal outside it | open |
| D.12 | 3 | forge-launcher installs through forge-tools' installer | done (forge-core `release::{fetch, lock_file}` is the one installer; the launcher may depend only on forge-core, so it lives there, not in forge-tools) |
| D.13 | 6 | Release mirror in the config; provisioning tests served by a loopback release server; no network beyond cached pins | done (`<config>/downloads.yaml` mirror, 12.54, R240; tests download through a loopback mirror that fetches each file once into the shared cache) |
| D.14 | 6 | Unit tests for the pure cores (load refusals, shell parsing, conditions, globs, templates, format editors) | open |
| D.15 | 2 | Built-ins (engine functions, deciders, engine data) registered like pack code kinds | done: forge-check (`functions::register`) and forge-guard (`builtins()`) each keep one table of name, `Builtin` declaration and function; the composition root registers the declarations in the Registry beside the pack code, `Inventory::builtins` lists them to the loader; engine data: see 1.6 |
| D.16 | 3 | Every concept of the owners table has exactly one implementation | open |
| D.17 | 2 | The pack loader converts each file kind in one giant function (`load/items.rs` `rule` cognitive 133, `support.rs` `compile_tools` 120, `eco.rs` `compile` 66, `layout.rs` `read_packs` 78, `model/project.rs` `parse` 77): with the typed model (wire = model) each section converts itself; what stays in the loader is cross-reference checks, one function per check (qlty report, finding 2) | open |
| D.18 | 4 | `forge pack test` is a second execution path (forge-app pack.rs `judge`, 1,642-line file: its own git setup, Plan, ToolBench): a case is prepared and run through the same path as `forge check`, so pack tests prove what users get (with D.10, 2.21, B.5; qlty report, finding 4) | done: `pack test` writes a case as a project and checks it through `check::checking`, the `Checker` `forge check` runs (forge-app check.rs); the project is `Loaded::project` over the test's catalog; the head is committed with forge-apply's `desired::tool_configs` (the rule's); its own Check/Engine/ToolBench/plan copy, `tool_layers` and the glob guesser went (pack.rs 1,590 → ~1,260 lines). What stays in pack.rs is preparing projects (shared repositories, installs, type-service lifetimes) and the verdict. A tool-only rule is still judged through the audit: see 4.11 |
| D.19 | 3 | forge-check run.rs `prepare` (cognitive 96) and `judge` (63): rules × units × enforcements with the run policy applied at every level through a closure; one named step per policy decision (qlty report, finding 3; with 4.2) | open |
| D.20 | 3 | `Change` is defined in forge-check (change.rs) and forge-sdk (action.rs) with the same seven fields kept in step by hand: one type, converted only at the SDK boundary (qlty report, finding 5; with 2.1) | open |
| B.1 | 4 | Bug: the hook denies the agent `pack dump`, which the CLI allows (4.6) | open |
| B.2 | 1 | Bug: packs rely on tool-file options Forge never reads (3.1) | done |
| B.3 | 3 | Bug: the after-edit type check never runs (EditPart::Deferred never sent) (2.12) | done: the never-sent EditPart::Deferred path removed; the after-edit type check is 09.66 post-tool-types; s08_6_l pins 08.6 |
| B.4 | 3 | Bug: kv-lines/text mean different things in conditions and enforcements (7.1, 2.3) | done |
| B.5 | 4 | Bug: pack test and sessions judge `is_executable` differently (4.14) | done: `Surroundings::exists`/`is_executable` default to the file system in forge-guard (the exec bit); pack test's copy went; a policy case's files are written executable (04.126 says so) |
| B.6 | 4 | Bug: two ToolsHere disagree on 05.18 (4.14) | done: both ToolsHere went with the unused capability `needs` (D.8) |
| B.7 | 2 | Bug: two readers of an ecosystem's `installed` use different defaults (4.1) | done: one reader, `Installed::version` (forge-packs model/environment.rs): the declared format, `name` and `version` keys (06.15) for the tool resolver and the MCP servers |
| B.8 | 3 | Bug: a table location in a JSON config is never found (3.4) | done |
| B.9 | 2 | Bug: a bad anchored glob silently falls back to the unanchored one (7.8) | done: `Glob::anchored` (forge-core) cannot fail; `ScopeEntry::Glob.here` is a Glob, the `unwrap_or(written)` uses go |
| B.10 | 5 | Bug: Tool(spec) hook permissions on other tools never match (6.18) | open |
| B.11 | 6 | Bug: s09_67 passes without testing anything when the socket is under $TMPDIR (9.6) | open |
| B.12 | 6 | Bug: `cargo t s02_packs` starts the whole pack run (8.3) | open |
| B.13 | 2 | Bug (unsure): Candidate::of ignores a finding's related locations when matching accept entries (7 report #7) | open |
| B.14 | 6 | Test runs leave temp dirs in $TMPDIR (688 `.tmp*`, 4.3 GB) and test-projects grew to 7 GB: find the creator, clean up, bound the cache | done: run dirs /tmp/ft/<run> cleared by cargo t; test-projects older than 2 days pruned when no pack test runs; no `.tmp*` creator in the harness or Forge today (tempfile default prefix only in s06_86, now under the run dir) |
| B.15 | 5 | The type-server `protocol:` key is read only by the TypeScript code; `ty.yaml`'s `protocol: lsp` is read by nothing (spec 06 table). Drop it from Python's tool, or make it the typescript pack's own setting | done: `protocol` is optional, read only by the type-service code (typescript: `tsserver`, absent: LSP); ty.yaml and tsc --lsp drop it; spec 06 table |
| B.16 | 6 | Pack-test results are keyed by the Forge binary only, so a change to the harness (the mirror) reuses stale outcomes; key them by the harness too | open |
| B.17 | 2 | Policy test cases (`PolicyCase(Section)`, read from raw JSON in forge-packs load/items.rs) are the last `Section`: type them like every other section | done: `PolicyCase` is the typed enum (text, command with files, calls), `PolicyTests` deserialises directly; forge-app matches on it; `Section` stays only for a tool's `serve` and setup file edits (other agent) |
| B.18 | 2 | Spec 06.21 describes a tool run `runtime` the schema lacks: no entry can name a runtime, so a tool whose `project` source names one never gets a launch. Add the field or drop the sentence | done: the spec is right (R0 140 decided it): tool runs gain `runtime` (wire, model, loader); `launch(tool, runtime)` picks the entry naming that runtime; the bun pack runs Playwright (`project: {runtime: node}`) with `bun run playwright`; docs |
| B.19 | 2 | Role config parts' regexes are compiled at use, not at load (with 1.5) | open |
| L.1 | 3 | jsonc-parser (cst) replaces forge-core jsonc.rs and tools json_edit.rs (~500 lines), after a spike proving insert-then-remove is byte-exact on the s05_81/s10 fixtures ([report](review/10-libraries-product.md)) | rejected: spike (jsonc-parser 0.34.2 cst) is not byte-exact: an insert into a one-line object (s10_61's `"permissions": {"allow": [...]}`, a one-line root) makes it multi-line and removal does not restore it, and a trailing comma is lost; JsonDoc stays, moved to forge-core |
| L.2 | 5 | TypeScript tree-sitter grammar (already built via ast-grep-language) replaces the hand scanner tsscan.rs (~350 lines), after a spike ([report](review/10-libraries-product.md)) | open |
| L.3 | 3 | One key-path language for the three walkers (check keys/path.rs, model doc.rs, tools read/json.rs): JSONPath or one owner of ours; decide with 7.1/2.3 ([report](review/10-libraries-product.md)) | done |
| L.4 | 3 | strum replaces ~25 enum-to-word tables, Display forwards and ALL arrays (~200 lines) ([report](review/10-libraries-product.md)) | done |
| L.5 | 3 | serde + toml_edit serialisation replaces apply record.rs's hand-written TOML and the two json_to_toml copies (~135 lines; spec 10's layout kept) ([report](review/10-libraries-product.md)) | done |
| L.6 | 3 | imara-diff's unified printer replaces the n×m hand diff in app report/unified.rs (~70 lines; 400 MB on two 10k-line files) ([report](review/10-libraries-product.md)) | done |
| L.7 | 3 | rustix process-group kill and std File::lock replace spawning `kill` (3 places) and the pid-directory lock (~45 lines) ([report](review/10-libraries-product.md)) | done |
| L.8 | 2 | jsonschema's typed anyOf/oneOf errors replace judging English messages (with 1.16) ([report](review/10-libraries-product.md)) | done |
| L.9 | 3 | rayon replaces the three thread pools (with 2.20); tempfile replaces core fs.rs temp files; percent-encoding replaces the two file:// encoders; tree-sitter replaces the ESLint flat-config scanner; forge_core::glob replaces serve.rs's glob ([report](review/10-libraries-product.md)) | open: rayon everywhere (forge-packs too; forge_core::parallel is deleted), tempfile, percent-encoding and serve.rs on forge_core::glob done; the ESLint flat-config scanner is not done |
| L.10 | 3 | One YAML stack: forge-extensions' saphyr use goes to forge_core::yaml; the five hand YAML edits gathered into one dialect (5.17, 6.7) ([report](review/10-libraries-product.md)) | done in part: saphyr gone (forge_core::yaml lenient mode); the four hand YAML edits (setup yaml_add, edit/block.rs, services mcp.rs, desired/commit.rs) are in other agents' files, left open |
| L.11 | 6 | About 200 behaviour tests that check pure logic through the binary become rstest case tables in their crate (refusals via Catalog::load on an in-memory tree, shell lines via Guard::decide, globs, versions, readers): ~1,100 lines and ~400 s of test time (with D.14, 8.1, 8.2, 9.10) ([report](review/11-libraries-tests.md)) | open (guard part done: 04.96, 04.98–04.115 moved to forge-guard; the other crates remain) |
| L.12 | 6 | packs trials: no exclusive lock and no 1.25 MB re-read per trial; one small result per case (~300 s of test time) ([report](review/11-libraries-tests.md)) | done: one result dir per build, one small file per item, no lock on a hit; packs test group (4 threads) |
| L.13 | 6 | cargo t stops copying nextest's CLI: `--test forge` unless `packs` is named, profile from NEXTEST_PROFILE (~90 lines; with 8.3) ([report](review/11-libraries-tests.md)) | done: forge-t passes arguments through (`--test forge` unless packs is named), VALUED and nextest_args gone |
| L.14 | 6 | insta used for whole renderings (status, explain, check, report, diff, dry-run) or removed with its unused module ([report](review/11-libraries-tests.md)) | done: removed snapshot.rs, snapshot_settings and the insta dependency (no test used them) |
| L.15 | 6 | One loopback `serve(handler)` in the harness (with 8.14); /bin/kill replaced by a direct signal; nextest groups, per-test timeouts, profile inheritance ([report](review/11-libraries-tests.md)) | open: nextest part done (packs group, 2 min default timeout, long one for 06.84–06.100 and pack cases, ci inherits default); serve(handler) done with 8.14; /bin/kill left |
| L.16 | 6 | proptest for the shell-line parser, globs, version order and byte-exact format edits ([report](review/11-libraries-tests.md)) | open (shell-line parser done: proptest in forge-guard; globs, versions, format edits remain) |
| L.17 | 6 | Test temp dirs live under a per-run root (NEXTEST_RUN_ID) that cargo t clears (with B.14) ([report](review/11-libraries-tests.md)) | done: Project roots under /tmp/ft/<NEXTEST_RUN_ID[..8]>/, held by a shared lock per process; forge-t removes unlocked runs |
| G.1 | 3 | forge-app check.rs JsonFinding repeats forge-core Finding's Serialize with another field order: one serialisation | done |
| G.2 | 3 | Leftover enum-to-word matches (hooks agents.rs AllowDeny, check forms.rs ChangeKind): strum with L.4 | done (forms.rs has no ChangeKind enum, only words) |
| G.3 | 3 | forge-check interrupt.rs runs pgrep to find children: kill the process group only | done |
| G.4 | 6 | `cargo t` fails in agent worktrees: nextest rejects a `--quiet` it is handed (find who adds it; with L.13) | done: cargo merges array aliases of nested configs (a worktree inside the main checkout), so forge-t got `run --quiet …` twice; the alias is now a string, which the nearer config replaces |
| G.5 | 6 | tests/e2e-cc/Dockerfile installs apt packages unpinned: two runs of one commit may test different images (qlty report, finding 9) | open |
| G.6 | 6 | The measuring scripts (scripts/codemap analyse_rust cognitive 223, simplicity.py schema_fields 105) parse Rust with regexes; their numbers bound the trust in the ledger: simplify them or measure with a real parser (qlty report, finding 7) | open |
| 1.14 | 1 | Layout special cases ([report](review/1-packs.md)) | done (recordings skip went with D.1; one setup placement for packs and the layer; `PackDir::new`; graft flag folded) |
| 1.17 | 1 | Dead or stale code ([report](review/1-packs.md)) | done |
| 2.12 | 1 | Dead or vestigial code ([report](review/2-check.md)) | done |
| 3.1 | 1 | Dead tool-file vocabulary: options are typed but never read, so pack behaviour is silently skipped ([report](review/3-tools-capabilities-launcher.md)) | done |
| 3.15 | 1 | Capabilities: dead and stale pieces ([report](review/3-tools-capabilities-launcher.md)) | done |
| 3.18 | 1 | examples/resolve.rs: 200 lines that mostly duplicate other code ([report](review/3-tools-capabilities-launcher.md)) | done (examples deleted, 2da9b65c) |
| 3.19 | 1 | Dead functions (verified: no caller) ([report](review/3-tools-capabilities-launcher.md)) | done |
| 5.11 | 1 | Dead or vestigial code (≈ 70 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.12 | 1 | Docs that contradict the code ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 6.4 | 1 | `forge_guard::sandbox()` is dead, and the same logic is reimplemented in forge-apply ([report](review/6-guard-apply-services.md)) | done |
| 6.12 | 1 | The two examples are copies of commands and tests that exist elsewhere (636 lines) ([report](review/6-guard-apply-services.md)) | done (examples deleted, 2da9b65c) |
| 6.20 | 1 | forge-services: dead code and small duplicates ([report](review/6-guard-apply-services.md)) | done |
| 7.6 | 1 | Dead code in forge-core (no caller anywhere in `crates/`) ([report](review/7-core-model-build.md)) | done (`glob::Dialect` stays a one-field struct over `Hidden`: folding it touches forge-tools) |
| 7.7 | 1 | Dead or mode-switching code in forge-model ([report](review/7-core-model-build.md)) | done (`Candidate` gone: `Accepts::holding(&Finding)`; its related-paths question is B.13) |
| 7.16 | 1 | Workspace, CI and release ([report](review/7-core-model-build.md)) | open (unused deps, `exclude`, profile override and CI build step gone; left: an unused-dependency check in CI and one platform list for release (new mechanisms, step 6 with D.13), two regex engines (step 3)) |
| 7.17 | 1 | forge-model/examples/plan.rs: 258 lines of copied tooling ([report](review/7-core-model-build.md)) | done (examples deleted, 2da9b65c) |
| 8.5 | 1 | Dead harness API (no use anywhere under `tests/`, whole suite checked) ([report](review/8-tests-harness-s02-s05.md)) | done |
| 8.22 | 1 | Stale "not tested" note ([report](review/8-tests-harness-s02-s05.md)) | done |
| 1.1 | 2 | Seven gathering routines with five different override policies ([report](review/1-packs.md)) | done |
| 1.2 | 2 | Each wire enum is duplicated as a model enum, joined by hand-written mapping functions ([report](review/1-packs.md)) | done |
| 1.3 | 2 | "Exactly one of" is written as several Option fields plus a schema `oneOf` plus a runtime check, not as one sum type ([report](review/1-packs.md)) | done: check's part (files forms, keys checks); a setup action's step is the `SetupStep` sum type with typed edits (model/setup.rs: toml, json, yaml, ini, ignore with `unless` compiled at load), borrowed by forge-apply and forge-check keys; `Section::at` gone. The file's action stays flat with its one-key `oneOf` (the file shape), mapped in the loader since the mapping resolves tools, ops, templates and code |
| 1.4 | 2 | "Either, or both" is modelled as a 3- or 4-variant enum ([report](review/1-packs.md)) | done |
| 1.5 | 2 | Validated, then thrown away ([report](review/1-packs.md)) | open: check's and tools' sections hold compiled values (keys, files, related, fix when_changed, records syntax; readers, diagnostics, audit, config, provision, version); left: ignore `unless`, `Tool.serve` (3.12), role config regexes (B.19) |
| 1.6 | 2 | "Engine data" is a special category beside the normal data-consumer path ([report](review/1-packs.md)) | done: `model::data::EngineData` (locks, comments with compiled globs, config-formats, hook-managers, test-blocks) is the schema and the reader, read once at load (`Catalog::engine()`); wire/data.rs and forge-check's three JSON re-reads are gone; forge-apply's hook-managers reader still reads JSON (not in this change) |
| 1.7 | 2 | Built-in behaviours are closed enums beside the code-kind extension mechanism ([report](review/1-packs.md)) | done: `EngineFunction` and `Decider` enums are gone; references are `BuiltinRef`s checked against the declaration (decision, reads fact, review), no name-specific branch in the loader or the hooks |
| 1.8 | 2 | The code-kind list is written four times, and `entry_kind` is computed twice ([report](review/1-packs.md)) | done: one macro writes `CodeKind` and the `kind::` markers, one writes forge-sdk's `Code` and `Contract`s; code entries' pending lists are kept in the single pass |
| 1.9 | 2 | Name resolution ("parse, look up, 'no X is loaded (02.54)'") is hand-rolled about 12 times ([report](review/1-packs.md)) | done |
| 1.10 | 2 | Four recursive walkers over the wire Condition ([report](review/1-packs.md)) | done |
| 1.11 | 2 | Tool-file special cases ([report](review/1-packs.md)) | open: the project tool re-parse stays (06.4 judges sections the schema fails); the include setup, launch and code_places/code_keys remain |
| 1.12 | 2 | Wire tool and rule types repeat field groups ([report](review/1-packs.md)) | open: check's (`Selection`, typed assert parameters) and tools' (`LineRead`, `Locating`) groups done; the setup side remains |
| 1.13 | 2 | Role markers are 9 booleans ([report](review/1-packs.md)) | done |
| 1.15 | 2 | One trust mode stored twice ([report](review/1-packs.md)) | done |
| 1.16 | 2 | Schema error reporting parses jsonschema's English messages ([report](review/1-packs.md)) | done |
| 1.18 | 2 | Small repetitions ([report](review/1-packs.md)) | open: the section, ecosystem and template helpers are one each; eco.rs tuples and the DESKTOP_LITTER copy remain |
| 1.19 | 2 | Catalog API shape ([report](review/1-packs.md)) | open: data(&str) serves forge-check; the nine get/iter pairs and decidable remain |
| 1.20 | 2 | Smaller one-off rules worth a look ([report](review/1-packs.md)) | rejected: the run timeout default is in the spec (04, 08.6); the test and unmet exemptions are spec rules, each stated once |
| 2.7 | 2 | Which KeyOps compare with the base is listed twice, and one enum carries two kinds ([report](review/2-check.md)) | done: `KeyCheck` is `Compare(Comparison)` or `Require(Requirement)`; `Enforcement::compares_with_base` replaces `base_relative` |
| 2.14 | 2 | `catalog.data(name)` exists but is re-implemented eight times ([report](review/2-check.md)) | done: every lookup is `catalog.data(name)` |
| 2.16 | 2 | `keys` parameters are one flat bag of about 30 options ([report](review/2-check.md)) | done: each operation carries its own parameters; a parameter its operation does not take is a load error (spec 04 keys table) |
| 2.17 | 2 | "Which action a run job runs" is selected in five places, two different ways ([report](review/2-check.md)) | done: `RunCheck::files_action`, `ActionMode::action`, `RunCheck::actions`, `Fix::actions`, `Rule::actions` |
| 2.22 | 2 | Linked grammars are listed twice ([report](review/2-check.md)) | rejected: code cannot read a dependency's Cargo features; the only single list would be a build script or probing a grammar (which panics when unlinked), more code than the four-entry list beside its comment |
| 2.23 | 2 | Confirms the known untyped-`Section` theme ([report](review/2-check.md)) | open |
| 3.3 | 2 | The reader's "report" part is written twice: `ReaderSpec` and `AuditReport` ([report](review/3-tools-capabilities-launcher.md)) | done: one `LineRead` (format, json, lines, severity) flattened into `Reader` and `AuditReport` (model/tool_reader.rs, tool_audit.rs); `read_items` takes it |
| 3.5 | 2 | "Where code X lives in the tool's config" is spelled three ways ([report](review/3-tools-capabilities-launcher.md)) | done: `config.off` was already gone; `config.options_at` moved into the `audit.effective.at` entry as `options` (06.146), so one entry places a code and its options with one set of groups (oxlint's `next(…)` codes now get their own options pointer) |
| 3.10 | 2 | Stringly typed fields, presence-only fields and silent defaults (adds to the first pass's `Section(Value)`) ([report](review/3-tools-capabilities-launcher.md)) | done for tool sections: word enums, `bool` flags for presence fields, regexes compiled at load (`Pattern`), defaults in the type (`Exit`, `VersionRead`, `SeverityMap`) |
| 3.12 | 2 | serve.rs: its own glob, path inference, a one-off version condition, and the only section typed late ([report](review/3-tools-capabilities-launcher.md)) | done: `Tool.serve` is the typed `Serve` (model/tool_serve.rs: types, lsp, mcp; test files a text/json sum type) borrowed by forge-services (hub, mcp, types config), forge-app (servers, pack, status), forge-hooks and forge-check; type-service code gets the typed `TypesServer` (forge-sdk re-exports it); `Resolution::candidates`, the `text`/`strings` JSON helpers and the 06.125 range parsing go (`TypesServe::server_for`, `Majors`); fingerprints cover the tool file's hash (06.121 says so); `ResolvedTool.install` records the pin install holding the executable, `install_dir` guessing goes. Left: `PackageVersion` keeps its majors form (the pack format writes majors, a `VersionRange` would change it for no gain) |
| 3.17 | 2 | `format` is a reserved operation name checked inside the generic spec parser ([report](review/3-tools-capabilities-launcher.md)) | done: an operation says `formats: true`; the loader checks it (stdin, one file, one per tool, 06.148); `format_op(tool)` finds it |
| 4.1 | 2 | Ecosystem `installed`/`environment`/`install` and tool `serve` sections are parsed from raw JSON in about 10 places, with different defaults ([report](review/4-app-hooks.md)) | done for the ecosystem sections (installed, environment, install typed in forge-packs model/environment.rs; FactsUnits, ProjectServers, pack test and base_tree borrow them); tool `serve` is the tools group's (3.12) |
| 4.2 | 2 | "Active", "asks types", "type units" and "tools an enforcement calls" are each recomputed with different predicates ([report](review/4-app-hooks.md)) | done: `Enforcement::tools()`, `asks_types(served)`, `needs()`, `when()`, `Action::tools()`; `Plan::type_units(only)` replaces servers.rs' and cache.rs' copies; `PlannedRule/PlannedPolicy::is_active()` and `EnforcementHere::in_effect()/codes_on()` replace the placement and effect predicates; pipeline's `enforcement_tools`, cache's `called_tools`, desired's walks gone. "Binds" stays `binding.audience()` (a different question from "active") |
| 4.5 | 2 | Server tools are classified again at every use ([report](review/4-app-hooks.md)) | done: `Ctx::server_tool` classifies a server's tool once per call site, `Ctx::snapshotted` is the one predicate (pre.rs, events.rs) |
| 4.13 | 2 | Reading an item's file from its provenance is copied three times ([report](review/4-app-hooks.md)) | done: `FileRef::read` (forge-packs source.rs); status.rs and pack dump call it (the third copy was gone) |
| 6.13 | 2 | Model types copied as wire types, and booleans dressed as two-variant enums (confirms the first pass) ([report](review/6-guard-apply-services.md)) | done: forge-packs two-variant enums are bools (stand_in, configured, rest, strict, replaces, code places) except Scope::scratch; command models, matchers and behaviours are forge-packs types (model::command, model::guard) read straight from the file, forge-guard's wire copies gone; Presence, Target, ExecTrait, ModelTrait, Alone, FedInput, PipeRuns, Decided, Preload and Weigh are bools |
| 6.16 | 2 | A behaviour without `count` takes a special path ([report](review/6-guard-apply-services.md)) | done: no `count` with `decides` is read as one kind counting the `decides` calls with limit 1; Decides::AnyCounted is `decides: None`, Class::Decided and its arms are gone |
| 6.17 | 2 | `GuardTest` is a product of two optionals spelled as three variants ([report](review/6-guard-apply-services.md)) | done |
| 7.5 | 2 | Plan building repeats one placement pipeline per item kind; item enumeration repeats again in inputs.rs ([report](review/7-core-model-build.md)) | done for plan building: one `Placer::placements` over `Item`s (binding, place, replacements, replace) for rules+policies, capabilities, setups; inputs.rs's walk and activation's judge-within remain |
| 7.8 | 2 | Silent fallbacks where globs and declarations are recompiled from strings ([report](review/7-core-model-build.md)) | done in part: plan.rs anchored glob (B.9), roles.rs `compiled` is a Glob (a bad config glob is a note), roles each-file glob notes, facts.rs `unwrap_or_default` gone (Roles::compute cannot fail); remain: inputs.rs `from_globs` and deps.rs manifest globs (DepSource.files strings, read by forge-check too) |
| 7.11 | 2 | Enforcement-kind branching in the plan (confirms the known `Enforcement::` matching issue) ([report](review/7-core-model-build.md)) | done: `Enforcement::step()` (Step moved to forge-packs), `tool_check()`, `run()`, `keys()`, `stand_in()`, `kind()`, `base()`, `reads_roles()`; the plan's `asks_types`, stand-in and `effect` no longer match kinds. `Enforcement::` variants are matched outside forge-packs only in forge-check run.rs (the job dispatch) |
| 7.12 | 2 | "Format chosen by which key is present": three shapes for one idea ([report](review/7-core-model-build.md)) | done: one DataFormat with one parse; doc.rs Format and kv_lines gone; role config sources, nearest and unit members are `{file, format, key}` |
| 7.15 | 2 | env.rs: several near-identical two-state enums ([report](review/7-core-model-build.md)) | done |
| 2.1 | 3 | Three copies of the "change view": read a file now, at the base, changed or created ([report](review/2-check.md)) | done: one Change (forge-sdk) and Coverage reads (text_at_base, existed, created); functions/mod.rs Moments (agent A) still has its own copy |
| 2.2 | 3 | A unit's dependencies are read three times, with different semantics ([report](review/2-check.md)) | done |
| 2.3 | 3 | Config documents are parsed and walked by four implementations, and the format names diverge in meaning ([report](review/2-check.md)) | done |
| 2.4 | 3 | Placeholder substitution is written about eight times ([report](review/2-check.md)) | done: forge-core template.rs; left: forge-tools config fill_pointer (agent C), forge-app servers/audit/pack and forge-apply setup/commit (agent B) |
| 2.5 | 3 | File-list matching is written seven ways, though forge-packs already has a typed `FilePatterns` ([report](review/2-check.md)) | done: forge-core Globs; fix when_changed through matches_patterns; left: exec/files/sets.rs re-parse (agent A) |
| 2.8 | 3 | Comparing with the base tree is done twice; attribution is spread over six functions ([report](review/2-check.md)) | done |
| 2.9 | 3 | The grep and ast-grep executors share an identical driver ([report](review/2-check.md)) | done |
| 2.15 | 3 | Ad hoc version parsing next to `forge_core::version` ([report](review/2-check.md)) | done |
| 2.18 | 3 | `Fixes::Needed` blocking is done twice ([report](review/2-check.md)) | done |
| 2.19 | 3 | Smaller duplications in `change.rs` and `locks.rs` ([report](review/2-check.md)) | done; locks.rs changed_lines (agent A) should use forge_core::lines |
| 2.20 | 3 | Confirms the known "three thread pools" theme ([report](review/2-check.md)) | done |
| 3.2 | 3 | `{name}` templates are filled by at least 6 implementations in scope, with different semantics ([report](review/3-tools-capabilities-launcher.md)) | done (with 2.4) |
| 3.4 | 3 | config/mod.rs: the same setup step 6 times, a per-directory loop twice, and tables that are always TOML ([report](review/3-tools-capabilities-launcher.md)) | done |
| 3.6 | 3 | resolve.rs: a mechanism repeated three times and an exception bolted on ([report](review/3-tools-capabilities-launcher.md)) | open |
| 3.7 | 3 | Provisioning: hidden global state, stringly typed kinds, duplicated messages, and policy structs nobody sets ([report](review/3-tools-capabilities-launcher.md)) | done |
| 3.8 | 3 | A pinned release is downloaded and installed twice, and "exact version" is represented twice ([report](review/3-tools-capabilities-launcher.md)) | done |
| 3.9 | 3 | Two line-pattern languages for reading plain output ([report](review/3-tools-capabilities-launcher.md)) | open |
| 3.11 | 3 | JSON is edited by two engines in the same module ([report](review/3-tools-capabilities-launcher.md)) | done |
| 4.23 | 3 | Two path normalisers in the hooks ([report](review/4-app-hooks.md)) | done |
| 5.1 | 3 | Dependency manifests are re-read in three extensions, duplicating ecosystem data and code (≈ 200 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done in part: the action request carries the unit's dependencies; compose advice and pytest settings read them; new-deps still reads manifests (it needs base-side declarations, raw specs and private-index sources the request lacks), open |
| 5.2 | 3 | Extensions walk the repository even though the request already lists the unit's files (≈ 90 lines saved, and one exclusion policy fewer) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.3 | 3 | The two type services duplicate one LSP type-server skeleton (≈ 250-300 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.4 | 3 | `Server.tsserver: bool` switches every method of the TypeScript server ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.9 | 3 | "The lines the change added" is computed three ways (≈ 30 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.14 | 3 | "The nearest X at or above a directory" is written four times (≈ 25 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.15 | 3 | Path normalisation is copied three times next to forge-core's (≈ 35 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.16 | 3 | A third repository walk inside the TypeScript type service ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.17 | 3 | Two YAML stacks, two TOML readers, and two add-only TOML editors (≈ 40 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | done |
| 5.18 | 3 | Registration boilerplate (≈ 120 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.20 | 3 | Small asymmetries between the two write-deps functions ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 6.1 | 3 | forge-guard parses command options about nine times, by rules that differ slightly ([report](review/6-guard-apply-services.md)) | done: one tokenizer (forge-guard line/args.rs) over one vocabulary; wrapper, shell and stdin options are classes of the command's options; named/joined and the eight walkers' own loops gone |
| 6.2 | 3 | "What else runs" is six separate model mechanisms, each with its own path in `emit` ([report](review/6-guard-apply-services.md)) | done (domain): one `Runs` list (script/split option, input, arguments, between markers) walked by one loop in `emit`; the YAML format is unchanged (its wire is forge-packs', step 2) |
| 6.5 | 3 | forge-apply: five artifact kinds, each with its own parallel copy of every concept ([report](review/6-guard-apply-services.md)) | open |
| 6.6 | 3 | record.rs: TOML written by hand, beside wire structs that re-implement `deny_unknown_fields` ([report](review/6-guard-apply-services.md)) | done |
| 6.7 | 3 | Setup file edits are written per format, two to three times, and YAML is edited by hand in four places ([report](review/6-guard-apply-services.md)) | done in part: one file_edit for the toml/json/yaml/ini steps, write_action without the NoRunner fake; one Edit step by file format needs a setup schema change in the setup-actions agent's files, open |
| 6.8 | 3 | forge-services: one lifecycle, driven four different ways ([report](review/6-guard-apply-services.md)) | done |
| 6.9 | 3 | forge-services: the supervised child relay is written three times ([report](review/6-guard-apply-services.md)) | done |
| 6.14 | 3 | Paths are resolved four ways, with two normalizers ([report](review/6-guard-apply-services.md)) | done |
| 6.19 | 3 | forge-apply: small duplications and pass-throughs ([report](review/6-guard-apply-services.md)) | open |
| 6.21 | 3 | forge-guard: small duplications ([report](review/6-guard-apply-services.md)) | done: one `installs` iterator, one pipeline-stage walk |
| 7.1 | 3 | Two readers of "a config file as a value" that disagree on what the same format names mean ([report](review/7-core-model-build.md)) | done |
| 7.2 | 3 | Reading a manifest's dependencies is implemented twice (model and check) ([report](review/7-core-model-build.md)) | done |
| 7.9 | 3 | Glob concepts duplicated across layers ([report](review/7-core-model-build.md)) | done |
| 7.13 | 3 | Small duplications inside eval and activation ([report](review/7-core-model-build.md)) | done (Env/LocalFile Moment::Run point left: the review was unsure) |
| 7.14 | 3 | World ports only half enforced ([report](review/7-core-model-build.md)) | done |
| 2.13 | 4 | Two lists of "Forge's own files" that disagree, with Claude Code paths hard-coded ([report](review/2-check.md)) | open |
| 2.21 | 4 | `Hold` for `forge pack test` lives in forge-check ([report](review/2-check.md)) | done: the signals port is forge-core `world::interrupt` (`Guard` for a commit run, `Hold` for pack test); forge-check only starts a `Guard` on a commit run and no longer depends on signal-hook |
| 3.13 | 4 | Forge's own program identity is scattered, and `is_forge` lives in the wrong crate ([report](review/3-tools-capabilities-launcher.md)) | open |
| 3.14 | 4 | Capabilities: the disclosure text repeats the trigger data in Rust, and the reviewer name appears 3 times ([report](review/3-tools-capabilities-launcher.md)) | open |
| 4.3 | 4 | The reviewer is a hard-wired one-off threaded through both crates ([report](review/4-app-hooks.md)) | open |
| 4.4 | 4 | Ask-to-reviewer routing is written twice ([report](review/4-app-hooks.md)) | open |
| 4.6 | 4 | The list of commands the agent may run exists three times, and the copies disagree (verified) ([report](review/4-app-hooks.md)) | open |
| 4.7 | 4 | `apply` handles proposals through two parallel mechanisms, and fixes up forge-apply's output ([report](review/4-app-hooks.md)) | open: partly done: the commit-check proposals are one arm; the 05.90 "setup decided off" lookup is one `Loaded::setup_off`. The two proposal mechanisms (change-set proposals and `SetupProposal`) remain: one proposal type in forge-apply is not done |
| 4.8 | 4 | Report sections: "one table" is in fact six parallel switches ([report](review/4-app-hooks.md)) | open |
| 4.9 | 4 | Enum-to-word tables for types owned elsewhere live in the use cases ([report](review/4-app-hooks.md)) | open: partly done: pack test uses forge-tools' `audit::Expect` (its word by strum) instead of `"match"`/`"no_match"` strings. The report's word tables remain |
| 4.10 | 4 | Pack test's glob-to-path guesser is deletable ([report](review/4-app-hooks.md)) | done: `case_path`, `fill`, `alternatives`, `first_alternative`, `fill_inner` removed; the audit names a test's file with its case's own extension, else the language's `example` |
| 4.11 | 4 | Pack test judges a case along two paths, through a back door into the audits ([report](review/4-app-hooks.md)) | open: partly done (the `effective: bool` flag of `Auditor::runs` is gone: `unit` asks `effective` itself). A rule of `tool` enforcements alone is still judged through `audit::case_hits`: forge-check runs a tool only from the rules that run it, so one judging path needs forge-check to run a lone rule's tool on a turn-end request (run.rs, being reshaped by another agent) and a 04.84/06.109 decision |
| 4.12 | 4 | Pack test re-implements apply's tool layering ([report](review/4-app-hooks.md)) | done: forge-apply `desired::tool_configs(plan, rule, specs, actual)` gives the rule's layers and includes as `build` makes them (the tools module takes a rule filter); pack test writes those |
| 4.14 | 4 | Two implementations each of `Surroundings` and `ToolsHere`, and they disagree ([report](review/4-app-hooks.md)) | open: `is_executable`/`exists` have one implementation (forge-guard's defaults; pack test uses them). The hooks' `Around` still overrides them with the same code and keeps its own role lookups: left for the forge-hooks merge (D.10) |
| 4.15 | 4 | Setup copies: confirming the known finding, with counts ([report](review/4-app-hooks.md)) | open: partly done: `forge check` and pack test build the pipeline once, through `check::checking`; capability.rs, analysis.rs, servers.rs and the hooks still each build it |
| 4.16 | 4 | Finding a unit by directory is re-implemented in each place ([report](review/4-app-hooks.md)) | done: forge-model `Units::owning(dir)` and `Units::parent(id)` replace `AppSetupRunner::unit`'s, `ProjectServers::unit_id` and wiring's `parent_unit`; the unit's package manager and its ecosystem are found once (`AppSetupRunner::manager`). `ProjectServers::up` stays: it walks directories, not units (an environment can sit in a directory that is no unit) |
| 4.17 | 4 | Service plumbing is repeated, and the server inventory is computed twice by different rules ([report](review/4-app-hooks.md)) | open: partly done: `Starter::of(world, forge)` (forge-services) replaces the three literals; status lists the type services of `plan.type_units`, the units `forge check` starts them for. The `Resolution` plumbing of `types`/`hub`/`mcp` stays (its closures borrow per call) |
| 4.18 | 4 | Decision code reads the store directly ([report](review/4-app-hooks.md)) | open |
| 4.19 | 4 | The user level is a special case threaded through the code, partly redundantly ([report](review/4-app-hooks.md)) | open |
| 4.20 | 4 | Hooks parse forge-apply's norms-file format ([report](review/4-app-hooks.md)) | open |
| 4.21 | 4 | Small items: dead code, stringly logic, one-offs ([report](review/4-app-hooks.md)) | open |
| 4.22 | 4 | User-level state paths are built by hand in the hooks ([report](review/4-app-hooks.md)) | open |
| 4.24 | 4 | Two verdict sources are bolted onto the guard's verdicts in the hooks ([report](review/4-app-hooks.md)) | open |
| 5.19 | 4 | CLI: `forge internal` overloads one namespace with fallbacks ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 6.11 | 4 | Claude Code host knowledge is scattered over four crates ([report](review/6-guard-apply-services.md)) | open |
| 2.6 | 5 | Branches on trigger or phase outside the two tables ([report](review/2-check.md)) | open |
| 2.10 | 5 | The `files` form and parts of fix and grep are piles of one-pack options ([report](review/2-check.md)) | open |
| 2.11 | 5 | Engine functions hold domain content, and their request is a special path ([report](review/2-check.md)) | open |
| 3.16 | 5 | Smaller special cases ([report](review/3-tools-capabilities-launcher.md)) | open |
| 5.5 | 5 | File kinds are chosen by hardcoded extensions, directory names and regexes instead of roles ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.6 | 5 | Tool config places are hardcoded in code (copying tool files' `config.locations`), and INI reading is re-implemented (≈ 80 lines saved) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.7 | 5 | `ActionRequest` and `SetupRequest` diverge, and each gap is worked around by a special case ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.8 | 5 | Tool output is parsed or matched by hand despite the reader protocol ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.10 | 5 | Each extension decides its own mode for the whole project and for triggers (≈ 25 lines saved; and the facts become visible in pack data) ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 5.13 | 5 | Language- and tool-specific helpers live in the language-neutral SDK ([report](review/5-extensions-ecosystems-sdk-cli.md)) | open |
| 6.3 | 5 | Package-ecosystem knowledge is written in Rust in the engine deciders ([report](review/6-guard-apply-services.md)) | open |
| 6.10 | 5 | The tsserver protocol is hardcoded in forge-services ([report](review/6-guard-apply-services.md)) | done |
| 6.15 | 5 | Git's own pre-commit hook is the special case beside the data-driven hook managers ([report](review/6-guard-apply-services.md)) | open |
| 6.18 | 5 | `PermissionCall::Other`'s argument is always `None` ([report](review/6-guard-apply-services.md)) | open |
| 6.22 | 5 | An `unless` exception and a dependency for one call ([report](review/6-guard-apply-services.md)) | open |
| 7.3 | 5 | The role "config part" language has grown one knob per tool (roles.rs, ~610 lines) ([report](review/7-core-model-build.md)) | open |
| 7.4 | 5 | A package manager's "pin" runs as a parallel track beside dependencies ([report](review/7-core-model-build.md)) | open |
| 7.10 | 5 | Hidden-name exception for language globs (plan.rs:235-239, "R205") ([report](review/7-core-model-build.md)) | open |
| 7.18 | 5 | Minor ([report](review/7-core-model-build.md)) | open |
| 8.1 | 6 | Load refusals run one sandbox per refusal through the whole binary (≈123 calls) ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.2 | 6 | The shell/command parser is tested one hook process per command line ([report](review/8-tests-harness-s02-s05.md)) | done: the guard and s04_96 line tables are rstest cases on `Guard::decide` in crates/forge-guard/tests/guard.rs; one hook call per behaviour stays |
| 8.3 | 6 | `cargo t` re-implements nextest's CLI parsing, and its `packs` test is a substring match that misfires ([report](review/8-tests-harness-s02-s05.md)) | done: with L.13 |
| 8.4 | 6 | The sandboxed command is built 7 times in the harness ([report](review/8-tests-harness-s02-s05.md)) | done: `Project::program(path)` returns the one builder (`Forge`); git, bun, tar, sh, run_program and hooks use it |
| 8.6 | 6 | Two assertion vocabularies: the harness, and a second harness in `s02_packs/support.rs` (plus overlaps) ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.7 | 6 | Helpers redefined across test modules ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.8 | 6 | The harness accepts outcomes the product never prints ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.9 | 6 | `packs` binary: a duplicate smoke test and the special case it needs; two sources for trial names ([report](review/8-tests-harness-s02-s05.md)) | done: duplicate smoke test and its exception gone; `trial_name` is the one name source, kinds read from the dump |
| 8.10 | 6 | Engine tests coupled to bundled pack content, and the setups that work around it ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.11 | 6 | (Engine, seen through the tests; unsure) code references are scoped two different ways ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.12 | 6 | Tests and harness depend on external services ([report](review/8-tests-harness-s02-s05.md)) | done (release, Python, PyPI and npm downloads go through the harness mirror; Bun from its cache; the pin parsers left as they are) |
| 8.13 | 6 | Polling and reading code repeated across process, terminal, serve and files ([report](review/8-tests-harness-s02-s05.md)) | done: `process::poll`, `pump`, `drain` shared by process, terminal and files; one FINISH_SECS |
| 8.14 | 6 | Two loopback HTTP servers ([report](review/8-tests-harness-s02-s05.md)) | done |
| 8.15 | 6 | The per-kind file layout is written twice ([report](review/8-tests-harness-s02-s05.md)) | done: Project items written through `Pack` (`write_items` into `.forge/`) |
| 8.16 | 6 | Special setup in s02_65 re-implements `Project::cold` ([report](review/8-tests-harness-s02-s05.md)) | done: uses `Project::cold` |
| 8.17 | 6 | Selector tests hardcode what the harness can read ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.18 | 6 | `session.rs::matcher_matches` tolerates an invalid matcher ([report](review/8-tests-harness-s02-s05.md)) | done: an invalid matcher panics |
| 8.19 | 6 | (Unsure) `yaml.rs`'s emitter ([report](review/8-tests-harness-s02-s05.md)) | open |
| 8.20 | 6 | (Minor) architecture lints in the behaviour binary ([report](review/8-tests-harness-s02-s05.md)) | rejected: its own finding says no action; one lint (crates_depend_down_the_layers_only) is left and moving it adds a target |
| 8.21 | 6 | Engine special cases the tests pin down (out of scope; for the engine reviewers) ([report](review/8-tests-harness-s02-s05.md)) | open |
| 9.1 | 6 | Two test vocabularies for one concept, shared by importing one chapter's `support` into another ([report](review/9-tests-s06-s12.md)) | open |
| 9.2 | 6 | Helpers redefined across modules, often while the fixture crate already has them ([report](review/9-tests-s06-s12.md)) | open |
| 9.3 | 6 | The same fixture data defined several times ([report](review/9-tests-s06-s12.md)) | open |
| 9.4 | 6 | Tests coupled to which bundled packs exist and what they contain (special-case setup) ([report](review/9-tests-s06-s12.md)) | open |
| 9.5 | 6 | Network dependence: tool downloads from third-party hosts on every run ([report](review/9-tests-s06-s12.md)) | done |
| 9.6 | 6 | Tests that branch on the environment or on time ([report](review/9-tests-s06-s12.md)) | open |
| 9.7 | 6 | Special cases in the product, made visible by these tests (outside my scope; for the other reviewers) ([report](review/9-tests-s06-s12.md)) | open |
| 9.8 | 6 | Leftovers from splitting modules, dead helpers and a rename layer ([report](review/9-tests-s06-s12.md)) | done |
| 9.9 | 6 | Two conventions for multi-case behaviours ([report](review/9-tests-s06-s12.md)) | open |
| 9.10 | 6 | Pure logic driven through a full project and binary ([report](review/9-tests-s06-s12.md)) | open |
