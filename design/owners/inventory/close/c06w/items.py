import json,re
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
items=[l.strip() for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06/uncovered.txt') if l.strip()]
V={}
def v(i,verdict,why,ev): V[i]=(verdict,why,ev)
v('.cargo/config.toml','ok','The `cargo t` alias to forge-t; one owner of how tests run (forge-t.rs exists).','.cargo/config.toml:6 t = "run --quiet -p forge-tests --bin forge-t --"')
v('.config/nextest.toml','finding','Test groups and timeouts chosen by spec-id regexes beside the test modules\' own grouping (DUP drift); the launchers group misses s09_26 which rewrites the shared launch dir (RACE). Timeout arithmetic matches comments (30s x4 = 2 min).','.config/nextest.toml:26 filter = "test(/s06_10[12]_/)"; :31 filter = "test(/s06_(8[4-9]|9[0-9]|100)_/)"')
v('.git-blame-ignore-revs','ok','Formatting-only commit list for git blame; no concept.','.git-blame-ignore-revs:3 de6cae09...')
v('.github/dependabot.yml','ok','Weekly grouped github-actions updates with 7-day cooldown; no Forge concept.','.github/dependabot.yml:5 package-ecosystem: github-actions')
v('.gitignore','ok','Build and docs outputs ignored.','.gitignore:1 /target')
v('.qlty/.gitignore','ok','Keeps only qlty.toml tracked.','.qlty/.gitignore:3 !qlty.toml')
v('.qlty/qlty.toml','finding','qlty config; toolchain 1.93.1 repeated beside rust-toolchain.toml (DUP drift). Rest is qlty init boilerplate (exclude patterns for Godeps, gradlew... that do not exist here): harmless.','.qlty/qlty.toml:76 version = "1.93.1"')
v('Cargo.lock','ok','Generated lockfile.','Cargo.lock:1')
v('CONTRIBUTING.md','finding','Contradicts the repo: "behaviour tests only" while five crates have integration tests; capability tests/recorded answers/--record contradict 05.62 and the CLI. Layout table and World ports section match ARCHITECTURE.','CONTRIBUTING.md:66 Forge has behaviour tests only; :107 every capability carries `tests` (`selected` and `not_selected`)')
v('LICENSE','ok','License text.','LICENSE:1')
v('SPECS.md','ok','Chapter index; all 12 chapter files exist and titles match spec/ files; points to design/adr.','SPECS.md:9 [01 Principles, concepts and glossary](spec/01-principles.md)')
v('rust-toolchain.toml','ok','Toolchain pin; the one owner (qlty copies it, recorded on qlty.toml).','rust-toolchain.toml:2 channel = "1.93.1"')
v('rustfmt.toml','ok','Format config (width 120) as CONTRIBUTING says.','rustfmt.toml:2 max_width = 120')
v('install.sh','finding','Script install route. Own state-root resolution differs from Home::from_env for relative FORGE_HOME/XDG_STATE_HOME (defect); platform triples, asset name, SHA256SUMS parsing and cargo line copied from the launcher/core (DUP drift).','install.sh:102 if [ -n "${FORGE_HOME:-}" ]; then state=$FORGE_HOME/state')
v('npm/stage.mjs','finding','Release staging of npm packages; TARGETS map and archive name copy forge_triple / launcher asset naming (DUP drift).','npm/stage.mjs:13 const TARGETS = { "aarch64-apple-darwin": ["darwin", "arm64"], ...')
v('npm/claude-forge/bin/claude-forge.js','finding','npm launcher: spawns the platform binary; never writes the install marker 12.19 requires (GAP defect); copies the installer and cargo lines (DUP drift).','npm/claude-forge/bin/claude-forge.js:31 const result = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });')
v('npm/claude-forge/package.json','finding','Main npm package; its name is repeated in self_update.rs (part of the DUP drift on install instructions).','npm/claude-forge/package.json:2 "name": "@maximedepachtere/claude-forge"')
v('python/pyproject.toml','finding','maturin wheel of the bare binary: nothing writes the pypi install marker (part of the 12.19 GAP).','python/pyproject.toml:26 bindings = "bin"')
v('docs/scripts/check-pages.ts','finding','Docs build check: pages per rule/policy/capability/catalogue and internal links. Re-derives the site base default (DUP drift with astro.config.ts:105). Setups/tools have no pages, consistent with docs/src/pages.','docs/scripts/check-pages.ts:11 const BASE = (process.env.DOCS_BASE ?? "/claude-forge")')
v('docs/scripts/data.ts','ok','Writes packs.json from `pack dump` (11.38) and cli.json from --help; one owner of the docs data. Finds the root by import.meta.dir while check-pages uses lib/data ROOT: two local roots, same answer.','docs/scripts/data.ts:26 writeFileSync(join(out, "packs.json"), run(["pack", "dump"]));')
v('docs/astro.config.ts','ok','Site config; owns site/base (check-pages copies base, recorded there).','docs/astro.config.ts:105 base: process.env.DOCS_BASE ?? "/claude-forge"')
v('docs/biome.json','ok','Biome lint config for docs.','docs/biome.json:1')
v('docs/bun.lock','ok','Generated lockfile.','docs/bun.lock:1')
v('docs/package.json','ok','Scripts data/dev/build/lint; build runs data.ts then check-pages.ts as CONTRIBUTING says.','docs/package.json:8 "build": "bun scripts/data.ts && astro build && bun scripts/check-pages.ts"')
v('docs/tsconfig.json','ok','TS config.','docs/tsconfig.json:1')
v('docs/public/favicon.svg','ok','Generated by docs/mascot/build.py; used by astro.config.ts:112.','docs/astro.config.ts:112 favicon: "/favicon.svg"')
v('docs/public/logo.svg','ok','Generated by build.py; used by astro.config.ts:111.','docs/astro.config.ts:111 logo: { src: "./public/logo.svg" }')
v('docs/mascot/build.py','ok','Generator of the mascot outputs; forge-mascot.js, logo.svg and favicon.svg are used by the site.','docs/mascot/build.py:203 (public / "logo.svg").write_text(')
v('docs/mascot/mascot.frames','ok','Source frames of build.py.','docs/mascot/README.md:9 `mascot.frames` | The frames. Edit this.')
v('docs/mascot/forge-intro.sh','finding','Generated CLI animation referenced by nothing outside docs/mascot (DEAD).','git grep -l forge-intro -- ":!docs/mascot" -> nothing')
v('docs/mascot/forge-logo.txt','finding','Plain-text logo; README claims README and --version use it; nothing does (DEAD + DOC).','docs/mascot/README.md:12 (README, `--version` output)')
v('docs/mascot/README.md','finding','Accurate for build.py, js component and svgs; false about forge-logo.txt users (recorded with the DEAD finding).','docs/mascot/README.md:12')
v('crates/forge-app/README.md','finding','Stale: Gap about where-rules contradicted by forge-check types.rs; NoteStore::{of_repo,of_user}; audit::case_hits; store items; truncated paragraph. API table matches (servers::serve, self_update, check::refuse_agent exist).','crates/forge-app/README.md:135 it asks no service yet')
v('crates/forge-apply/README.md','ok','Pipeline, Record, diff, write, remove-as-diff, setups and editing claims checked: symbols exist (no missing identifiers), CLAUDE_CODE_MIN Meta, record.toml path matches home.rs:250.','crates/forge-apply/README.md: remove is diff(&Desired::empty(level), ...)')
v('crates/forge-capabilities/README.md','finding','Names forge-hooks (nonexistent crate), HttpPost, PostRequest, config_file (nonexistent); says two gates where spec says three; module table omits gates and error.','crates/forge-capabilities/README.md:4 Two gates')
v('crates/forge-check/README.md','finding','Executors table paths all exist; Engine/Check/TriggerPolicy/AdviceLedger/RunTypes exist; the API example uses a nonexistent Check field `code`.','crates/forge-check/README.md:11 code: &code')
v('crates/forge-cli/README.md','finding','Agent command list misses activate/exec; tour.rs missing from module table; --unit not hidden; HookNotes misnamed. Flow steps match main.rs/launcher (Command::classify ignores --user: still true).','crates/forge-cli/README.md:16')
v('crates/forge-core/README.md','finding','Module list omits failure, lines, template and CatalogueId; invariant says no crate outside has a disallowed_methods exception while forge-tests allows it crate-wide.','crates/forge-core/README.md:15')
v('crates/forge-ecosystems/README.md','finding','Module table matches lib.rs (docker, lsp, python, type_server, typescript); names a nonexistent ConfigureInput in an old-engine porting note.','crates/forge-ecosystems/README.md:23 `ConfigureInput`')
v('crates/forge-extensions/README.md','ok','Every module path in the table exists and lib.rs registers exactly the 22 listed code entries (23 add calls incl. squawk-alembic in the alembic row).','crates/forge-extensions/src/lib.rs:76 r.add::<kind::Check>("docker-nonroot", ...)')
v('crates/forge-guard/README.md','ok','Modules match lib.rs (context and error not listed, minor); MAX_DEPTH = 8 matches "8 levels"; tests/guard.rs exists.','crates/forge-guard/src/line/mod.rs:27 pub const MAX_DEPTH: u32 = 8;')
v('crates/forge-launcher/README.md','finding','Decision/Outcome variants, dispatch/perform/launch, depends only on forge-core: all match; "installed under bin/.forge-<version>.lock" names the lock, not the binary (DOC smell). Its second forge.lock reader is stated as intended (DR9 tracked by other batches).','crates/forge-launcher/README.md:15')
v('crates/forge-model/README.md','finding','Ports ReadFile/Machine/EcosystemCode/ToolConfigs/RepoMemory exist; claims no I/O while ports.rs uses std::fs.','crates/forge-model/README.md:17')
v('crates/forge-packs/README.md','finding','Module table omits catalog, litter and schemas; std::fs only in source.rs holds; public API names exist.','crates/forge-packs/README.md:11')
v('crates/forge-sdk/README.md','finding','Code-kind table and API match (kind re-exported at lib.rs:50, Ports::of); omits the forge-model dependency.','crates/forge-sdk/README.md:4')
v('crates/forge-services/README.md','finding','SUPERVISION numbers match policy.rs (60 s, 5 in 5 min, 30 s, 30 min); names forge-hooks; open need already fixed (first_match); RequestError does not exist.','crates/forge-services/README.md:36')
v('crates/forge-tests/README.md','finding','Spec references off by renumbering (12.42/12.48/12.50/12.51); HttpServer::serve(dir) contradicts serve(handler); "two binaries" heading over three rows; example test names do not exist.','crates/forge-tests/README.md:60 spec 12.42')
v('crates/forge-tools/README.md','finding','Listed modules and symbols exist; seven modules unlisted (format, launch, output, provided, sdk, served, versions).','crates/forge-tools/README.md:8')
v('crates/forge-capabilities/data/selector.yaml','ok','Shipped selector configuration, read once by config.rs:15 include_str (SHIPPED). Its second reader in forge-tests is a recorded DR9 finding (p-batches).','crates/forge-capabilities/src/config.rs:15 const SHIPPED: &str = include_str!("../data/selector.yaml");')
v('crates/forge-capabilities/data/triggers.yaml','ok','Embedded trigger table, one reader triggers.rs:15. Naming Claude Code events/tools outside host is a recorded INV7 finding (p-batches); disclosure duplication recorded too.','crates/forge-capabilities/src/triggers.rs:15 const TRIGGERS: &str = include_str!("../data/triggers.yaml");')
v('crates/forge-guard/tests/guard.proptest-regressions','ok','proptest seed file of tests/guard.rs.','crates/forge-guard/tests/guard.proptest-regressions:1')
v('crates/forge-tests/.gitignore','ok','Ignores unreviewed insta snapshots.','crates/forge-tests/.gitignore:2 *.snap.new')
v('design/benchmark.md','ok','Latency targets outside the spec (ADR 0007); run budgets quoted match policy.rs:246-248 (45/300/1800 s) and spec 08.6.','crates/forge-check/src/policy.rs:246 const EDIT_BUDGET: Duration = Duration::from_secs(45);')
v('design/trials/2026-12-13-python-setups.md','ok','Decision ledger of a trial (design record); no code.','design/trials/2026-12-13-python-setups.md:1')
v('schemas/data/comments.schema.json','ok','G17: Comments doc "comments.<language> (03.58)" matches 03.58 (keys are languages in bundled data); generator title Map_of_Comments.','crates/forge-packs/src/model/data.rs:41')
v('schemas/data/config-formats.schema.json','ok','G17: DataFormat "a file format that Forge reads as data" matches 03.59.','schemas/data/config-formats.schema.json')
v('schemas/data/hook-managers.schema.json','finding','G17: description cites 10.44 (commit pass-through) instead of 03.60/10.40.','crates/forge-packs/src/model/data.rs:60')
v('schemas/data/locks.schema.json','ok','G17: Lock "locks.<manager> (03.57)" matches.','schemas/data/locks.schema.json')
v('schemas/data/test-blocks.schema.json','ok','G17: TestBlock "(03.63): an ast-grep rule object naming a block" matches 03.63.','schemas/data/test-blocks.schema.json')
v('schemas/capability.schema.json','ok','G17: "A procedure or tool the agent may use, selected only when the task needs it." = spec 01 core concept (abridged; omits "never enforces"). No `tests` property, consistent with 05.62.','spec/01-principles.md:17')
v('schemas/catalogue.schema.json','ok','G17: "What the project holds of one kind, listed for the agent." = spec 01 Catalogue (abridged).','spec/01-principles.md:18')
v('schemas/command.schema.json','finding','G17: "about a command line" vs spec "of one command\'s options, subcommands"; title "Command" (no -File like the other 11, its wire shape is model::command::CommandFile: INV1 recorded by p-batches).','crates/forge-packs/src/model/command.rs:460')
v('schemas/ecosystem.schema.json','ok','G17: lists ecosystems, facts, signals, dependency sources, locks, environments, workspaces, libraries, publishing evidence, languages = its 10 properties; spec 01 table says a subset; consistent.','schemas/ecosystem.schema.json properties')
v('schemas/forge.schema.json','ok','G17: "pack selection, decisions, accepted findings, role changes, pack settings" = properties packs/decisions/accept/roles/settings and spec 07 intro.','spec/07-decisions.md:3')
v('schemas/pack.schema.json','ok','G17: "a named bundle of knowledge about one technology. Its id is its directory path." = 02.2 and spec 01 Pack.','spec/02-packs.md:34')
v('schemas/personal.schema.json','ok','G17: "One person\'s own decisions: only `personal`." = 07.20.','spec/07-decisions.md:79')
v('schemas/policy.schema.json','ok','G17: "permissions, command guards, sandbox entries, or a behaviour. Its id is <pack id>/<file stem>" = spec 01 Policy and 04.87.','spec/01-principles.md:409')
v('schemas/role.schema.json','ok','G17: "A named set of repository files." = spec 01 File role.','spec/01-principles.md:300')
v('schemas/rule.schema.json','ok','G17: matches spec 01 Rule and 04.1 (omits tests/fix, abridged).','spec/01-principles.md:454')
v('schemas/setup.schema.json','ok','G17: "A change Forge proposes to the project\'s own files" = spec 01 Setup.','spec/01-principles.md:489')
v('schemas/tool.schema.json','ok','G17: "finds or supplies, drives, reads, audits and may serve. Its id is the file stem." = spec 01 Tool and 06 intro.','spec/01-principles.md:517')
v('scripts/ci/qlty-kept.md','ok','All three kept rows still match code (guard.rs:581 fn, artifact.rs:164 Desired, deliver.rs:39 Delivery).','crates/forge-guard/tests/guard.rs:581')
v('scripts/ci/schema-kept.md','ok','Kept fields read by schema_usage.py:122; reasons cite spec; catalogue.replaces cites 02.20 which names rule, policy, capability, setup only (spec omission, not this file).','scripts/ci/schema_usage.py:122 def kept_fields():')
v('scripts/codemap/.gitignore','ok','Ignores the tool outputs.','scripts/codemap/.gitignore:1 out/')
v('scripts/codemap/page_template.html','ok','HTML template of the codemap measuring aid (not product).','scripts/codemap/README.md')
v('scripts/codemap/README.md','ok','Describes the codemap modules that exist in scripts/codemap.','scripts/codemap/README.md:9')
v('scripts/codemap/transient.txt','finding','Four of five prefixes match no tracked file (DEAD).','scripts/codemap/transient.txt:5 design/rework/')
v('tests/e2e-cc/.gitignore','ok','Ignores transcripts.','tests/e2e-cc/.gitignore:1 out/')
v('tests/e2e-cc/analyze.py','finding','Transcript checks per scenario; names nonexistent forge_core::internals and crates/forge-home (DOC); INTERNAL_REASON prefix matches pre.rs:23.','tests/e2e-cc/analyze.py:19')
v('tests/e2e-cc/transcript.py','ok','Stream-json reader for analyze.py; one owner; no Forge concept copied.','tests/e2e-cc/transcript.py:142 def load(d: Path, name: str) -> Session:')
v('tests/e2e-cc/Dockerfile','ok','Pinned fixture image (digest + snapshot date).','tests/e2e-cc/Dockerfile:7 FROM python:3.13-slim-bookworm@sha256:...')
v('tests/e2e-cc/run.sh','finding','Harness driver; default Claude Code version 2.1.312 and the scenario list are copied in e2e-claude.yml (recorded with the version DUP).','tests/e2e-cc/run.sh:34 claude=2.1.312')
v('tests/e2e-cc/local.sh','ok','Runs run.sh under zsh -ic for the token.','tests/e2e-cc/local.sh:6')
v('tests/e2e-cc/in-container/session.sh','ok','One claude -p session with hook events.','tests/e2e-cc/in-container/session.sh:11')
v('tests/e2e-cc/in-container/setup.sh','finding','Copies CLAUDE_CODE_MIN 2.1.295 as a literal (DUP drift).','tests/e2e-cc/in-container/setup.sh:7 min=2.1.295')
v('tests/e2e-cc/fixture/data/route.json','ok','Fixture data read by dispatch.py.','tests/e2e-cc/fixture/dispatch.py:23')
v('tests/e2e-cc/fixture/dispatch.py','ok','Fixture app (realistic/stopgate scenarios).','tests/e2e-cc/fixture/dispatch.py:1')
v('tests/e2e-cc/fixture/navigation.py','ok','Fixture app module used by hooks and stopgate prompts.','tests/e2e-cc/prompts/hooks.txt:1')
v('tests/e2e-cc/prompts/hooks.txt','ok','Scenario prompt checked by scenario_hooks.','tests/e2e-cc/analyze.py:55')
v('tests/e2e-cc/prompts/internals.txt','finding','Asks for /root/.cache/forge/packs/index and /root/.local/state/forge/notes.json, paths the current layout does not have (recorded with analyze.py DOC).','tests/e2e-cc/prompts/internals.txt:1')
v('tests/e2e-cc/prompts/pip.txt','ok','Scenario prompt; fixture has no requirements.txt so the dry-run fails as a command, which the check (not denied/asked) tolerates.','tests/e2e-cc/analyze.py:76')
v('tests/e2e-cc/prompts/realistic.txt','ok','Scenario prompt for the CI image.','tests/e2e-cc/run.sh:74')
v('tests/e2e-cc/prompts/stopgate.txt','ok','Scenario prompt checked by scenario_stopgate.','tests/e2e-cc/analyze.py:105')
v('tests/e2e-cc/prompts/cargo-flight-dispatch/realistic.txt','ok','Per-image prompt override for the local bench image (run.sh:73).','tests/e2e-cc/run.sh:73 p=$prompts/$(basename "$image" | cut -d: -f1)/$s.txt')
# ADRs
adr={
'0001':('ok','Rules decided by deterministic facts; capabilities selected by a model never enforce: matches forge-capabilities (selector) vs forge-check (rules).','design/adr/0001-rules-are-structural.md:7'),
'0002':('ok','Engine names kinds, packs name things; recorded INV4/DR14 literal findings belong to the p-batches.','design/adr/0002-forge-is-the-engine.md'),
'0003':('ok','No compat; COMPAT findings belong to the p-batches; ecosystems README "Not ported from the old engine" note recorded as DOC.','design/adr/0003-no-backward-compatibility.md'),
'0004':('ok','Pipeline stages match ARCHITECTURE.md; per-stage owners are the inventory\'s subject.','design/adr/0004-one-concept-one-type.md'),
'0005':('ok','Nested packs: 02.15 cycle rule and activation parents-first (forge-model README) match.','spec/02-packs.md:52'),
'0006':('ok','policies/ with own schema (policy.schema.json) and rule ids <pack>/<stem> (04.87).','schemas/policy.schema.json'),
'0007':('finding','Library crates have integration tests (forge-core, forge-model, forge-guard, forge-packs): DRIFT.','design/adr/0007-tests-one-way-real-tools.md:12'),
'0008':('ok','Docs reference generated from spec, schemas and clap (docs/scripts/data.ts, reference/schemas.astro).','docs/scripts/data.ts:5'),
'0009':('ok','Exit enum Done/No/CouldNotRun (+141 closed stdout, 11.16).','crates/forge-app/src/exit.rs:11'),
'0010':('ok','Truth::{True, False, Unknown} judged per unit (forge-model Judge).','crates/forge-model/README.md'),
'0011':('finding','Lists 8 markers; RoleMarker has 9 (formatter_config).','crates/forge-packs/src/model/support.rs:29'),
'0012':('ok','Rule severity and one fix in rule.schema.json; run policy owns fix application (TriggerPolicy).','schemas/rule.schema.json'),
'0013':('ok','Placeholders and one action contract (forge-sdk ActionRequest/ActionResponse).','crates/forge-sdk/README.md'),
'0014':('finding','Capability selected/not_selected cases contradict 05.62 and the schema.','design/adr/0014-tests-required-for-rules-and-policies.md:12'),
'0015':('finding','Selector as a port matches config.rs/selector.rs; "capability tests call it for real ... answers kept in <cache>/selector/" contradicts 05.62 and the mocked selector (recorded with 0014).','design/adr/0015-capability-selector-is-a-port.md:12'),
'0016':('ok','Declined setup written as off with reason "declined at forge apply".','crates/forge-app/src/forge_yaml.rs:13'),
'0017':('ok','source is an ordered list (tool.schema.json source minItems 1, "in order").','schemas/tool.schema.json'),
'0018':('ok','ToolTable resolved once and saved/loaded (forge-tools README resolve row).','crates/forge-tools/README.md:9'),
'0019':('ok','Dialects own config edits (forge-tools config, forge-apply README Editing).','crates/forge-apply/README.md'),
'0020':('finding','Type service per unit socket vs per-repo socket in code and 06.124; serve "through the version launcher" vs Exempt.','design/adr/0020-one-server-lifecycle.md:12'),
'0021':('ok','precedence() one function (forge-guard README).','crates/forge-guard/README.md'),
'0022':('ok','Duties and deferral owned by hook scope::resolve (forge-app README step 2).','crates/forge-app/README.md'),
'0023':('ok','Bash pre-tool entry gets onFailure: block.','crates/forge-app/src/host/hooks.rs:160'),
'0024':('ok','forge.lock + <state>/<repo>/record.toml; remove = diff against empty desired.','crates/forge-core/src/world/home.rs:250'),
'0025':('finding','Install marker and --upgrade match; "every command, serve included, goes through the launcher" contradicts Command::Exempt.','design/adr/0025-version-pin-and-updates.md:12'),
'0026':('finding','14 pack data files still use .forge/builtins/ (renamed data/).','packs/python/data/comments.yaml:3'),
}
for i in items:
    if i in V: continue
    m=re.match(r'design/adr/(\d{4})-',i)
    if m:
        a=adr[m.group(1)]; v(i,a[0],'ADR checked against code: '+a[1],a[2]); continue
    if i=='design/adr/README.md': v(i,'ok','Index of the 26 ADRs; all files exist.','design/adr/README.md'); continue
    if i.startswith('fixtures/samples/'):
        v(i,'finding','DEAD: no reference outside fixtures/ (git grep of fixtures/samples, samples/ and the project name).','git grep -l '+i.split('/')[2]+' -- ":!fixtures" -> nothing'); continue
    if i.startswith('design/ui/'):
        if i.startswith('design/ui/trial/'):
            v(i,'ok','UI trial material (design, not product): installs/links this branch\'s binary or builds the demo project; outside Forge\'s concepts.',i); continue
        v(i,'ok','UI conception material ("Discussion material only: no engine change is decided here", design/ui/README.md:3); not product code.',i); continue
missing=[i for i in items if i not in V]
assert not missing, missing
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06-files.items.jsonl','w') as o:
    for i in items:
        a,b,c=V[i]; o.write(json.dumps({"item":i,"verdict":a,"why":b,"evidence":c},ensure_ascii=False)+"\n")
print(len(items))
