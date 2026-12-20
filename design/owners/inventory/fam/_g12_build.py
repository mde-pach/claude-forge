import json,collections
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/'
rows=json.load(open(B+'_g12_rows.json'))
st=json.load(open(B+'_g12_spec_text.json'))
text=st['text']
def loc(i): return text.get(i,('spec/?',''))[0].replace('','')
def at(i):
    t=text.get(i)
    return f"spec/{t[0]} ({i})" if t else f"spec ({i})"
spec={r['item']:r for r in rows if r['_src'].startswith('p1/s27.jsonl')}
d28=[r for r in rows if r['_src'].startswith('p1/d28.jsonl')]
finds=[r for r in rows if 'findings' in r['_src']]

ENF_SPEC="Keep the behaviour in the chapter that owns the topic; other chapters cite the item number only (no restated rule text). CI: a spec lint (scripts/ci) that flags an item whose text restates a cited item (shared n-gram ratio over a threshold) and checks every cited item number exists."
def sm(concept,owner_now,owner_should,items,diffs):
    return {"concept":concept,"owner_now":owner_now,"owner_should":owner_should,
            "implementations":[at(i) for i in items],"differences":diffs,"enforce":ENF_SPEC,"family":"spec"}

multi=[]
def dm(concept,owner_now,owner_should,impls,diffs,enforce,family="docs-ci"):
    multi.append({"concept":concept,"owner_now":owner_now,"owner_should":owner_should,"implementations":impls,"differences":diffs,"enforce":enforce,"family":family})

# ---------------- docs-ci concepts with several implementations ----------------
dm("crate layer map (which crate sits in which layer, and which edges are allowed)","ARCHITECTURE.md:36-58 (prose table), enforced by crates/forge-tests/tests/forge/main.rs:31",
   "one machine-readable map (e.g. a [workspace.metadata.layers] table in Cargo.toml) read by the suite test and rendered into ARCHITECTURE.md",
   ["ARCHITECTURE.md:38","crates/forge-tests/tests/forge/main.rs:34 (MAP)","scripts/codemap/cargo.py:30 (layers: computed from depth)","docs/src/content/docs/contributing/internals.mdx:29"],
   ["forge-check -> forge-tools: ARCHITECTURE ('lower layers only') forbids it; main.rs MAP allows it (same layer, listed earlier); codemap computes forge-check one layer above forge-tools",
    "forge-launcher: ARCHITECTURE layer '—'; main.rs MAP layer 1; codemap layer 1 (depends on forge-core)",
    "forge-hooks: in main.rs MAP at layer 5, no such crate exists; absent from ARCHITECTURE",
    "forge-tests: ARCHITECTURE '—'; MAP 7",
    "internals.mdx: forge-core ports include 'files'; forge-services 'type service (with its relayed LSP clients)' vs ARCHITECTURE 'the LSP hub'; forge-app row adds 'the Claude Code adapter'"],
   "Move the map into Cargo.toml workspace metadata; main.rs reads it instead of a const; ARCHITECTURE/internals.mdx table generated or replaced by a link; CI fails when internals.mdx restates it.")
dm("dependencies of a crate manifest","none (two readers)","scripts/codemap/cargo.py crate_dependencies (reads [target.*] too); architecture.py imports it",
   ["scripts/ci/architecture.py:64 (unused_dependencies)","scripts/codemap/cargo.py:19 (crate_dependencies)","crates/forge-tests/tests/forge/main.rs:63 (cargo metadata)"],
   ["crates/forge-cli/Cargo.toml [target.'cfg(unix)'.dependencies] rustix: cargo.py and cargo metadata list it; architecture.py never sees it, so an unused target dependency is never reported"],
   "architecture.py imports crate_dependencies from scripts/codemap (or both use `cargo metadata`); delete the local table walk.")
dm("pack file kind of a pack path (reserved kind directories)","crates/forge-packs/src/load/layout.rs:13 (RESERVED, ItemKind)",
   "forge-packs (layout.rs); scripts and docs read the kinds from `forge pack dump`/the schemas directory",
   ["crates/forge-packs/src/load/layout.rs:13","scripts/ci/schema_usage.py:13 (KINDS)","scripts/codemap/areas.py:10 (PACK_KINDS)","docs/src/pages/reference/schemas.astro:8 (TITLE)","docs/src/lib/types.ts (DumpPack)","docs/src/content/docs/contributing/writing-packs.mdx (layout)"],
   ["packs/python/catalogues/<x>.yaml: layout.rs -> Catalogue; schema_usage -> 'catalogue'; codemap areas.py -> part 'other' (PACK_KINDS lacks catalogues, has 'extensions' which is not a reserved directory)",
    "schema name 'catalogue': schemas.astro TITLE has no row, page shows bare 'catalogue' instead of 'catalogues/<name>.yaml'"],
   "Emit the kind table (dir -> kind -> schema title) in the generated schemas/ index; scripts and docs read it; CI check that schemas/*.schema.json names equal the TITLE keys.")
dm("YAML 1.2 scalar resolution of pack files","crates/forge-core/src/yaml.rs:295 (resolve_plain)","forge-core yaml.rs; schema_usage.py should read packs through `forge pack dump` JSON instead of PyYAML",
   ["crates/forge-core/src/yaml.rs:295","scripts/ci/schema_usage.py:110 (yaml_loader on PyYAML SafeLoader)"],
   ["`0o17`: forge-core -> 15; PyYAML -> string '0o17'","`0755`: forge-core (1.2 core) -> 755; PyYAML 1.1 -> 493","`.inf`: forge-core -> null; PyYAML -> float inf","`2024-01-01`: forge-core -> string; PyYAML -> datetime.date","duplicate key/anchor: forge-core refuses; PyYAML accepts (last wins)"],
   "schema_usage.py reads `claude-forge pack dump --json` (already the docs' input) and drops PyYAML.")
dm("enclosing function of a source line","none","scripts/codemap rust_items (brace-matched spans), imported by qlty_gate.py",
   ["scripts/ci/qlty_gate.py:21 (enclosing_function: nearest definition line above)","scripts/codemap/rust_items.py (function spans by brace matching)"],
   ["a smell on a `const` or `impl` line after `fn a() {}` ends: qlty_gate names `a`; codemap gives no enclosing function","a line inside a closure in fn b nested after struct S: regex picks the nearest of `fn`/`struct` lines above (may be `S`), codemap gives `b`"],
   "qlty_gate imports codemap's span finder; delete DEFINITION regex.")
dm("product vs test Rust file","none","scripts/codemap/rust.py role (knows cfg(test), -tests crate); architecture.py uses it",
   ["scripts/ci/architecture.py:24 (rust_files)","scripts/codemap/rust.py:41 (role)"],
   ["crates/forge-core/src/failure.rs #[cfg(test)] module: architecture.py counts it as product (criteria apply); codemap role -> test-support"],
   "One classifier in scripts/codemap imported by scripts/ci.")
dm("norms file name of a pack","crates/forge-apply/src/desired/norms.rs:21 (stem) + SET_HASH suffix","forge-apply; `pack dump` (or the docs data step) carries each pack's norms file stem",
   ["crates/forge-apply/src/desired/norms.rs:21","docs/src/pages/packs/[...id].astro:46","crates/forge-tests/tests/forge/s05_norms_capabilities_setups/norms.rs:11 (test oracle)"],
   ["pack active only in a narrower unit set: forge-apply writes `forge-<id>-<8 hex>.md` (05.3); docs page always shows `.claude/rules/forge-<id>.md`; a norms file in a unit's own directory is not shown at all"],
   "Docs read the name from dump data; no format string for it outside forge-apply.")
dm("parent and children of a pack","crates/forge-packs/src/load/packs.rs (nesting)","forge-packs; dump carries parent/children",
   ["crates/forge-packs/src/load/packs.rs","docs/src/lib/data.ts:35 (parentOf by last '/')"],
   ["none today (pack id = directory path, 02.2); drift only"],
   "pack dump emits parent; data.ts reads it.")
dm("default severity of a rule","forge-packs rule loader (04.14: absent severity = error)","forge-packs; dump emits the resolved severity",
   ["forge-packs rule load (default error)","docs/src/pages/packs/rules.astro:18","docs/src/pages/packs/rules/[...id].astro:28","docs/src/pages/packs/[...id].astro:78"],
   ["none today; drift (three docs copies of 'error')"],
   "pack dump emits resolved severity; docs pages print it unconditionally.")
dm("pack level","spec 02.17 (every pack is a project's); pack schema has no `level`","forge-packs schema (no level); docs delete the field",
   ["spec/02-packs.md (02.17)","docs/src/content/docs/contributing/writing-packs.mdx:80","docs/src/lib/types.ts:34,113","docs/src/lib/data.ts:44","docs/src/pages/packs/[...id].astro:59","docs/src/content/docs/guide/user-level.mdx"],
   ["pack.yaml with `level: user`: writing-packs.mdx says root packs may set it; loader refuses an unknown field (load issue); data.ts derives level 'project' always; [...id].astro user branch is dead"],
   "Docs types generated from schemas/pack.schema.json (no hand-written Manifest type).")
dm("what `forge pack test` runs","crates/forge-app/src/pack/test.rs:87 (rules, policies, catalogues)","spec 11 command table + forge-app pack/test.rs; other places cite",
   ["spec/02-packs.md (02.62)","spec/05-norms-capabilities-setups.md (05.106)","spec/11-outputs-and-cli.md (Commands)","crates/forge-app/src/pack/test.rs:87","docs/src/content/docs/contributing/writing-packs.mdx:135","crates/forge-tests/Cargo.toml:29 (description)"],
   ["catalogue with cases: code and spec 11/05.106 run them; 02.62 says rule and policy only; writing-packs.mdx and forge-tests Cargo description say 'capability' (capabilities have no cases, 02.63/05.62)"],
   "One spec item (02.62) listing all three kinds; docs link to it; description fixed.", family="spec")
dm("pass of a test case","crates/forge-app/src/pack/judge.rs:287 (no_match: errors == 0)","spec 04.84 (owner of judging); 02.64 cites",
   ["spec/02-packs.md (02.64)","spec/04-rules-and-policies.md (04.84)","crates/forge-app/src/pack/judge.rs:287"],
   ["no_match case of an error rule whose reader classifies a candidate as advice: code and 04.84 pass (no error); 02.64 ('no_match case none') fails"],
   ENF_SPEC, family="spec")
dm("rule test requirement","spec 04.82 + forge-packs load check","spec 04.82",
   ["spec/04-rules-and-policies.md (04.82)","spec/02-packs.md (02.60)","docs/src/content/docs/contributing/rules.mdx","docs/src/content/docs/contributing/writing-packs.mdx:142"],
   ["rule made only of tool enforcements without settings and no tests: 04.82 and rules.mdx accept it; 02.60 ('a rule without tests is a load issue') and writing-packs.mdx ('a rule without tests is an issue') refuse it"],
   "Docs cite 04.82 instead of restating; 02.60 drops the clause.")
dm("run policy table (budgets, advice, fixes, downloads per trigger)","spec/08-runs.md (08.6), forge-check RunPolicy","forge-check RunPolicy (code) + spec 08.6",
   ["spec/08-runs.md (08.6)","docs/src/content/docs/lifecycle/index.mdx:30","docs/src/content/docs/lifecycle/commit-ci.mdx:50","docs/src/content/docs/lifecycle/stop.mdx"],
   ["full-report ratchet: 08.6 'not applicable'; commit-ci.mdx 'matches listed as advice'"],
   "Docs render the spec table (as the spec pages already do) instead of copies; or link.")
dm("capability gates","crates/forge-capabilities/src/gates.rs (active) + selector (relevant)","spec 05 Definitions + forge-capabilities gates.rs",
   ["spec/05-norms-capabilities-setups.md (Definitions: Gates)","spec/01-principles.md (glossary: Gate, Available, Candidate)","docs/src/content/docs/guide/capabilities.mdx:13","crates/forge-capabilities/Cargo.toml:3","crates/forge-capabilities/src/gates.rs"],
   ["capability whose tool is not installed: glossary (three gates incl. available) keeps it from the selector; 05 and gates.rs make it a candidate; docs heading says three gates over a two-row table; Cargo description 'three gates' and 'capability tests'"],
   "Glossary entries link to the chapter definition only; docs and crate description cite 05.", family="spec")
dm("agent refusal exceptions (commands an agent may run)","crates/forge-app/src/check.rs (refusal) per spec 11.30","forge-app/forge-cli command table (one list) rendered into the CLI reference",
   ["spec/11-outputs-and-cli.md (11.30)","crates/forge-app/src/check.rs","docs/src/pages/reference/cli.astro:16"],
   ["`forge pack dump` from an agent: 11.30 exempts it; cli.astro lists it as refused (omits it from exceptions)"],
   "cli.astro reads the exemption flag from the --help/clap dump instead of a hand list.")
dm("engine data names","crates/forge-packs EngineData (schemas.rs:12): 5 names","forge-packs EngineData; spec 03.56 cites it; glossary links",
   ["crates/forge-packs/src/schemas.rs:12","spec/03-conditions-and-facts.md (03.56)","spec/01-principles.md (glossary: Engine data)","docs/src/content/docs/contributing/ecosystems-and-languages.mdx"],
   ["test-blocks: code and 03.56 list it; glossary lists four (no test-blocks)"],
   "Glossary defers to 03.56; docs page renders the list from schemas/data/.", family="spec")
dm("decider / code kind / engine function registries in docs","forge-guard deciders, forge-check functions, forge-sdk code kinds (registries)","the registries; docs generated from `pack dump`/schemas",
   ["docs/src/content/docs/contributing/policies.mdx (decider table)","docs/src/content/docs/contributing/setups-and-extensions.mdx (code kinds, engine functions)","forge-guard decider registry","forge-check/src/functions/"],
   ["none found at spot check; hand copies, drift"],
   "Docs render these tables from schema enums.")
dm("CI toolchain pins (bun, PyYAML, qlty)","none",".github/workflows/ci.yml env block (one value per tool)",
   [".github/workflows/ci.yml:87 (bun 1.4.4)",".github/workflows/ci.yml:121 (bun 1.4.2)"],
   ["test job runs bun 1.4.4, docs job 1.4.2; pip install pyyaml unpinned; qlty unpinned"],
   "One `env:` value per tool at workflow top; CI pattern check that no `bun-version:` literal appears twice.")
dm("e2e Claude Code version and default scenarios","none",".github/workflows/e2e-claude.yml inputs pass everything; run.sh requires them (no defaults)",
   [".github/workflows/e2e-claude.yml:12,16","tests/e2e-cc/run.sh:12,20"],
   ["none today (2.1.312; hooks pip internals stopgate); drift"],
   "run.sh takes the version and scenarios as required arguments; one default place.")
dm("static musl build of claude-forge","none","release.yml build job; e2e-claude.yml downloads its artifact or calls a reusable workflow",
   [".github/workflows/e2e-claude.yml:37",".github/workflows/release.yml:57,100","tests/e2e-cc/run.sh:24 (documents cargo zigbuild)"],
   ["run.sh documents cargo zigbuild; workflows use apt musl-tools + cargo build: two recipes"],
   "Reusable workflow (workflow_call) for the musl build.")
dm("install.sh with its version filled in","release.yml:156 (sed)","release workflow (one substitution); test reads the placeholder constant from one place",
   [".github/workflows/release.yml:156","crates/forge-tests/tests/forge/s12_distribution/install.rs:22","install.sh:19"],
   ["none today; placeholder text @@FORGE_VERSION@@ written in 3 files"],
   "install.sh reads FORGE_VERSION default from a single marker; test and release use the same script (e.g. scripts/release/fill-install.sh).", family="test-harness")
dm("Forge version pinned by forge.lock","crates/forge-apply/src/record.rs (Record wire, toml)","forge-apply record.rs as format owner; launcher keeps its fast path but the format (first key `forge`) is a shared const and the record writer guarantees it",
   ["crates/forge-apply/src/record.rs:160","crates/forge-launcher/src/pin.rs:89 (read_pin: first non-comment line)","crates/forge-tests/src/record.rs:54 (pin_version_at)"],
   ["forge.lock whose first key is `claude_code_min = \"2.1.295\"` then `forge = \"1.0.0\"`: record.rs reads forge 1.0.0; launcher -> NoPin error",
    "lock with no forge key (Wire.forge None): record reads Meta None; launcher NoPin",
    "test helper replaces the first `forge = ` line anywhere (also a [table] key), inserts first when absent"],
   "Keep the launcher parser in forge-core (layer 0) as `record::pin_line` and have record.rs write via it; test helper calls it; DR9 one reader per format.", family="apply-writing")
dm("tree-sitter grammars linked into Forge","crates/forge-check/src/exec/astgrep.rs:19 (LINKED) + forge-check/Cargo.toml features","one Cargo feature set in the workspace dependency (features on ast-grep-language in [workspace.dependencies]) and LINKED derived from cfg(feature)",
   ["crates/forge-check/Cargo.toml:26","crates/forge-extensions/Cargo.toml:18","crates/forge-tools/Cargo.toml:16","crates/forge-check/src/exec/astgrep.rs:19"],
   ["features unify per build, so today the binary links python/typescript/yaml; a forge-check change dropping yaml while LINKED keeps Yaml would fail to compile only in forge-check; extensions and tools state their own subsets"],
   "Features declared once in [workspace.dependencies]; LINKED gated by cfg so it follows the features.", family="other")
dm("lines a change added or removed (line diff)","crates/forge-core/src/lines.rs:10 (hunks)","forge-core lines.rs",
   ["crates/forge-core/src/lines.rs:10","crates/forge-check/src/functions/locks.rs:109 (changed_lines)"],
   ["none today (both Myers + postprocess_lines); drift"],
   "Remove imara-diff from forge-check's Cargo.toml; clippy disallowed_types imara_diff::Diff outside forge-core (forge-app/report/unified.rs renders a unified diff: a forge-core `unified` function).", family="git-change-turn")
dm("sha256 hex of bytes","crates/forge-core/src/hash.rs:46 (Sha256Hex::of_bytes)","forge-core hash.rs",
   ["crates/forge-core/src/hash.rs:46","crates/forge-services/src/socket.rs:26","crates/forge-services/src/server.rs:105"],
   ["none today; drift"],
   "Drop sha2 from forge-services/Cargo.toml; clippy disallowed_types sha2::Sha256 outside forge-core.", family="state-cache")
dm("in-place TOML edit","crates/forge-core/src/toml_doc.rs","forge-core toml_doc.rs",
   ["crates/forge-core/src/toml_doc.rs","crates/forge-apply/src/setup/edit.rs","crates/forge-tools/src/config/dialect.rs","crates/forge-ecosystems/src/python/mod.rs:208","crates/forge-extensions/src/python/pytest_settings/file.rs","crates/forge-extensions/src/typescript/test_runners/edit.rs"],
   ["not compared here (documents-config group); DR9 one reader per format broken by direct toml_edit use in 5 files"],
   "Drop toml_edit from non-core manifests; clippy disallowed_types toml_edit::DocumentMut outside forge-core.", family="documents-config")
dm("test binaries of the suite","none","crates/forge-tests/README.md generated from Cargo [[test]] targets, CONTRIBUTING links it",
   ["CONTRIBUTING.md:83","crates/forge-tests/README.md:31,36","Cargo manifests ([[test]] / tests/ dirs)"],
   ["CONTRIBUTING and README: two binaries; real: seven targets (forge, packs, refusals, core, guard, conditions, schemas)"],
   "Docs link to `cargo test --workspace` list; remove counts.", family="tests")
dm("cargo install recipe","README.md","README.md (and spec 12.4 cites)",
   ["README.md (cargo install --locked)","docs/src/content/docs/guide/getting-started.mdx:17","spec/12-distribution.md (12.4)"],
   ["getting-started and 12.4 omit --locked; README has it"],
   "One recipe; docs include it from a shared snippet.")
dm("where JSON schemas are generated","crates/forge-packs/tests/schemas.rs (s02_50)","a product command (`forge pack schemas`) or build.rs, not a test (INV8)",
   ["crates/forge-packs/tests/schemas.rs","scripts/ci/architecture.py:6 (says a `schemas` example)","docs/src/pages/reference/schemas.astro (says s02_50)"],
   ["architecture.py docstring names an example that does not exist"],
   "Fix docstring; move generation out of a library test.")
dm("crate scope descriptions (Cargo description vs ARCHITECTURE Owns)","ARCHITECTURE.md Owns table","ARCHITECTURE Owns table only; Cargo `description` one line pointing at it",
   ["ARCHITECTURE.md:42-58","crates/forge-app/Cargo.toml:3","crates/forge-capabilities/Cargo.toml:3","crates/forge-ecosystems/Cargo.toml","crates/forge-tools/Cargo.toml"],
   ["forge-app: description lists check, types, self update; Owns row does not","forge-capabilities: 'three gates', 'capability tests' vs spec two gates, no capability tests","forge-ecosystems: Owns 'locks, manifests'; code also type-server skeleton, environment probes"],
   "Keep descriptions to one generic line; Owns table is the scope.")
dm("Claude Code message prefixes (delivered prompt)","crates/forge-capabilities/src/digest.rs:104 (CLAUDE_CODE_MESSAGES)","forge-app host module (INV7), spec 09 Definitions; 05.22 cites",
   ["crates/forge-capabilities/src/digest.rs:104","crates/forge-app/src/host/wire.rs:180","spec/09-session.md (Definitions: Prompt; 09.32)","spec/05-norms-capabilities-setups.md (05.22)"],
   ["prompt '<local-command-stdout>...': spec 09 (only <agent-message, <task-notification>) opens a turn; code (6 prefixes) treats it as delivered","05.22 lists five prefixes; code six (adds <command-message>)"],
   "Move the list into forge-app host; forge-capabilities takes a classified prompt.", family="spec")
dm("hook timeouts and the budgets derived from them","crates/forge-app/src/host/hooks.rs:54 (entry timeouts 180/60)","host/hooks.rs table; budgets.rs derives from it",
   ["crates/forge-app/src/host/hooks.rs:54,67","crates/forge-app/src/hook/budgets.rs:91,93","spec/09-session.md (Budgets)"],
   ["change Bash PreToolUse entry timeout to 120 in hooks.rs: review budget stays 170 s (> entry timeout)"],
   "budgets.rs reads the timeout from the host hook table (one const per event).", family="spec")
dm("identity of a file whose answer is kept","crates/forge-model/src/memory.rs:20 and crates/forge-tools/src/versions.rs:22 (two)","forge-core (one FileIdentity with racy window), spec 03.65 the only definition",
   ["crates/forge-model/src/memory.rs:20","crates/forge-model/src/ports.rs:56","crates/forge-tools/src/versions.rs:22","spec/03-conditions-and-facts.md (03.65)","spec/06-tools.md (06.12)"],
   ["a tool binary replaced by one of equal size within the same second: versions.rs (path,size,mtime) keeps the stale version; memory.rs (len, mtime ns, ctime, inode, mode + racy window) re-reads"],
   "One FileIdentity type in forge-core; versions.rs uses it; spec 06.12 cites 03.65.", family="spec")
dm("uncovered version note text","crates/forge-tools/src/resolve.rs:208","forge-tools resolve.rs (one Display); report uses it",
   ["crates/forge-tools/src/resolve.rs:208","crates/forge-app/src/report/sources/tools.rs:96","spec/06-tools.md (06.29, 06.36, 06.42)"],
   ["same uncovered tool: hook/check note 'not enforced: no Forge tool file covers ruff 0.1 ...'; status/apply line 'ruff 0.1: no Forge tool file covers it (Forge drives ruff ... and later)'"],
   "One Display on the Unavailable::NotCovered reason; spec states the text once (06.29).", family="spec")
dm("note kinds","crates/forge-core/src/output.rs:191","forge-core output::NoteKind; forge-sdk re-exports it",
   ["crates/forge-core/src/output.rs:191","crates/forge-sdk/src/action.rs:487","crates/forge-tools/src/sdk.rs:219 (inverse)"],
   ["none today (same six variants); drift kept only by the From match"],
   "forge-sdk depends on forge-core already: `pub use forge_core::output::NoteKind`.", family="sdk")
dm("state root paths","crates/forge-core/src/world/home.rs (Home)","forge-core Home (ARCHITECTURE: 'the cache and state paths')",
   ["crates/forge-core/src/world/home.rs","crates/forge-check/src/run.rs:205","crates/forge-check/src/scratch.rs:16","crates/forge-app/src/activate.rs:109","crates/forge-services/src/server.rs:90","crates/forge-tools/src/provision.rs:408","spec/12-distribution.md (Formats: State root)"],
   ["paths `<repo-id>/rules/`, `runs/`, `activation.json`, `<server>.starting`, `.supervision.json`, `tools/failures.json` joined outside Home; spec 12 Formats omits launch/, memory, activation.json"],
   "Home methods for every path; CI pattern check: no `.join(\"` on a repo_state/state value outside home.rs.", family="state-cache")
dm("session id as a path component","crates/forge-app/src/host/wire.rs:59 (safe) + forge-core ids SessionId::parse","forge-core SessionId (one parse: sanitise then accept)",
   ["crates/forge-app/src/host/wire.rs:59","crates/forge-core/src/ids.rs:324","spec/09-session.md (09.105)","spec/12-distribution.md (12.46)"],
   ["session_id '-1' or '(x)': 09.105 gives `-1` / `_x_`; code: safe() keeps leading '-'/'_', SessionId::parse refuses it, envelope None, the hook event (incl. PreToolUse guard) answers nothing","length: code cuts at 120 chars (unstated); 12.46 allows 128"],
   "SessionId::from_outside(raw) in forge-core that sanitises to a valid id; wire.rs calls only it.", family="spec")
dm("default order of a setup","crates/forge-packs/src/load/items/setup.rs:64 (unwrap_or(0))","forge-packs (one const DEFAULT_ORDER) matching the spec",
   ["crates/forge-packs/src/load/items/setup.rs:64","spec/05-norms-capabilities-setups.md:516 (Formats: default 100)"],
   ["setup without `order` and packs/python pytest setup (order 30) both open: spec proposes pytest first (30 < 100); code proposes the unordered one first (0 < 30)"],
   "Const DEFAULT_ORDER in forge-packs; schema default generated from it.", family="spec")
dm("allow entry for `claude-forge use`","crates/forge-apply/src/desired/mod.rs:309 (capabilities only)","forge-apply desired, from plan.capabilities() and plan.catalogues()",
   ["crates/forge-apply/src/desired/mod.rs:309","spec/10-apply.md (10.24)","spec/05-norms-capabilities-setups.md (05.99, 05.101)"],
   ["project whose only agent-facing item is a catalogue: agent told '(3 more: claude-forge use helpers src/)'; no Bash(claude-forge use *) allow entry is written, so the call asks permission"],
   "Spec 10.24 widened to catalogues; desired adds the entry when either is active.", family="spec")
dm("consent for machine-audience changes","crates/forge-apply/src/diff/mod.rs:131 (only Project+Machine needs none)","forge-apply diff consent (code), spec Ownership table",
   ["crates/forge-apply/src/diff/mod.rs:131","spec/10-apply.md (10.9)","spec/10-apply.md (Formats: Ownership)"],
   ["forge apply --user without a terminal and without --yes: 10.9 writes the machine-audience user hook entries; code and Ownership table refuse (consent needed)"],
   ENF_SPEC, family="spec")
dm("JSON shape of a note","forge-core output Note serialisation","forge-core Note (one serde shape); report, check --json and notes file all use it",
   ["spec/11-outputs-and-cli.md (Formats <note>)","spec/11-outputs-and-cli.md (11.26: {kind, rule, text, next?})","spec/09-session.md (Formats: Notes file {at, kind, about, ...})"],
   ["same note: report {kind, about, text, next?}; forge check --json {kind, rule, text, next?}; notes file adds `at`"],
   "One serde type; `rule` field renamed `about` in check --json (no compat).", family="spec")
dm("output kinds","spec/01-principles.md (01.1, glossary) and spec 11 Definitions","spec 11 Definitions (chapter owning outputs)",
   ["spec/11-outputs-and-cli.md (Definitions: Output)","spec/01-principles.md (01.1, glossary Output)","ARCHITECTURE.md:24 (Output stage)"],
   ["chapter 11: three kinds (no catalogue); glossary, 01.1, ARCHITECTURE: four (catalogue)"],
   ENF_SPEC, family="spec")
dm("server kinds","spec 06 Definitions","spec 06 Definitions",
   ["spec/06-tools.md (Definitions: two server kinds)","spec/01-principles.md (glossary: Server types|lsp|mcp)"],
   ["glossary three kinds incl. `lsp`; 06 two (types, mcp; LSP clients relayed)"],
   ENF_SPEC, family="spec")
dm("rule skipped at run time and its skip note","crates/forge-check/src/outcome.rs:64","spec 04.12 (owner of rule skip note); 03.10 cites",
   ["spec/03-conditions-and-facts.md (03.10)","spec/04-rules-and-policies.md (04.12, 04.13)","spec/08-runs.md (08.29)","crates/forge-check/src/outcome.rs:64","crates/forge-packs/src/load/checks.rs:57"],
   ["rule `when: {env: {var: CI}}` without unmet, CI unset: 03.10 promises a skip note with the reason tree; 04.12 and code: silent",
    "same rule with `unmet: x`: code accepts (any run-time when); 04.13 letter refuses (needs a machine fact)"],
   ENF_SPEC, family="spec")
dm("shell command exit status note","crates/forge-check/src/exec/shell.rs:98","spec 08.33; 04.130 cites",
   ["spec/04-rules-and-policies.md (04.130)","spec/08-runs.md (08.33)","crates/forge-check/src/exec/shell.rs:98"],
   ["shell action exiting 3 with stderr 'boom': 04.130 note 'r: the shell command exited 3'; 08.33 and code 'r: the shell command exited 3 (boom)'"],
   ENF_SPEC, family="spec")
dm("condition sites and the atoms each allows","crates/forge-packs/src/model/condition.rs:396,458","spec 03 Formats atom table + condition.rs",
   ["spec/03-conditions-and-facts.md (Formats: Sites)","spec/03-conditions-and-facts.md (Formats: Condition atom table)","crates/forge-packs/src/model/condition.rs:396,458"],
   ["norm with `when: {rules: [x]}`: Sites sentence forbids (two setup sites only); atom table and code allow (norm, setup, setup action)","catalogue `when`: code has a site 'catalogue when'; Sites table omits it and says no other site exists"],
   "Generate the Sites table from the Site enum (schema dump).", family="spec")
dm("wildcard reach into hidden names","forge-core globs (one matcher) + language files exception","spec 03.15 with the 03.39 exception stated there",
   ["spec/03-conditions-and-facts.md (03.15, 03.18)","spec/03-conditions-and-facts.md (03.39)"],
   ["glob `*.yml` against `.gitlab-ci.yml`: 03.15/03.18 (every site) no match; 03.39 (language files) match"],
   ENF_SPEC, family="spec")
dm("capability test cases","crates/forge-packs/src/wire/capability.rs:12 (no tests field)","spec 05.62",
   ["spec/05-norms-capabilities-setups.md (05.62)","spec/02-packs.md (02.63)","spec/05-norms-capabilities-setups.md (Formats capabilities: tests.selected/not_selected)","crates/forge-packs/src/wire/capability.rs:12"],
   ["capability with `tests: {selected: [...]}` per the Formats table: refused as unknown field"],
   "Formats tables generated from the wire schema.", family="spec")
dm("recorded selector answers file","none (nothing reads it)","delete from spec 02.34",
   ["spec/02-packs.md (02.34: <name>.answers.json, cites 05.64)"],
   ["05.64 does not exist; nothing reads/writes *.answers.json"],
   "Spec lint: every cited item number exists.", family="spec")
dm("JSON schema of each data name","crates/forge-packs/src/schemas.rs:12 (engine data only)","forge-packs schemas.rs",
   ["spec/02-packs.md (Formats data/<name>.yaml)","crates/forge-packs/src/schemas.rs:12","schemas/data/"],
   ["data name `squawk`: spec says schemas/data/squawk.schema.json is published; only 5 engine data schemas exist"],
   ENF_SPEC, family="spec")
dm("command models read by a hook","crates/forge-app/src/hook/runtime/planning.rs:222 (Catalog::load)","spec 06.10 rewritten to match code, or a build-time index in forge-packs build.rs",
   ["spec/06-tools.md (06.10)","spec/09-session.md (09.20)","crates/forge-app/src/hook/runtime/planning.rs:71,222","crates/forge-packs/build.rs"],
   ["every PreToolUse on Bash: spec says a build-time index; code loads the catalog (or the session plan cache)"],
   ENF_SPEC, family="spec")
dm("outside scratch search budget","none (no search exists)","delete the budget row (or implement)",
   ["spec/09-session.md:504 (Budgets row)","spec/11-outputs-and-cli.md (Environment TMPDIR)","crates/forge-core/src/world/env.rs:143 (doc comment)","crates/forge-app/src/hook/runtime/mod.rs:410"],
   ["Bash writing $TMPDIR/x.py: nothing collects it; budget 6 levels/5000/200 ms describes no code"],
   ENF_SPEC, family="spec")
dm("catalogue lines budget","crates/forge-app/src/hook/budgets.rs:106 (catalogue_lines: 40)","Budgets::SPEC + spec Budgets table",
   ["crates/forge-app/src/hook/budgets.rs:106","spec/05-norms-capabilities-setups.md (05.101)","spec/09-session.md (Budgets table)"],
   ["none in value (40); the Budgets table that claims every budget lacks it"],
   "Generate the spec Budgets table from Budgets::SPEC (test compares).", family="spec")
dm("pack test case duration (ms)","crates/forge-app/src/pack/test.rs (rule/catalogue cases timed)","forge-app pack runner (one CaseLine builder that times)",
   ["crates/forge-app/src/pack/policy.rs:190 (ms: 0)","spec/02-packs.md (02.67)"],
   ["forge pack test --json on a policy with tests: every policy case line has ms 0"],
   "One CaseLine constructor that measures.", family="spec")
dm("Advice prefix content lint","crates/forge-packs/src/load/items.rs:216 (descriptions only)","forge-packs content lints",
   ["crates/forge-packs/src/load/items.rs:216","spec/04-rules-and-policies.md (04.17)"],
   ["grep entry `says: \"Advice: x\"`: no warning; agent reads 'Advice: Advice: x'"],
   ENF_SPEC, family="spec")
dm("apply tour cancellation text","forge-app apply tour","spec 10.79",
   ["spec/10-apply.md (10.79)","spec/10-apply.md (10.8)","spec/10-apply.md (10.82)"],
   ["tour: answer Rules stage (forge.yaml written), Esc in Your files: prints 'nothing written' although forge.yaml was written"],
   ENF_SPEC, family="spec")
dm("project tool and command model override","forge-packs load (project layer)","spec 02.29/02.30; 06.3/06.8 cite",
   ["spec/02-packs.md (02.29, 02.30)","spec/06-tools.md (06.3, 06.8)"],
   ["02.29 names `.forge/commands/<id>.yaml` (project layer); 06.8 names a project pack's `commands/<cmd>.yaml`"],
   ENF_SPEC, family="spec")
dm("agent text names no Forge internals","forge-app host rendering","spec 01.25 (one statement); 09.54/04.91 cite",
   ["spec/01-principles.md (01.25)","spec/04-rules-and-policies.md (04.91)","spec/09-session.md (09.54)","spec/09-session.md (09.63)","spec/04-rules-and-policies.md (04.80)","spec/11-outputs-and-cli.md (11.3)"],
   ["09.54/04.91 forbid naming Forge at all; 09.63 ('Forge is not checking these rules now') and 04.80 ('Forge applied ...') produce agent text naming Forge; 01.25 forbids only internals"],
   ENF_SPEC, family="spec")
dm("units an item applies in from its condition (root unit means every unit)","forge-model Activation","spec 03.3 (with exceptions); 02.9/02.10 cite",
   ["spec/02-packs.md (02.9, 02.10, 02.11)","spec/03-conditions-and-facts.md (03.3)"],
   ["pack `when: {unit: root}`: 02.9 read alone -> active in every unit; 03.3 -> only the root unit"],
   ENF_SPEC, family="spec")
dm("duplicate bundled tool or command id","forge-packs load (rejected)","spec 02.4",
   ["spec/02-packs.md (02.4, 02.32, 02.33)","spec/06-tools.md (06.2)"],
   ["two bundled packs defining one tool id: 02.32 'rejected' (load issue); 06.2 'fail the build'"],
   ENF_SPEC, family="spec")
dm("include line / include setup","forge-apply setup + forge-tools dialect","spec 05.87 (setup) with 06.61 for the dialect; 10.31 cites",
   ["spec/05-norms-capabilities-setups.md (05.87)","spec/06-tools.md (06.61, 06.64)","spec/10-apply.md (10.31)"],
   ["same conditions in three wordings; none contradicting found"],
   ENF_SPEC, family="spec")
dm("content of Forge's tool layer","forge-tools config layers / forge-apply","spec 06.59; 04.45 and 10.30 cite",
   ["spec/04-rules-and-policies.md (04.45)","spec/06-tools.md (06.59)","spec/10-apply.md (10.30)"],
   ["none found; three statements"],ENF_SPEC, family="spec")
dm("nothing active at user level","forge-model/apply (user level)","spec 02.17; others cite",
   ["spec/02-packs.md (02.17)","spec/04-rules-and-policies.md (04.89)","spec/05-norms-capabilities-setups.md (05.10)","spec/07-decisions.md (07.5)","spec/09-session.md (09.10)","spec/10-apply.md (10.69)"],
   ["none; five restatements"],ENF_SPEC, family="spec")
dm("files never part of a change","forge-model sources / forge-check change","spec 03.52; 08.5 and 09.57 cite",
   ["spec/03-conditions-and-facts.md (03.52)","spec/08-runs.md (08.5)","spec/09-session.md (09.57)"],
   ["none; three restatements"],ENF_SPEC, family="spec")
dm("download transport","forge-core Http port (one for tools and releases)","spec 06.95 (all transport); 12.35 cites + user agent moved",
   ["spec/06-tools.md (06.95)","spec/12-distribution.md (12.35)"],
   ["user agent only in 12.35; timeouts and size only in 06.95, though one HTTP port serves both"],ENF_SPEC, family="spec")
dm("hook exit status","forge-app hook entry","spec 09.8; 11.33 and 01.5 cite",
   ["spec/01-principles.md (01.5)","spec/09-session.md (09.8)","spec/11-outputs-and-cli.md (11.33)"],
   ["none; 09.8 and 11.33 same content"],ENF_SPEC, family="spec")
dm("pins installed by apply (cited item)","spec 06.99","spec 06.99",
   ["spec/06-tools.md (06.99)","spec/10-apply.md (10.84 cites 06.98)","spec/05-norms-capabilities-setups.md (05.80 cites 06.98)"],
   ["10.84 and 05.80 cite 06.98 (the cache-only note) for the item 06.99 holds"],"Spec lint: cited item's chapter topic check (manual) + exists.", family="spec")
dm("norm holds (span condition)","forge-model norms / forge-tools span","spec 05 Definitions; 05.1/05.2 cite",
   ["spec/05-norms-capabilities-setups.md (05.1, 05.2)","spec/05-norms-capabilities-setups.md (Definitions: Norm holds)","spec/06-tools.md (06.158)"],
   ["norm with `tools: [ruff]`, unit with ruff outside its span: 05.1 says it holds, Definitions say it does not"],ENF_SPEC, family="spec")
dm("code a pack item may reference","forge-packs code reference resolution","spec 02.44; 03.54/03.55/04.71 cite",
   ["spec/02-packs.md (02.43, 02.44)","spec/03-conditions-and-facts.md (03.54, 03.55)","spec/04-rules-and-policies.md (04.71)"],
   ["none; composition rule restated per site"],ENF_SPEC, family="spec")
dm("granularity of a tool-config rule","pack data convention","spec 04.44; 01.19 principle cites",
   ["spec/01-principles.md (01.19)","spec/04-rules-and-policies.md (04.44)"],
   ["`<lang>` vs `<language>` wording only"],ENF_SPEC, family="spec")
dm("machine independence of committed artifacts","forge-apply desired","spec 10.4; 01.28 principle; 05.8 and 10.53 cite",
   ["spec/01-principles.md (01.28)","spec/05-norms-capabilities-setups.md (05.8)","spec/10-apply.md (10.4, 10.53)"],
   ["none; four restatements"],ENF_SPEC, family="spec")

# ---------------- spec restatement groups verified by reading item text ----------------
R=[("capability never enforces or blocks",["01.11","05.61"],"05.61"),
   ("selector failure selects nothing and never delays",["01.13","05.46"],"05.46"),
   ("tool provisioning and serving are bundled-only",["01.16","06.4","06.84","02.42"],"06.84"),
   ("identity of a pack and item by path",["01.17","02.2","02.3","04.1","06.1"],"02.3"),
   ("note never reaches the agent",["01.2","11.7"],"11.7"),
   ("project value never changed",["01.22","05.81"],"05.81"),
   ("agent form of a finding (no rule id)",["01.3","11.1","11.3"],"11.1"),
   ("agent refused Forge's cache and state roots",["01.26","09.42","09.12","09.13"],"09.42"),
   ("command-line refusal from an agent",["01.27","11.30","09.46"],"11.30"),
   ("Forge failure never blocks (a note)",["01.4","08.60","05.104","11.7"],"08.60"),
   ("machine fact marking",["01.9","03.32","03.34","03.5"],"03.32"),
   ("failing branch shown by status",["02.16","03.11"],"03.11"),
   ("pack settings validated by its shape",["02.56","07.35"],"07.35"),
   ("explain prints the reason tree",["03.12","11.21"],"11.21"),
   ("dependency versions resolved from the root's locks",["03.23","03.25"],"03.25"),
   ("out-of-scope finding dropped",["04.10","08.50"],"08.50"),
   ("sandbox entries go to settings.local.json",["04.116","10.23"],"10.23"),
   ("permission entries written to settings",["04.94","10.22"],"10.22"),
   ("where code options go",["04.127","06.146"],"06.146"),
   ("tool enforcement in effect / not in effect",["04.47","04.86"],"04.86"),
   ("every tool process through one runner",["04.70","06.43"],"06.43"),
   ("when_changed makes a run due",["04.76","08.22"],"08.22"),
   ("agent form of an advice finding",["04.17","11.2"],"11.2"),
   ("hooks never set up or write norms",["05.14","05.66","05.91"],"05.91"),
   ("active gate of a capability",["05.15","05.94","07.18"],"05.15"),
   ("audit refused code-too-new is unavailable",["06.53","06.107"],"06.107"),
   ("personal layer variable exported to the session",["06.69","09.27"],"09.27"),
   ("one function for a tool's config location",["06.56","06.57"],"06.57"),
   ("self-attributed candidates taken as they are",["08.48","08.59"],"08.48"),
   ("exit code of forge check",["08.62","11.31"],"11.31"),
   ("hook notes recorded, printed by status",["09.110","11.9"],"11.9"),
   ("unrecorded entry never changed or removed",["10.17","10.18","10.63"],"10.18"),
   ("undecided item binds as project",["07.1","07.12"],"07.12"),
   ("Rules stage asks undecided rules",["07.25","10.80"],"10.80"),
   ("unknown field refused",["02.49","04.4"],"02.49"),
   ("invalid tool file stops commands",["02.53","06.7"],"02.53"),
   ("repository files of the whole project",["03.14","08.10"],"03.14"),
   ("declared inputs of an action",["02.45","08.57"],"02.45"),
   ("prompt as capability trigger",["05.21","09.40"],"05.21"),
   ("behaviour counts per agent",["04.118","09.47"],"04.118"),
   ("commit during the turn",["08.7","09.79"],"08.7"),
   ("capability reaches the agent as context",["05.50","05.51","11.11"],"05.50"),
   ("user lock pins nothing",["10.72","12.30","12.51"],"12.30"),
   ("enforcements match structure not prose",["01.10","04.98"],"04.98"),
   ("one Condition AST: guard matches parsed commands",["01.10","04.98"],"04.98"),
  ]
seen=set()
for name,items,own in R:
    key=tuple(sorted(items))
    if key in seen: continue
    seen.add(key)
    m=sm(name,"none (stated in "+", ".join(items)+")",f"spec item {own}",items,["none found: same behaviour restated (text-compared)"])
    multi.append(m)

# ---------------- findings ----------------
FIND=[]
codemap={"ARCHWRONG":"DOC","ARCHGAP":"DOC","DOCDRIFT":"DOC","CIGAP":"DR2","SPECCODE":"DOC","SPECCONFLICT":"DUP","SPECDUP":"DUP","SPECGAP":"DOC"}
for r in finds:
    code=r['code']; at_=r.get('at') or f"{r.get('file')}:{r.get('line')}"
    FIND.append({"code":code,"at":at_,"others":r.get('others') or ([r['same_as']] if r.get('same_as') else []),
      "what":r.get('what') or r.get('summary'),"evidence":r.get('evidence',''),"severity":r['severity'],"input":r.get('input',''),"concept":r['concept']})
# corrections / additions from this merge
for f in FIND:
    if f['code']=='CIGAP' and f['concept'].startswith('layer rule'):
        f['what']="ARCHITECTURE's layer rule ('lower layers only') is not what CI checks: crates/forge-tests/tests/forge/main.rs:31 crates_depend_down_the_layers_only enforces a different rule (same layer allowed when listed earlier) from a hand-written MAP. So forge-check -> forge-tools, forge-services -> forge-tools, forge-apply -> forge-tools pass CI while ARCHITECTURE forbids them."
        f['evidence']+=" (corrected at merge: the check exists in the suite with a weaker rule)"
FIND.append({"code":"DUP","at":"crates/forge-tests/tests/forge/main.rs:34","others":["ARCHITECTURE.md:38","scripts/codemap/cargo.py:30"],
  "what":"Crate layer map held three times: ARCHITECTURE table, the suite's MAP const, codemap's computed layers; MAP lists a non-existent forge-hooks and puts forge-launcher at layer 1 (ARCHITECTURE: none).","evidence":"MAP entries ('forge-hooks',5), ('forge-launcher',1), ('forge-tests',7)","severity":"drift","input":"add a crate at layer 4 depending on another layer-4 crate listed earlier: MAP accepts, ARCHITECTURE forbids","concept":"crate layer map"})
FIND.append({"code":"DEAD","at":"crates/forge-tests/tests/forge/main.rs:47","others":[],"what":"MAP row ('forge-hooks', 5) names a crate that does not exist.","evidence":"ls crates/ has no forge-hooks","severity":"smell","input":"","concept":"crate layer map"})
FIND.append({"code":"DUP","at":"spec/01-principles.md (01.11)","others":["spec/05-norms-capabilities-setups.md (05.61)"],"what":"Spec restatements verified at merge (text-compared): 44 groups of items stating one behaviour more than once (see multi family=spec, owner_now 'none (stated in ...)').","evidence":"fam/g12-spec-docs.json multi","severity":"smell","input":"","concept":"spec restatement groups"})
# dedupe by code+at
ded={}
for f in FIND:
    k=(f['code'],f['at'],f['concept'])
    if k in ded:
        if f['what'] not in ded[k]['what']: ded[k]['what']+=" | "+f['what']
    else: ded[k]=f
FIND=list(ded.values())

# ---------------- concepts list ----------------
concepts=[]
seenc=set()
for r in d28:
    concepts.append({"concept":r['concept'],"family":"docs-ci","at":r.get('file'),"kind":r.get('kind'),"note":r.get('note','')})
    seenc.add(r['concept'])
for f in FIND:
    if f['concept'] not in seenc:
        seenc.add(f['concept']); concepts.append({"concept":f['concept'],"family":"docs-ci/spec (finding)","at":f['at'],"kind":"finding","note":""})
merged_items=set()
for m in multi:
    if m['family']=='spec':
        for i in m['implementations']:
            if '(' in i: merged_items.add(i)
for k,r in spec.items():
    concepts.append({"concept":r['concept'],"family":"spec","topic":r.get('topic'),"at":at(k),"kind":"spec-item","same_as":r.get('same_as'),"note":r.get('note','')})
# canonical count: spec item concepts collapse by restatement groups
spec_items=len(spec)
collapsed=0
for name,items,own in R: collapsed+=len(items)-1
canon=len(set(c['concept'] for c in concepts if c['family']!='spec'))+ (spec_items - collapsed)
for m in multi:
    m.setdefault('family','docs-ci')
out={"group":"g12-spec-docs","rows_read":len(rows),"concepts_total":canon,"concepts":concepts,"multi":multi,"findings":FIND,
     "notes":["spec same_as edges (934) are mostly cross-references; transitive closure chains 148 items into one component, so groups were formed from mutual edges (181 groups) and each was text-compared; 44 are restatements (listed in multi), the rest are related facets of one topic and kept as separate concepts.",
              "Correction: CIGAP 'layer rule unchecked' is wrong as stated: crates/forge-tests/tests/forge/main.rs checks layers with a weaker rule than ARCHITECTURE."]}
json.dump(out,open(B+'g12-spec-docs.json','w'),indent=1)
# return payload
ret={"group":"g12-spec-docs","rows_read":len(rows),"concepts_total":canon,
     "multi":[{k:m[k] for k in ("concept","owner_now","owner_should","implementations","differences","enforce")} for m in multi],
     "rule_findings":len(FIND),
     "defects":[f"{f['code']} {f['at']}: {f['what'][:260]} | input: {f['input'][:200]}" for f in FIND if f['severity']=='defect']}
json.dump(ret,open(B+'_g12_return.json','w'),indent=1)
# md
L=["# g12-spec-docs: spec and docs-ci inventory merge","",f"Rows read: {len(rows)}; canonical concepts: {canon}; multi: {len(multi)}; findings: {len(FIND)}","","## Concepts with more than one implementation","","| Concept | Family | Owner now | Owner should | Implementations | Differences | Enforce |","|---|---|---|---|---|---|---|"]
esc=lambda s:str(s).replace('|','\\|').replace('\n',' ')
for m in multi:
    L.append(f"| {esc(m['concept'])} | {m['family']} | {esc(m['owner_now'])} | {esc(m['owner_should'])} | {esc('; '.join(m['implementations']))} | {esc('; '.join(m['differences']))} | {esc(m['enforce'])} |")
L+=["","## Findings by code",""]
by=collections.defaultdict(list)
for f in FIND: by[f['code']].append(f)
L+=["| Code | Severity | At | What | Input |","|---|---|---|---|---|"]
for c in sorted(by):
    for f in sorted(by[c],key=lambda x:{'defect':0,'drift':1,'smell':2}.get(x['severity'],3)):
        L.append(f"| {c} | {f['severity']} | {esc(f['at'])} | {esc(f['what'])} | {esc(f['input'])} |")
open(B+'g12-spec-docs.md','w').write('\n'.join(L)+'\n')
print(len(rows),canon,len(multi),len(FIND),collections.Counter(f['code'] for f in FIND),collections.Counter(f['severity'] for f in FIND))
