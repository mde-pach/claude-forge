import json
src=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g12-spec-docs.json'))
F=src['findings']; M=src['multi']
V=[]
def f(i,verdict,ev,why): V.append({"claim":f"finding[{i}] {F[i]['code']} {F[i]['severity']} @ {F[i]['at']}: {F[i]['what'][:160]}","verdict":verdict,"evidence":ev,"why":why})
def m(i,verdict,ev,why): V.append({"claim":f"multi[{i}] {M[i]['concept']}: differences {('; '.join(M[i].get('differences',[])))[:200]}","verdict":verdict,"evidence":ev,"why":why})
C='confirmed'
# defects
f(5,C,'crates/forge-core/src/failure.rs:30 `#[cfg(test)] mod tests`; crates/forge-core/Cargo.toml:10-11 `[lib] test = false`; same for forge-ecosystems/src/python/mod.rs:228','Unit tests in library crates with lib test=false: never compiled nor run; INV8 violated and dead.')
f(54,C,'docs/src/content/docs/guide/capabilities.mdx:13 `## The three gates` / :15 `passes two tests` / two-row table','Heading promises three gates, text and table give two.')
f(56,C,'writing-packs.mdx:80 `| level | project (default) or user; root packs only.`; crates/forge-packs/src/wire/pack.rs:12 `#[serde(deny_unknown_fields)] struct PackFile` with no level; schemas/pack.schema.json additionalProperties false','`level: user` is refused at load.')
f(88,C,'scripts/ci/architecture.py:67 `deps = [dep for table, entries in manifest.items() if table in DEPENDENCY_TABLES ...]` (top-level only); scripts/codemap/cargo.py:22 `tables = [manifest, *(manifest.get("target") or {}).values()]`; crates/forge-cli/Cargo.toml:33 `[target.\'cfg(unix)\'.dependencies] rustix`','Two readers of a manifest\'s dependencies; the CI one never sees target tables.')
f(89,C,'scripts/codemap/areas.py:10 PACK_KINDS lacks "catalogues" (has "extensions"); forge-packs/src/load/layout.rs:14 lists "catalogues"; docs/src/pages/reference/schemas.astro:8-20 TITLE no catalogue; packs/python/catalogues/helpers.yaml exists','packs/python/catalogues/helpers.yaml -> part "other" in codemap.')
f(106,C,'crates/forge-launcher/src/pin.rs:89-103 first non-comment line must be `forge = ...` else NoPin; crates/forge-apply/src/record.rs:160-162 `forge: Option<String>` read by serde anywhere','Two readers of forge.lock\'s pin; lock with first key claude_code_min: record reads forge, launcher Unreadable. Note: spec 12.21 mandates first-key-only reading, so the launcher follows spec; the copy and the difference are real. Ledger `at` (forge-launcher/Cargo.toml:1) should be pin.rs:89.')
f(113,C,'crates/forge-app/src/pack/policy.rs:190 `CaseLine { ..., ms: 0 }`; spec/02-packs.md:128 02.67 `ms` (how long the case ran)','Every policy case line has ms 0.')
f(128,C,'crates/forge-packs/src/load/items/setup.rs:64 `order: w.order.unwrap_or(0)`; spec/05:516 `Proposal order; default 100.`; crates/forge-apply/src/setup/propose.rs:304 sort by (order,id)','Default 0 vs spec 100. Today every bundled setup sets order (grep -L order: on setup.yaml finds none), so the input needs a project setup.')
f(151,C,'crates/forge-apply/src/desired/mod.rs:309-321 only plan.capabilities() decides USE_ALLOW; spec 05.99/05.101 hand catalogues to the agent via claude-forge use','A catalogue-only project gets no Bash(claude-forge use *) allow entry.')
f(156,C,'crates/forge-app/src/host/wire.rs:59-71 `safe()` maps to [A-Za-z0-9_-], takes 120; `SessionId::parse(&id).ok()`; crates/forge-core/src/ids.rs:126 `b[0].is_ascii_alphanumeric()`; wire.rs:222 `session: session(...)?`','"(x)" -> "_x_" -> parse refused -> envelope None: the hook event is dropped.')
# drifts
for i,ev,why in [
 (0,'forge-check/Cargo.toml deps forge-tools, forge-services; forge-services deps forge-tools; forge-apply deps forge-tools; ARCHITECTURE.md:40 `a crate depends only on crates of lower layers`; all are layer 4','Same-layer edges.'),
 (1,'crates/forge-launcher/Cargo.toml only [lib]; no src/main.rs; used by forge-app/src/self_update.rs, forge-cli/src/main.rs; ARCHITECTURE.md:56 `A small separate binary`','Library, not a binary.'),
 (2,'Instant::now in forge-app/src/hook/runtime/mod.rs, forge-check/src/run.rs, forge-services/src/socket.rs ...; UnixStream in forge-services/src/socket.rs, forge-ecosystems/src/docker/socket.rs','Clock and sockets outside forge-core; clippy.toml does not disallow Instant::now.'),
 (4,'crates/forge-apply/src/place.rs:217 ".claude/settings.local.json"; desired/mod.rs:31 CLAUDE_CODE_MIN, :333 "enabledMcpjsonServers"; forge-app/src/hook/event.rs:18 `claude = "SessionStart"`','Claude Code names outside host/.'),
 (6,'scripts/ci/architecture.py criteria(): 7 rows; none for layers, INV4, INV8, Instant','Checkable rules unchecked.'),
 (8,'crates/forge-ecosystems/src: lsp.rs, type_server.rs, python/environment.rs, probe.rs, docker/; Cargo description lists more','Owns row understates the crate.'),
 (10,'ARCHITECTURE.md:56 layer "—"; forge-app (5) and forge-cli (6) depend on it; main.rs MAP puts it at 1','Unlayered crate in edges.'),
 (57,'writing-packs.mdx field table: description, when, level, norms, code, settings, tool_off; wire/pack.rs:28 `migrations`','migrations missing.'),
 (58,'writing-packs.mdx:135 `rule, policy and capability`; same page :145 `Capabilities have no cases`','Self-contradiction.'),
 (59,'crates/forge-tests/Cargo.toml:28 `every loaded rule, policy and capability`; crates/forge-app/src/pack/test.rs:88 catalogue_cases','Catalogues run, capabilities have none.'),
 (60,'writing-packs.mdx:142 `A rule without tests is an issue.`; spec/04:335 04.82 exceptions','Unconditional vs exceptions.'),
 (61,'docs/src/lib/types.ts:34,113 level; data.ts:44 `dump[root]?.manifest.value.level ?? "project"`; [...id].astro:59 user branch','Field does not exist in loader; branch dead.'),
 (64,'internals.mdx:31 forge-core ports `(process, git, HTTP, files, environment, clock, home)` vs ARCHITECTURE World `Env · Home · Proc · Git · Http · Clock`; :37 `type service (with its relayed LSP clients)`; :41 `Claude Code adapter`','Copy already differs.'),
 (65,'introduction.mdx:13 `no tool, language or framework is written into Forge\'s code`; forge-check/src/exec/astgrep.rs:19 `LINKED: [SupportLang::Python, Tsx, TypeScript, Yaml]`','Language literals in engine.'),
 (72,'spec/02:123 02.62 `rule and policy`; spec/02:125 02.64 `no_match case none`; spec/04:350 04.84 `no_match case when it reports no error`','Spec self-contradiction.'),
 (74,'crates/forge-tests/tests/forge/main.rs:28 `or of its own layer listed before it in the map`; MAP includes ("forge-hooks",5)','Weaker rule than ARCHITECTURE.'),
 (75,'architecture.py checks only Claude Code tool names; forge-check LINKED grammars untouched','No INV4 check.'),
 (76,'no #[cfg(test)] count in architecture.py; failure.rs/python/mod.rs tests exist','No INV8 check.'),
 (77,'clippy.toml disallowed-methods lists env/Command/SystemTime only; no Instant::now, UnixStream','DR6 gap.'),
 (79,'Cargo.toml:61 `anyhow = "1"`; no crate depends on anyhow; forge-ecosystems/Cargo.toml has no thiserror','DR16 unchecked.'),
 (83,'Cargo.toml:61 anyhow; grep anyhow crates/*/Cargo.toml -> none','Workspace dep unused, unchecked.'),
 (84,'Cargo.toml:8 rust-version = "1.89"; rust-toolchain.toml:2 channel = "1.93.1"','No MSRV job.'),
 (90,'scripts/ci/schema_usage.py:115-118 PyYAML SafeLoader with bool resolver replaced; crates/forge-core/src/yaml.rs:295 resolve_plain','Two YAML scalar resolvers.'),
 (92,'scripts/ci/qlty_gate.py:17 DEFINITION regex, :21 nearest line above; codemap rust_items brace spans','Two answers to enclosing function.'),
 (93,'scripts/ci/architecture.py:24-28 excludes only forge-tests and /tests/; codemap rust.py role() treats cfg(test) modules as test','failure.rs tests module classified differently.'),
 (94,'docs/src/pages/packs/[...id].astro:46 `forge-${pack.id.replaceAll("/", "-")}.md`; crates/forge-apply/src/desired/norms.rs:20 `format!("forge-{}", pack.replace(\'/\', "-"))`','Stem computed twice.'),
 (95,'docs/src/lib/data.ts:35 `parentOf = id.slice(0, id.lastIndexOf("/"))`','Nesting re-derived in docs.'),
 (96,'rules.astro:18, rules/[...id].astro:28, [...id].astro:78 `?? "error"`','Default severity restated 3x.'),
 (97,'internals.mdx:27-45 crate table','Second copy of ARCHITECTURE table.'),
 (99,'.github/workflows/e2e-claude.yml:12 `default: "2.1.312"`, :16 `hooks pip internals stopgate`; tests/e2e-cc/run.sh:34 claude=2.1.312, :52','Copied defaults.'),
 (101,'.github/workflows/ci.yml:87 `bun-version: 1.4.4`, :121 `bun-version: 1.4.2`','Two bun versions.'),
 (102,'forge-check/Cargo.toml:26 python/typescript/yaml; forge-extensions/Cargo.toml:18 python/typescript; forge-tools/Cargo.toml:16 typescript; astgrep.rs:19 LINKED','Grammar set in 4 places.'),
 (103,'crates/forge-check/src/functions/locks.rs:109-125 `LineDiff::compute(Algorithm::Myers...)`; crates/forge-core/src/lines.rs:10 hunks() identical','Copy of the line diff.'),
 (104,'crates/forge-services/src/socket.rs:26 `Sha256::digest(...)`, server.rs:105 `Sha256::new()`; forge-core/src/hash.rs:46 Sha256Hex::of_bytes','Hashing outside forge-core.'),
 (105,'toml_edit used in forge-apply/src/setup/edit.rs, forge-tools/src/config/dialect.rs, forge-ecosystems/src/python/mod.rs, forge-extensions/src/python/pytest_settings/file.rs, typescript/test_runners/edit.rs besides forge-core/src/toml_doc.rs','DR9.'),
 (111,'spec/02-packs.md:81 `<name>.answers.json` (05.64); grep answers.json crates packs scripts -> none besides spec; no 05.64 item','Dangling spec item.'),
 (112,'spec/02-packs.md:239 `Each data name\'s schema is published as schemas/data/<name>.schema.json`; ls schemas/data -> 5 files','Only engine data published.'),
 (114,'spec/02:123 02.62 rule and policy; crates/forge-app/src/pack/test.rs:88 `for l in catalogue_cases(...)`','Catalogue cases omitted in owning chapter.'),
 (115,'spec/03:57 03.15 never matches hidden; :60 03.18 every site; :95 03.39 wildcard matches hidden','Conflict.'),
 (116,'spec/03:239 `rules is allowed only at the two setup sites`; crates/forge-packs/src/model/condition.rs:457 `Site::Norm | Site::Setup | Site::SetupAction`','Three sites in code.'),
 (117,'crates/forge-packs/src/model/condition.rs:395 `#[strum(to_string = "catalogue when")] Catalogue`; spec/03:239 `No other condition site exists`','Site missing from spec.'),
 (118,'spec/03:163 03.56 five data names; spec/01-principles.md:288 glossary four','Conflict.'),
 (119,'spec/02:46 02.9 vs spec/03:42 03.3 exceptions for unit/facts atoms','Restatement drifted.'),
 (121,'spec/02:125 02.64; crates/forge-app/src/pack/judge.rs:287 `Expect::NoMatch | Expect::Fails => (errors == 0, ...)`','Code follows 04.84.'),
 (122,'spec/03:49 03.10 `reports the rule\'s skip note ... with the reason tree`; crates/forge-check/src/outcome.rs:64 `Skip::Unmet(None) => None`','Silent skip vs note.'),
 (123,'crates/forge-packs/src/load/checks.rs:57 `s.when.time() != EvalTime::Run`; condition.rs:305 Env/LocalFile/Environment atoms are Run without being machine facts (spec/03:25 definition)','Code accepts unmet with a bare env atom.'),
 (124,'spec/04:316 04.130; crates/forge-check/src/exec/shell.rs:98 `exited {status} ({why})`','Code follows 08.33.'),
 (129,'spec/05:434 `tests.selected`; crates/forge-packs/src/wire/capability.rs CapabilityFile has no tests field (deny_unknown_fields)','Formats lists a refused field.'),
 (130,'spec/01:312 glossary `three tests ... active, available, relevant`; :224 candidate `active, available`','Glossary vs chapter 05.'),
 (131,'crates/forge-packs/src/load/items.rs:216 only `r.description.starts_with("Advice")`','Messages not linted.'),
 (134,'crates/forge-app/src/hook/runtime/planning.rs:221-222 `CommandModels::from_catalog(self.catalog()?)`; :71 catalog() loads','No build-time index.'),
 (135,'crates/forge-model/src/memory.rs:20 Identity + :35 RACY_NS; crates/forge-tools/src/versions.rs:20-30 Identity(path|size|mtime...)','Two file identities: also a code DUP.'),
 (136,'spec/01:481 glossary `types, lsp or mcp`','Conflict with 06.'),
 (137,'crates/forge-tools/src/resolve.rs:208 `not enforced: no Forge tool file covers {tool} {version}`; crates/forge-app/src/report/sources/tools.rs:96 `{tool} {version}: no Forge tool file covers it (...)`','Two texts for one fact.'),
 (141,'spec/09-session.md:504 `outside scratch search | 6 levels, 5000 entries, 200 ms`; crates/forge-app/src/hook/runtime/mod.rs:410 only classifies; no 5000 literal in product crates','Budget without code.'),
 (142,'spec/09:37-38 delivered prompt = <agent-message or <task-notification>; spec/05:170 five prefixes; crates/forge-capabilities/src/digest.rs:104 six incl. <command-message>; host/wire.rs:180 uses it for the turn','Three lists.'),
 (143,'crates/forge-app/src/host/wire.rs:180 `forge_capabilities::is_claude_code_message(p)`; digest.rs:104 the list','Claude Code knowledge in forge-capabilities (INV7).'),
 (144,'crates/forge-app/src/host/hooks.rs:54 `..., 180)`, :70 `60)`; crates/forge-app/src/hook/budgets.rs:91 `PRE_TOOL_TIMEOUT ... from_secs(180)`, :93 POST 60','Two copies of hook timeouts.'),
 (147,'spec/09 09.54 vs 09.63 quoted text','Spec conflict (text level).'),
 (149,'crates/forge-apply/src/diff/mod.rs:131-134 `(Level::Project, Audience::Machine) => Consent::None, _ => Confirm`; spec/10:73 10.9','User-level machine entries need consent in code.'),
 (150,'spec/10:226 10.79 text','Printed text contradicts the kept writes (spec-level).'),
 (157,'spec/01:384 `Pack cache: ... parsed packs`; home.rs has no such path','Undefined in code.'),
 (158,'crates/forge-core/src/world/home.rs:200 launch_root, :234 memory_file; crates/forge-app/src/activate.rs:109 activation.json; spec/12 Formats rows lack them','Layout gaps.'),
 (159,'crates/forge-check/src/run.rs:205 `repo_state.join("rules")`; scratch.rs:16 `join("runs")`; forge-services/src/server.rs:90 `.starting`; forge-tools/src/provision.rs:408 `join("tools").join("failures.json")`; activate.rs:109','State paths joined outside Home.'),
 (161,'spec/11 Formats <note> / 11.26 {kind, rule,...} / 09 notes file {at,...}','Three shapes.'),
 (162,'crates/forge-core/src/output.rs:191 enum NoteKind; crates/forge-sdk/src/action.rs:487 enum NoteKind same six','Two enums.'),
 (166,'crates/forge-tests/tests/forge/main.rs:34-52 MAP with ("forge-hooks",5), ("forge-launcher",1), ("forge-tests",7)','Three layer maps.'),
]: f(i,C,ev,why)
f(78,C,'architecture.py criteria() and clippy.toml: no rule for bare durations','DR13 unchecked (absence verified by reading the 7 criteria).')
f(80,C,'architecture.py criteria(): no lifecycle check','Absence verified.')
f(81,C,'architecture.py criteria(): no inline-if/catch-all/message-match check','Absence verified.')
f(82,C,'architecture.py: only regex `"(Bash|Edit|...)"` outside host/; forge-app/src/hook/event.rs:18 SessionStart passes','INV7 partially checked.')
f(85,'unsure','docs/src/components/forge-mascot.js header; ci.yml','Not checked whether any CI step regenerates it; plausible.')
f(86,'unsure','.github/workflows/ci.yml matrix not fully read','Not verified.')
f(87,'unsure','.github/workflows/ci.yml:41 `pip install --quiet pyyaml` unpinned (confirmed); :43 qlty-action pinned by SHA v2.8.1 (CLI version it installs not verified); bun 1.4.4 vs 1.4.2 confirmed','Two of three parts confirmed; the qlty part is doubtful because the install action is SHA-pinned.')
f(98,'unsure','docs lifecycle pages not compared line by line with 08.6','Only the commit-ci ratchet row was checked (see multi[13]).')
f(133,C,'spec/05 05.1 `A norm without when holds in every unit where its pack is active` vs Definitions Norm holds with span','Text gap.')
# smells sample (>=1/3)
for i,v,ev,why in [
 (3,C,'crates/forge-cli/src/tour.rs 781 lines; ARCHITECTURE.md:57 `No logic of its own`',''),
 (7,C,'crates/forge-app/src/hook/decide/mod.rs:484 `pub(crate) fn decide(ctx: &Ctx<\'_>) -> Decision`; ARCHITECTURE.md:33 `decide(event, scope, state, plan)`',''),
 (9,C,'ARCHITECTURE.md:79-95 16 design rules restating INV2/3/4/6/7/8',''),
 (11,C,'crates/forge-core/src/release.rs, archive.rs exist; Owns row lacks them',''),
 (12,C,'crates/forge-core/src/template.rs exists; Owns row lacks it',''),
 (15,C,'crates/forge-core/src/world/debug.rs exists',''),
 (16,C,'crates/forge-core/src/lines.rs exists; not in Owns',''),
 (55,C,'crates/forge-capabilities/Cargo.toml:3 `the three gates ... capability tests`',''),
 (62,C,'docs/src/pages/reference/cli.astro:16 lists use, pack validate, pack test; spec/11:136-137 also pack dump, activate, exec...',''),
 (63,C,'schemas.astro:8-20 no catalogue; architecture.py:6 `the schemas example`',''),
 (66,C,'commit-ci.mdx:54 `matches listed as advice`; spec/08 08.6 base-relative enforcements full-report `not applicable`','Docs vs spec text; code behaviour not checked.'),
 (67,C,'README.md:27 `cargo install --locked`; getting-started.mdx:18 without; spec/12:36 without',''),
 (68,C,'README.md `forge use <name>` | Prints a capability\'s text`',''),
 (69,C,'scripts/ci/schema_usage.py:1 `simplicity.py\'s schema-usage criterion`',''),
 (70,C,'scripts/ci/architecture.py:6 `the directory the schemas example wrote`; schemas written by crates/forge-packs/tests/schemas.rs',''),
 (71,C,'Cargo.toml:76-77 `the shared build directory of parallel agents`',''),
 (73,C,'crates/forge-app/Cargo.toml:3 lists check, types, self update',''),
 (91,C,'scripts/ci/schema_usage.py:144-145 `except ImportError`; :162 `except yaml.YAMLError: continue`',''),
 (107,C,'Cargo.toml:61 `anyhow = "1"` (ledger line 67 is off); :26 forge-cli path dep; no crate lists anyhow or forge-cli as a dependency',''),
 (108,C,'grep of docs/src outside custom.css: forge-status, forge-chip, forge-effect, fs-, forge-cond, forge-rows -> no use; only forge-props/crumbs/context/hero-mascot used',''),
 (109,C,'crates/forge-extensions/Cargo.toml: serde_json in [dependencies] and [dev-dependencies]; lib test=false; no tests/',''),
 (110,C,'crates/forge-tests/Cargo.toml:44 `libtest-mimic = "0.8"`',''),
 (132,C,'spec/05:261 `duplicate-relevant`; crates/forge-packs/src/load/items.rs:232 `has the same relevant statement (05.65)`',''),
 (139,'unsure','spec/02:70 02.29 `.forge/commands/<id>.yaml`; spec/06:183 06.8 project pack `commands/<cmd>.yaml`','Two override paths may both exist (project layer and project pack); restatement but not necessarily a conflict.'),
 (140,C,'spec/06:824-825 06.142 points to 09 and 10',''),
 (145,C,'crates/forge-app/src/hook/budgets.rs:107 `catalogue_lines: 40`; spec 09 Budgets table has no catalogue row',''),
 (152,C,'spec/10:249 10.84 `the tools of 06.98`; spec/06:576 06.98 is the cache-only note; :578 06.99 lists installs',''),
 (160,C,'spec/11:8 `a finding, a capability or a note`; spec/01:376 four kinds; ARCHITECTURE.md:26 four',''),
 (165,C,'CONTRIBUTING.md:83 `Two test binaries`; crates/forge-tests/README.md:31; test targets: forge, packs, refusals (forge-cli/tests), core, guard, conditions, schemas',''),
 (167,C,'crates/forge-tests/tests/forge/main.rs:47 ("forge-hooks", 5); no crates/forge-hooks',''),
]: f(i,v,ev,why)
# multi differences
m(3,C,'crates/forge-core/src/yaml.rs:295-303 `.inf` -> Value::Null; number(): `0o` radix 8; plain digits parsed as decimal (0755 -> 755); PyYAML SafeLoader (1.1) gives 493 for 0755 and str for 0o17','Differences hold.')
m(4,C,'scripts/ci/qlty_gate.py:17-25 nearest definition regex above line','Plausible for the stated inputs; regex includes struct/enum so a line after a struct picks it.')
m(6,'refuted','crates/forge-apply/src/desired/norms.rs:101-104 `if dirs == pack_dirs { return forge-<stem>.md }` (hash only when a norm holds in a subset of the pack\'s units); docs [...id].astro:172 `to {normsFile} (or a per-unit norms file)`','The stated input (pack active in a narrower unit set) still gets forge-<id>.md; the docs page mentions per-unit files. The DUP of the stem (finding 94) stands; the stated difference does not.')
m(12,C,'spec/02:118 02.60 `a rule without tests is a load issue (04.82)`; spec/04:335 exceptions; writing-packs.mdx:142','02.60 cites 04.82 so it may be read as a reference; writing-packs.mdx is unconditional.')
m(13,C,'commit-ci.mdx:54 vs spec/08 table row `base-relative enforcements ... not applicable`','Text difference; code not checked.')
m(15,C,'cli.astro:16 vs spec/11:136-137','pack dump omitted.')
m(20,'refuted','tests/e2e-cc/run.sh:22-27 `Building the binary on macOS ... cargo-zigbuild` and `On Linux: musl-tools and plain cargo build ..., as release.yml`','run.sh documents zigbuild for macOS hosts and points to release.yml\'s recipe for Linux: two hosts, not two recipes for one. The workflow-to-workflow step copy (finding 100) stands.')
m(22,C,'pin.rs:89-103 vs record.rs:160','See finding 106.')
m(27,C,'CONTRIBUTING.md:83; forge-tests/README.md:31-36; tests dirs: forge-cli/tests/refusals.rs, forge-core/tests/core.rs, forge-guard/tests/guard.rs, forge-model/tests/conditions.rs, forge-packs/tests/schemas.rs','README table omits guard.rs and schemas.rs.')
m(28,C,'README.md:27 vs getting-started.mdx:18 vs spec/12:36','')
m(29,C,'architecture.py:6','')
m(31,C,'digest.rs:104 six prefixes; spec/05:170 five; spec/09:38 two','')
m(32,C,'hooks.rs:54 and budgets.rs:91','Nothing ties them.')
m(33,C,'versions.rs Identity(path,size,mtime of link and real); memory.rs ctime/inode/mode + RACY_NS','Same-size replacement within mtime granularity: versions.rs keeps stale.')
m(34,C,'resolve.rs:208 vs tools.rs:96','')
m(37,C,'wire.rs:59-71; ids.rs:121-127','Also 120 vs 128 cut.')
m(38,C,'setup.rs:64','')
m(39,C,'desired/mod.rs:309','')
m(40,C,'diff/mod.rs:131-134','Consent::Confirm for (User, Machine).')
m(42,C,'spec/11:8 vs spec/01:376','')
m(44,C,'outcome.rs:64; checks.rs:57','')
m(45,C,'shell.rs:98','')
m(46,C,'condition.rs:395,457','')
m(47,C,'spec/03:57,60,95','')
m(48,C,'wire/capability.rs CapabilityFile','')
m(50,C,'ls schemas/data -> 5','')
m(51,C,'planning.rs:221-222','')
m(52,C,'spec/09:504; runtime/mod.rs:410','')
m(54,C,'policy.rs:190','')
m(55,C,'items.rs:216','')
m(57,'unsure','spec/02:70 vs spec/06:183','Two mechanisms (project layer .forge/commands and project pack commands/) may both be real; not a contradiction by itself.')
m(59,C,'spec/02:46 vs spec/03:42','')
m(60,C,'spec/02:76 `rejected` vs spec/06:169 `fail the build`','')
m(67,C,'spec/10:249; spec/05:356; spec/06:576-578','')
missed=[
 "DUP/difference (docs-ci manifest, report family): crates/forge-app/Cargo.toml depends on imara-diff and crates/forge-app/src/report/unified.rs:10 computes its own line diff with `Diff::compute(Algorithm::Histogram, &input)` while forge-core/src/lines.rs:10 (08.12, 'the one diff that says which lines a change added or removed', 'git's Myers') uses Algorithm::Myers. For texts where Histogram and Myers pick different hunks (e.g. moved/repeated lines), `forge diff`'s displayed hunks differ from the lines the runs judge as added/removed. The ledger only notes 'imara-diff ... directly' in the forge-app manifest concept, with no finding.",
 "DUP (docs-ci): scripts/ci/schema_usage.py:13 KINDS is a fourth copy of the pack kind directories (forge-packs/src/load/layout.rs:14, codemap areas.py:10, schemas.astro TITLE); finding 89 mentions it but the multi[2] differences omit that schema_usage KINDS lacks `data` while layout.rs has it (data files are skipped by the schema-usage criterion, though their schemas are published).",
 "DOC drift: docs/src/content/docs/contributing/writing-packs.mdx field table (line ~77-85) and the CapabilityFile wire (crates/forge-packs/src/wire/capability.rs) - spec 05 Formats lists `tests.selected` while docs say 'Capabilities have no cases' (writing-packs.mdx:145): docs agree with code, spec Formats is the odd one; ledger finding 129 covers spec only.",
 "ARCH drift: crates/forge-sdk/Cargo.toml depends on forge-model and forge-packs; ARCHITECTURE Owns row for forge-sdk ('the contract pack code is written against') and INV1 ('wire types only inside forge-packs, downstream works on the Catalog') do not state that the pack-code contract crate exposes Catalog/model types to layer-3 pack code; ledger concept note calls it 'consistent' without checking what forge-sdk re-exports.",
 "ERR/LIT (docs-ci): crates/forge-app/src/host/wire.rs:61 `take(120)` is a bare length limit that differs from spec 12.46's 128 bytes and from ids.rs:125 `b.len() <= 128`; listed only as a side remark in multi[37], no LIT finding."
]
json.dump({"verdicts":V,"missed":missed},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g12-spec-docs.json','w'),indent=1)
import collections;print(len(V),collections.Counter(v['verdict'] for v in V))
