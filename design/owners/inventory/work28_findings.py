import json
F="docs-ci"
L=[]
def f(file,line,code,sev,concept,summary,evidence,same_as=None):
    d={"file":file,"line":line,"code":code,"severity":sev,"concept":concept,"family":F,"summary":summary,"evidence":evidence}
    if same_as: d["same_as"]=same_as
    L.append(d)

# ARCHWRONG
f("ARCHITECTURE.md",40,"ARCHWRONG","drift","crate layering","'a crate depends only on crates of lower layers' is broken by the manifests: same-layer (4) dependencies forge-check -> forge-tools, forge-check -> forge-services, forge-services -> forge-tools, forge-apply -> forge-tools.","crates/forge-check/Cargo.toml, crates/forge-services/Cargo.toml, crates/forge-apply/Cargo.toml [dependencies]")
f("ARCHITECTURE.md",56,"ARCHWRONG","drift","version launcher","forge-launcher is described as 'A small separate binary' with layer '—'; it is a library (no [[bin]], no main) linked into claude-forge by forge-app (self_update.rs) and forge-cli (main.rs:130). A layer-5 crate depends on an unlayered one.","crates/forge-launcher/Cargo.toml has only [lib]; forge-app/Cargo.toml and forge-cli/Cargo.toml depend on it")
f("ARCHITECTURE.md",44,"ARCHWRONG","drift","world access (clock, sockets, processes)","forge-core is said to be 'the only crate that touches the environment, processes, HTTP or the clock'. std::time::Instant::now is read in forge-app (pack/test.rs, hook/runtime/*.rs, hook/snapshot.rs), forge-check (run.rs:226, exec/mod.rs, run/steps.rs) and forge-services (child.rs, start.rs, socket.rs); Unix sockets opened in forge-services/src/socket.rs and forge-ecosystems/src/docker/socket.rs:87 (pack code); forge-cli uses rustix termios/time directly.","grep Instant::now / UnixStream outside forge-core")
f("ARCHITECTURE.md",57,"ARCHWRONG","smell","composition root","forge-cli 'No logic of its own' while forge-cli/src/tour.rs is 781 lines of ratatui UI (apply's tour, 10.79-10.84) and terminal.rs implements prompts with echo off.","wc -l crates/forge-cli/src/*.rs")
f("ARCHITECTURE.md",55,"ARCHWRONG","drift","Claude Code knowledge confined to host","'Claude Code is known only in its host module' (and INV7): Claude Code settings files and keys are named in forge-apply (place.rs:217 '.claude/settings.local.json', desired/mod.rs:333 'enabledMcpjsonServers', CLAUDE_CODE_MIN desired/mod.rs:31) and hook event spellings (SessionStart, PreToolUse...) in forge-app/src/hook/event.rs, outside host/.","grep outside crates/forge-app/src/host/")
f("ARCHITECTURE.md",73,"ARCHWRONG","defect","no tests in library crates (INV8)","INV8 says no unit tests in library crates and behaviour tested through the binary, but forge-core/src/failure.rs:30 and forge-ecosystems/src/python/mod.rs:228 hold #[cfg(test)] unit tests in crates whose [lib] has test=false, so they are never compiled or run; library integration tests exist in forge-core/tests, forge-guard/tests, forge-model/tests, forge-packs/tests (forge-guard and forge-packs leave lib test on).","input: `cargo t` never runs failure.rs's two #[test]s")
f("ARCHITECTURE.md",77,"ARCHWRONG","drift","enforcement of design rules","'The ones a lint or a script can check are enforced: clippy ... and scripts/ci/architecture.py': the script checks 7 criteria; checkable rules left unchecked: layers, INV4 literals (languages/tools), INV8 unit tests, DR6 Instant/sockets, DR13 bare numbers, DR16 thiserror per lib/anyhow only in binary, workspace-level unused deps.","scripts/ci/architecture.py criteria()")
f("ARCHITECTURE.md",33,"ARCHWRONG","smell","hook decision signature","The Session line shows decide(event, scope, state, plan); the function is decide(ctx: &Ctx) (forge-app/src/hook/decide/mod.rs:484).","")
f("ARCHITECTURE.md",49,"ARCHWRONG","drift","pack code crates' scope","forge-ecosystems is listed as 'ecosystem readers (locks, manifests)', but it holds the type-server skeleton (type_server.rs, lsp.rs, python/types.rs, typescript/tsserver.rs, tsscan), environment probes, base-tree preparation (python/environment.rs) and the docker socket sandbox value; its own Cargo description lists more than ARCHITECTURE.","crates/forge-ecosystems/src module list")
f("ARCHITECTURE.md",74,"ARCHWRONG","smell","design rules list","Design rules restate invariants (DR2=INV2, DR6=INV3, DR11=INV6, DR12=INV7 first half, DR14=INV4, DR16 compat part=INV8): two numbered lists for one set of rules; 16 design rules exist while reviews cite DR1..DR11.","ARCHITECTURE.md lines 61-94")
f("crates/forge-launcher/Cargo.toml",1,"ARCHWRONG","drift","layer of the launcher","forge-launcher has no layer while forge-app (5) depends on it; the layer table cannot say whether that edge points down.","")

# ARCHGAP
gaps=[
("forge-core","release install into the tool cache (forge-core/src/release.rs) and release asset extraction (archive.rs)"),
("forge-core","`{name}` template filling (forge-core/src/template.rs: 'the one reading and filling of every {name}')"),
("forge-core","platform of the machine as release assets name it (platform.rs)"),
("forge-core","signal handling / interrupt guard (world/interrupt.rs)"),
("forge-core","debug log FORGE_DEBUG (world/debug.rs)"),
("forge-core","line diff / added lines (lines.rs, 08.12)"),
("forge-core","JSON in-place edit, key paths, file URIs, relative paths (json_edit.rs, keypath.rs, file_uri.rs, relpath.rs)"),
("forge-core","download mirror config downloads.yaml (world/home.rs:298)"),
("forge-packs","preferred-tool migrations turned into norms and capabilities (load/migrations.rs, 05.107)"),
("forge-packs","desktop litter filter shared with build.rs (litter.rs)"),
("forge-packs","embedding the bundled packs at build time (build.rs)"),
("forge-model","file observation memory between commands (memory.rs, 03.64-03.65)"),
("forge-model","file roles and their config parts (roles/*.rs)"),
("forge-app","environment of a unit per ecosystem (environments.rs, 03.66-03.70) - a project fact computed in layer 5, not in forge-model's ProjectFacts"),
("forge-app","environment activation lines (activate.rs, 09.114-09.115)"),
("forge-app","agent's tool launcher calls (exec.rs, 06.102) and forge-tools/src/launch.rs"),
("forge-app","status line (hook/statusline.rs, 11.43)"),
("forge-app","self update (self_update.rs, 12.36)"),
("forge-app","forge types requests (types.rs)"),
("forge-app","forge check use case and agent refusal (check.rs, 11.30)"),
("forge-app","apply tour (apply/tour.rs) and forge-cli/src/tour.rs"),
("forge-app","servers of a project prepared from the plan (servers.rs)"),
("forge-app","session snapshots and the outside mirror (hook/snapshot.rs, hook/store.rs)"),
("forge-tools","served operations (served.rs, 06.155)"),
("forge-tools","provided values (provided.rs, 06.151)"),
("forge-tools","version cache by executable identity (versions.rs, 06.12)"),
("forge-tools","formatter of files Forge writes (format.rs)"),
("forge-tools","tool-config audit (audit.rs) - in Cargo description, absent from Owns row"),
("forge-tools","tool span (version ranges as span making rules inactive)"),
("forge-services","MCP pass-through proxy (mcp/proxy.rs, 06.140)"),
("forge-services","server host per repo / instance identity, sockets, lock (socket.rs, lock.rs, server.rs)"),
("forge-services","LSP relay for external clients (types/service/relay.rs) - Owns says 'LSP hub'"),
("forge-services","`forge serve` entry (serve.rs) - in Cargo description only"),
("forge-check","base tree copy (base_tree.rs, 08.44)"),
("forge-check","run scratch directory (scratch.rs, 08.63)"),
("forge-check","engine functions lock-sync/lock-updated/test-edits (functions/)"),
("forge-check","writes during a run, restored files (writes.rs)"),
("forge-capabilities","selector digest (digest.rs, 05.29) and capability log/store (log.rs, store.rs)"),
("forge-ecosystems","type-server skeleton for pack type-service code (type_server.rs)"),
("forge-apply","norms file naming and placement per unit (desired/norms.rs, place.rs)"),
("forge-apply","commit check entry and hook-manager block (desired/commit.rs, edit/block.rs)"),
("forge-launcher","reading the pin of forge.lock (pin.rs) - a second forge.lock reader"),
]
for crate,c in gaps:
    f("ARCHITECTURE.md",42,"ARCHGAP","smell",c.split(" (")[0],f"{crate}: concept with no row in the Owns table nor in invariant 2: {c}.","crates/"+crate+"/src module list")
f("ARCHITECTURE.md",63,"ARCHGAP","smell","invariant 2 owners","Invariant 2 names 7 decision owners; decisions with no named owner include: a unit's environment, which files are part of a change (08.5), served vs command-line run of an operation, a tool's span, the norms file of a pack, the record's pin read by the launcher, a capability's selection, catalogue reach.","")

# DOCDRIFT
f("docs/src/content/docs/guide/capabilities.mdx",13,"DOCDRIFT","defect","capability gates","Heading 'The three gates' over 'passes two tests' and a two-row table; spec 05 has the active gate (05.15) and the selector's relevant gate; forge-capabilities/src/gates.rs: 'The gate ... **active**'.","reader sees three gates promised, two given")
f("crates/forge-capabilities/Cargo.toml",3,"DOCDRIFT","smell","capability gates","Description says 'the three gates' and 'capability tests'; spec 02.63: a capability has no test cases; gates are two.","")
f("docs/src/content/docs/contributing/writing-packs.mdx",80,"DOCDRIFT","defect","pack level","Documents pack.yaml field `level: project|user; root packs only` and lists it in the layout; the pack schema has no `level` (properties: description, when, norms, code, settings, tool_off, migrations) and spec 02.17 says every pack is a project's. A pack author writing `level: user` gets a load issue (unknown field).","input: pack.yaml with level: user")
f("docs/src/content/docs/contributing/writing-packs.mdx",14,"DOCDRIFT","drift","pack.yaml fields","Field table and layout omit `migrations` (schema property, spec 05.107, tools.mdx mentions it).","")
f("docs/src/content/docs/contributing/writing-packs.mdx",135,"DOCDRIFT","drift","what pack test runs","'run every test case of every rule, policy and capability' while the same page says capabilities have no cases; spec 11 table: rule, policy and catalogue.","")
f("crates/forge-tests/Cargo.toml",29,"DOCDRIFT","drift","what pack test runs","'One trial per test case of every loaded rule, policy and capability' - capabilities have no cases; catalogues do (spec 11, 05).","")
f("docs/src/content/docs/contributing/writing-packs.mdx",142,"DOCDRIFT","drift","rule test requirement","'A rule without tests is an issue' unconditional; rules.mdx and spec 04.82 exempt rules made only of tool enforcements without settings and rules whose when reads the machine.","")
f("docs/src/lib/types.ts",34,"DOCDRIFT","drift","pack level","Manifest.level and Pack.level typed for a field the loader does not have; data.ts:44 derives level from the root manifest; [...id].astro:59 renders a 'user level' branch that can never be taken (dead).","")
f("docs/src/pages/reference/cli.astro",16,"DOCDRIFT","smell","agent refusal exceptions","Lists use, pack validate, pack test and hidden ones as not refused; spec 11.30 also exempts `pack dump` (not hidden) and activate/exec/hook/statusline/internal/serve/types.","")
f("docs/src/pages/reference/schemas.astro",8,"DOCDRIFT","smell","schema titles","TITLE map lacks `catalogue` (shows 'catalogue' instead of 'catalogues/<name>.yaml'); page says regenerate schemas with forge-packs' test s02_50 while architecture.py says a `schemas` example writes them.","")
f("docs/src/content/docs/contributing/internals.mdx",29,"DOCDRIFT","drift","crate map","Copy of ARCHITECTURE's crate table that differs: forge-core ports include 'files' (no Files port in ARCHITECTURE's World line), forge-services 'type service (with its relayed LSP clients)' vs 'the LSP hub', forge-app row adds 'the Claude Code adapter'.","")
f("docs/src/content/docs/guide/introduction.mdx",13,"DOCDRIFT","drift","no names in the engine","'no tool, language or framework is written into Forge's code' - forge-check/src/exec/astgrep.rs:19 LINKED [Python, Tsx, TypeScript, Yaml]; forge-tools/src/config/dialect.rs:508 SupportLang::TypeScript; Cargo features tree-sitter-python/typescript/yaml.","")
f("docs/src/content/docs/lifecycle/commit-ci.mdx",50,"DOCDRIFT","smell","ratchets in the full report","Full report column says ratchets 'matches listed as advice'; spec 08.6 says base-relative enforcements are 'not applicable' in full-report.","")
f("docs/src/content/docs/guide/getting-started.mdx",17,"DOCDRIFT","smell","cargo install recipe","`cargo install --git ... forge-cli` without --locked; README.md uses --locked.","")
f("README.md",56,"DOCDRIFT","smell","forge use","'Prints a capability's text' - `use <name> [<path>]` also lists a catalogue's entries (forge-app/src/capability.rs, spec 05.99).","")
f("scripts/ci/schema_usage.py",1,"DOCDRIFT","smell","schema usage criterion","Docstring names 'simplicity.py' (no such script; it is architecture.py).","")
f("scripts/ci/architecture.py",6,"DOCDRIFT","smell","schema generation","'--schemas names the directory the `schemas` example wrote' while there are no examples (and the script's own criterion demands 0 example lines); schemas are written by crates/forge-packs/tests/schemas.rs.","")
f("Cargo.toml",76,"DOCDRIFT","smell","dev profile rationale","Comment says the build directory is shared by parallel agents; working rule is one CARGO_TARGET_DIR per worktree.","")
f("spec/02-packs.md",123,"DOCDRIFT","drift","what pack test runs","Spec self-contradiction found while checking docs: 02.62 'every loaded rule and policy' vs 11 command table 'rule, policy and catalogue'; 02.64 'no_match case none' vs 04 'no_match passes when it reports no error'.","")
f("crates/forge-app/Cargo.toml",3,"DOCDRIFT","smell","forge-app scope","Description lists check, types and self update; ARCHITECTURE's Owns row lists neither; the two descriptions of one crate disagree.","")

# CIGAP
cig=[
("layer rule (crate depends only on lower layers)","No script compares crate dependencies with the layer table; codemap/cargo.py computes layers but is not in CI."),
("INV4 / DR14 (no pack, tool, language or role literal in engine crates)","architecture.py only checks Claude Code tool-name literals; language grammars (forge-check LINKED) and Cargo features pass."),
("INV8 (no unit tests or doctests in library crates)","Nothing counts #[cfg(test)] in crates/*/src; two such modules exist and never run because [lib] test=false."),
("DR6 / INV3 (world through ports)","clippy.toml lacks std::time::Instant::now, std::os::unix::net::UnixStream::connect/UnixListener::bind, std::fs in pack code; disallowed_types is denied with an empty list."),
("DR13 (numbers are policy)","No check for bare durations/limits in logic."),
("DR16 (thiserror per library crate, anyhow only in binary)","forge-ecosystems has no thiserror; anyhow is a workspace dependency used by none; unchecked."),
("DR10 (lifecycles are state enums with one transition function)","Unchecked."),
("DR3 / DR5 / DR7 (no inline if on a name, no catch-all arms, no matching message text)","Unchecked by lint or script."),
("INV7 (Claude Code known only in host)","architecture.py checks tool names only, not hook event names, settings file names or keys."),
("workspace dependencies unused","architecture.py checks crate manifests only; workspace [dependencies] `anyhow` is used by no crate."),
("rust-version 1.89 (MSRV)","No job builds with 1.89; rust-toolchain.toml pins 1.93.1."),
("generated docs mascot","docs/src/components/forge-mascot.js is generated by docs/mascot/build.py; no check it is current."),
("schemas on macOS","macOS runs only binary(forge); s02_50 and other crate tests run on Linux only (acceptable but unstated)."),
("pinned tooling for gates","pip install pyyaml unpinned; qlty version not pinned by qlty_gate.py; bun 1.4.4 vs 1.4.2 between jobs."),
]
for c,e in cig:
    f(".github/workflows/ci.yml",30,"CIGAP","drift",c,f"Nothing in CI checks: {c}.",e)

# DUP
f("scripts/ci/architecture.py",64,"DUP","defect","dependencies of a crate manifest","Two readers of crates/*/Cargo.toml dependency tables: architecture.py unused_dependencies reads only top-level tables; codemap/cargo.py crate_dependencies also reads [target.*] tables. They give different answers for forge-cli: rustix (under target.'cfg(unix)') is never checked for use by the CI criterion.","input: crates/forge-cli/Cargo.toml [target.'cfg(unix)'.dependencies] rustix","scripts/codemap/cargo.py:crate_dependencies")
f("scripts/codemap/areas.py",10,"DUP","defect","pack file kinds by directory","Pack kind directories are listed in forge-packs (load/layout), scripts/ci/schema_usage.py KINDS, scripts/codemap/areas.py PACK_KINDS, docs schemas.astro TITLE, docs types.ts DumpPack, writing-packs.mdx layout. codemap's PACK_KINDS lacks `catalogues`: a catalogue file gets part 'other'; schemas.astro lacks `catalogue`.","input: packs/python/catalogues/helpers.yaml -> part 'other'","crates/forge-packs/src/load/layout.rs")
f("scripts/ci/schema_usage.py",123,"DUP","drift","YAML 1.2 boolean reading","yaml_loader re-implements the pack reader's YAML 1.2 booleans (only true/false) in PyYAML; the reader is forge-core/src/yaml.rs. Nothing keeps them in step (e.g. YAML 1.2 rules for null, octal, ~).","","crates/forge-core/src/yaml.rs")
f("scripts/ci/schema_usage.py",161,"DUP","smell","schema usage error handling","A YAML error is skipped (`continue`) and missing PyYAML returns None, so the criterion silently disappears (ERR).","input: environment without PyYAML -> no schema rows, no failure")
f("scripts/ci/qlty_gate.py",17,"DUP","drift","enclosing function of a source line","qlty_gate's DEFINITION regex finds the function above a line; codemap's rust_syntax/rust_items find function spans by brace matching. Different answers for a line inside a nested closure or impl after a struct.","","scripts/codemap/rust_items.py")
f("scripts/ci/architecture.py",26,"DUP","drift","product Rust files","architecture.py rust_files (excludes forge-tests and any '/tests/' path) vs codemap rust.py role() (test attr, cfg(test) module, part tests, -tests crate): #[cfg(test)] modules in src count as product for the CI criteria but as test-support for codemap.","input: crates/forge-core/src/failure.rs tests module","scripts/codemap/rust.py:role")
f("docs/src/pages/packs/[...id].astro",46,"DUP","drift","norms file name of a pack","Docs compute `.claude/rules/forge-${id with / as -}.md`; the owner is forge-apply/src/desired/norms.rs:21 format!(\"forge-{}\", pack.replace('/', \"-\")).","","crates/forge-apply/src/desired/norms.rs")
f("docs/src/lib/data.ts",37,"DUP","drift","pack parent and children","Site derives parent/children from '/' in ids instead of reading them from the dump (nesting owned by forge-packs).","","crates/forge-packs/src/load/packs.rs")
f("docs/src/pages/packs/rules/[...id].astro",31,"DUP","drift","default rule severity","'error' default restated in rules.astro, [...id].astro (pack page and rule page) instead of the dump carrying the resolved severity.","","crates/forge-packs (rule severity default)")
f("docs/src/content/docs/contributing/internals.mdx",29,"DUP","drift","crate map","Second copy of ARCHITECTURE.md's crate table and pipeline (already drifted).","","ARCHITECTURE.md")
f("docs/src/content/docs/lifecycle/index.mdx",30,"DUP","drift","run policy table","Abridged copy of spec 08.6 (budgets, advice, fixes, downloads) plus copies in commit-ci.mdx and stop.mdx.","","spec/08-runs.md 08.6")
f(".github/workflows/e2e-claude.yml",12,"DUP","drift","e2e defaults","Default Claude version 2.1.312 and scenario list 'hooks pip internals stopgate' are written in the workflow inputs and in tests/e2e-cc/run.sh (lines 12, 52).","","tests/e2e-cc/run.sh")
f(".github/workflows/e2e-claude.yml",37,"DUP","smell","static musl build of claude-forge","Same apt musl-tools + cargo build --release --locked --target x86_64-unknown-linux-musl -p forge-cli steps in e2e-claude.yml and release.yml; run.sh documents cargo zigbuild instead.","","release.yml build job")
f(".github/workflows/ci.yml",72,"DUP","drift","bun version for CI","bun-version 1.4.4 in the test job and 1.4.2 in the docs job.","","")
f("crates/forge-check/Cargo.toml",28,"DUP","drift","grammars linked into Forge","The set of linked tree-sitter grammars is decided in three manifests (forge-check python/typescript/yaml, forge-extensions python/typescript, forge-tools typescript) and a const (forge-check/src/exec/astgrep.rs:19 LINKED).","","crates/forge-check/src/exec/astgrep.rs:LINKED")
f("crates/forge-check/Cargo.toml",35,"DUP","drift","added/removed lines of a change","forge-check depends on imara-diff directly: functions/locks.rs:109 changed_lines recomputes Myers + postprocess_lines instead of calling forge_core::lines::hunks ('the one diff that says which lines a change added or removed').","","crates/forge-core/src/lines.rs:hunks")
f("crates/forge-services/Cargo.toml",22,"DUP","drift","sha256 hashing","forge-services depends on sha2 and hashes in server.rs:13 and socket.rs:14; forge-core owns hashing (hash.rs Sha256Hex, used elsewhere).","","crates/forge-core/src/hash.rs")
f("crates/forge-apply/Cargo.toml",24,"DUP","drift","in-place TOML edit","toml_edit used directly in forge-apply (setup/edit.rs), forge-tools (config/dialect.rs), forge-ecosystems (python/mod.rs:208), forge-extensions (pytest_settings/file.rs, test_runners/edit.rs) besides forge-core/src/toml_doc.rs ('the one walk of a TOML document being edited'); DR9 one reader per format.","","crates/forge-core/src/toml_doc.rs")
f("crates/forge-launcher/Cargo.toml",1,"DUP","defect","forge version pinned by forge.lock","forge.lock is read by forge-apply/src/record.rs (toml) and by forge-launcher/src/pin.rs (own line parser: the first non-comment line must be `forge = \"<v>\"`). Different answers: a record with no `forge` key (Wire.forge skipped when None) or a hand-edited lock whose first key is another gives NoPin in the launcher while the record reads it.","input: forge.lock whose first line is `claude_code_min = \"2.1.295\"`","crates/forge-apply/src/record.rs")
f("Cargo.toml",67,"DEAD","smell","workspace dependency anyhow","`anyhow = \"1\"` in [workspace.dependencies] used by no crate (DR16 says anyhow only in the binary; the binary does not use it). `forge-cli` likewise listed but depended on by none.","")
f("docs/src/styles/custom.css",33,"DEAD","smell","site styles","About 80 classes (forge-status, forge-chip*, forge-effect, forge-events, forge-rule*, forge-ex*, forge-test, forge-strip*, forge-cond, forge-what, forge-usual, forge-rows, all fs-*) are used by no page or script; only forge-props, forge-crumbs, forge-context and forge-hero-mascot are.","")
f("crates/forge-extensions/Cargo.toml",28,"DEAD","smell","dev dependency","serde_json in [dev-dependencies] duplicates the normal dependency; the crate has no tests (lib test=false, no tests/).","")
f("crates/forge-tests/Cargo.toml",42,"DUP","smell","workspace dependency policy","libtest-mimic pinned inline ('0.8') instead of in [workspace.dependencies] like every other dependency.","")
with open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/d28.findings.jsonl","w") as fh:
    for d in L: fh.write(json.dumps(d)+"\n")
print(len(L))
from collections import Counter
print(Counter(d["code"] for d in L))
