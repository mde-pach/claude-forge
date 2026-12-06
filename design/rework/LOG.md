# Rework log

Newest last. Each entry: what was done, by whom (me / agent), what's next. Decisions are in [PLAN.md](PLAN.md).

## 2026-12-05

- Created branch `forge/rework` from `main` (3525c260). `cargo clean` of the shared target (13 GB; disk was at 95 %).
- Audits copied to `design/audit/`; `spec/notes/` moved to `design/notes/`; the old spec moved to `design/old-spec/`
  as reference material only (deleted at R5).
- Wrote `design/rework/PLAN.md` (decisions D1–D7, triage, concept model, vocabulary, pack format v2, crate map,
  design rules, test and spec rules, checklist).
- Next: R0 — spec chapters written in parallel by agents from PLAN.md, then a consistency review.
- R0 started: 6 agents writing spec chapters in parallel (01+07+11+12 · 02+03 · 04+08 · 05 · 06 · 09+10), each also
  writing `design/rework/spec-notes/NN.md` (shared terms, cross-refs, ADR candidates, open questions).
- Meanwhile (me): ADRs 0001–0008 in `design/adr/` (structural rules, engine vs packs, no compat, concept=type, nested
  packs, policies, tests one way, spec is the reference); `ARCHITECTURE.md` (code map, layers, invariants).
- Execution strategy decided for R1–R4: move old crates to `old/crates` (reference only, excluded from the workspace)
  and build the new workspace fresh, contracts first, in waves by layer; behaviour tests written from the spec in
  parallel with the code; pack migration in parallel once the formats are fixed. One shared CARGO_TARGET_DIR.
- R0 first draft done (12 chapters, ~55k words, ~900 numbered behaviours) and committed. Open questions and
  conflicts from the six chapter notes resolved by me in `design/rework/R0-resolutions.md` (48 items); a
  consistency-pass agent applies them across the spec and writes `R0-consistency.md`.
- R1 started in parallel with the consistency pass: old code moved to `old/` (`old/crates`, `old/schemas`,
  `old/lifecycle`, a copy of the packs in `old/packs`) — reference only, excluded from the workspace, deleted at R5.
  New workspace `Cargo.toml` (16 crate names, version 0.7.0-dev) with `[workspace.lints]` and `clippy.toml`
  enforcing PLAN §6 (no env/process/clock outside ports, no bool soup, no unwrap, unreachable_pub).
  Installed cargo-nextest (brew). Agents: forge-core (outputs, ids, World ports, utilities) and forge-tests
  (fixture layer, shared tool cache, hook-session driver, nextest config).
- R1: forge-core and forge-tests (harness, `cargo t`, shared tool cache under `<target>/forge-test-cache`) committed,
  clippy-clean. `vars_os`/`current_dir` added to the disallowed methods.
- R0 consistency pass done and committed (all 48 resolutions applied, glossary ~300 terms, renumbering, 24
  contradictions settled, spec/README.md, design/benchmark.md). Its 9 leftovers settled as resolutions 49–57.
- Wave 2 running in parallel: R0 finish (items 49–57 into the spec + ADRs from the candidates), forge-packs (Catalog),
  pack migration to v2 (packs/, scripts + REPORT in design/rework/migration/), forge-launcher.
- R0 done: resolutions 49–57 in the spec; ADRs 0009–0026 (exit codes, one Condition, role markers, severity/fix, placeholders, selector port, setups, tool source, server lifecycle, policy precedence, record/remove, version pin, vocabulary renames, …).
- R1: forge-launcher committed (pure `decide` + `perform`). Its spec gaps settled as resolutions 58–62; to fold into spec 09/12 in the next spec batch. TODO when forge-cli is built: `current_exe` into the Env snapshot; route `internal download-forge`.
- R4 groundwork: packs/ migrated to v2 by script (design/rework/migration/migrate.py rebuilds from old/packs; 1,443 files: 231 packs, 720 rules, 92 policies, 146 capabilities, 65 tools, 68 command models, 18 setups) and committed. 11 format gaps settled as resolutions 63–73 (sent to the forge-packs agent). Agent folding 58–73 into the spec, re-running the migration with the new forms, writing REPORT.md.
- Spec has 58–74; migration clean (check.py ok); REPORT.md written (41 code: entries to port). R64 settled as `in: unit | project`.
- R2: forge-packs committed (Catalog::load collects all issues; packs/ loads with 56 errors, 41 of them 'code not compiled' pending the registry). Its gaps settled as 75–80. Wave 3 running: packs+spec to load clean · forge-model · forge-guard · forge-sdk+forge-ecosystems · forge-tools.
- Packs load with only 02.40 (unported code) + 4 × 02.38. TODO forge-packs follow-up: reader `keep` and
  `files_via: {data}` count as reading data; R76 id-collision check; document grep `column`; align R79 with 04.129;
  `test-blocks` data must be named by its consumer (extension) or dropped. Dropped `tool_runs.node_run` loses
  Playwright-under-Bun runtime — revisit when porting the playwright pack's run.
- R2: forge-model, forge-guard committed (guard: 790/792 policy tests pass; 47 need facts). Resolutions 84–96. Queued after the forge-packs follow-up: guard follow-up for 89–96 (packs format + guard + migrate.py).
- forge-tools committed (ruff via uv and gitleaks via verified release resolved for real). Resolutions 97–104; queued with 89–96 for the follow-up after the forge-packs follow-up.
- Wave 4 (L4) running: forge-check · forge-services · forge-capabilities · forge-apply. Also running: forge-extensions port, forge-packs/core follow-up (R76/79/85/86). Queued: guard+tools follow-up (R89–104).
- forge-extensions committed (20 checks, 3 setup actions; packs load with only the 2 type-service entries missing). Resolutions 105–107 queued with 89–104.
- forge-packs/core follow-up committed (Finding.related; role globs per unit; data readers; id collisions). Resolutions 108–110. Follow-up agent running on 89–110 (packs, guard, tools, sdk, extensions, migrate.py, spec) while the four L4 crates are written.
- forge-capabilities committed. Core gained `Home::config_root` (R52; `selector_configuration()` now under it) and `Http::post_json(&JsonPost)` returning status+body; the selector uses them (its private HttpPost trait dropped). Lesson: agents' scratch workspaces must use unique paths — two sharing one path with the shared target dir produced stale-crate errors.
- forge-services committed (type service and LSP hub exercised for real). Resolutions 111–117. Agent on core `spawn_piped` + services wiring + spec 111–114. Queued after the 89–110 follow-up: 116 (SDK LanguageClients port, ty/typescript into forge-ecosystems), 117 (glob candidate paths in forge-tools).
- forge-apply committed (6 fixtures: apply idempotent, remove restores byte for byte). Resolutions 118–124; 118/122/123 queued (tools+apply) after the 89–110 follow-up.
- Behaviour tests started from the spec in parallel (3 agents: ch 02–05, 06–08, 09–12) — compile now, run once forge-cli exists. Next: forge-hooks + forge-app when forge-check lands, then forge-cli.
- 89–110 follow-up committed (guard: 787 policy tests pass, 0 fail; packs load with only the 2 type-service entries). R108 amended: `in: project` = the unit's project root (03's term), not the repo root — forge-packs RoleAnchor::ProjectRoot, forge-model role matching. forge-check told to adopt SDK request fields, per-process ToolTable, Finding builders. TODO: delete ToolTable::save/load after forge-check.
- Core `spawn_piped` + services wiring committed: LSP hub restart and MCP proxy (uvx mcp-server-time) exercised for real. Agent on R116 (SDK LanguageClients, ty/typescript type-service code into forge-ecosystems).
- forge-check committed (ruff findings for real; commit runs judge staged only). L5 running: forge-hooks · forge-app · forge-check completion (keys/files, base-tree rerun, engine functions, interrupts). TODO: PackTools timeout (SDK) so extension tool calls respect run budgets.
- R116 committed: bundled packs load with ZERO errors; ty type service answered 5/5 for real. Left: ty 'untyped packages as Any' (needs a ty operation + ConfigureInput settings).
- Tests 02–05 committed (63 + 61 + 130 + 63). TODO (test pass 2, after the CLI exists): selector-dependent 05
  behaviours (05.19–33, 35, 44, 45, 48, 50–56, 62, 64) written against the real selector (R23: real key in the test
  env, no fake); pty helper for 05.70; harness accessors (status sections/notes, config root). Ambiguities to settle:
  03.54, 04.104 vs 06, 04.94 case format, 04.119, 04.54/59/63 placeholder texts, 05.3 hash input.
- R117/118/122/123 committed (formatters via forge-tools; dialect remove_include; key paths as segments; ToolTable save/load gone). Note to self: commit with explicit paths only (`git commit -a` for the log swept agents' in-progress files into log commits).
- forge-check completion committed (keys, files, test-edits verified for real; signal handling via signal-hook in forge-check). Rate limit hit at ~16:30; hooks/app agents resumed after reset. TODO: OpInputs env vars (PYTHONPATH) so base-tree reruns don't fall back; 04.54 setup edit.
- Tests 06–08 committed (131 + 51 + 65). Harness wishes (to build in test pass 2): pty, interrupt mid-run, background
  `forge serve` + socket talk, repo id, cold cache, validate issues accessor, facts/notes state paths. Ambiguities:
  06.50 vs 08.31 (timeout: note or finding), 06.51, 06.53, 06.119, 07.5, 08.30, 08.33, JSON shapes (json.items,
  attribute key 06.76/83).
- Tests 09–12 committed (104 + 71 + 37 + 41). All chapters: 817 behaviour tests written, none run yet (no binary). Running: spec ambiguity settlement (all test authors' lists) · harness helpers pass 2 (pty, interrupt, background serve, accessors, real-selector fixture; then the selector/pty/interrupt tests) · forge-hooks · forge-app.
- R125–R151 settled (test authors' ambiguities); spec updated. Code follow-ups: R135 (user-level decision `user`, forge-app), R140 (tool runs `runtime`, packs wire), R151 (report JSON in 11 Formats → forge-app).
- forge-hooks committed (sanity: rm -rf / denied at user level; ruff findings held then given at batch end; Stop blocks once). Gaps queued: post-tool-types (09.66–68), test-edit approval (09.50–51), files-outside mirror (09.60), type service registration at first SessionStart, 09.30 note text, notes/hooks.json format into spec, capability gate's 'not of an active pack'.
- forge-app committed (sanity: apply→status→check→remove on fastapi-app sample, setup accepted, reviewer kept). Resolutions 152–163 queued until forge-cli lands (they touch app/apply/services/guard/sdk/model). forge-cli agent running.
- Harness pass 2 committed. Selector tests need TYPESAFE_API_KEY (fail without). 05.29–32/35/45 use a loopback endpoint that records the request and returns an unusable answer (they test Forge's request and failure handling, not the selector); 05.20 not written (needs an answer the real selector won't give).
- forge-hooks gaps closed and committed (sanity used a stub type service — real ty run to be covered by behaviour tests).
- forge-cli committed: the binary runs (apply/status/check/diff/remove, hooks, pack validate, launcher note). Gaps: serve's Prepare stub (needs forge-app wiring public), .mcp.json server entries, NoteStore::record private, adapters duplicated from forge-app. First full behaviour-suite run started.
- Run 1 (first full suite): forge 552/854 pass; pack rule/policy cases 2,886/4,235; capability cases 0/609 (no TYPESAFE_API_KEY). Details design/rework/test-runs/run1.md. Triage wave started.
- Owner: tests must not use a real selector key or real API calls. R164 (loopback selector in the harness), R165 (recorded answers for pack capability cases; `--record` only by hand). Overrides R23.
- R164/165 in: loopback selector fixture; recordings beside capabilities; forge-packs accepts `<name>.answers.json`. forge-app's pack-test part commits with the app follow-up (its tree is mid-edit).
- Triage done for 02–05 (76 left: code), 06–08 (69 left), 09–12 (28 code). R166–R189 settled. Code-fix wave by crate owner: forge-packs agent started (migrate.py held until pack triage ends). Next when the app follow-up ends: check+model · app+cli+apply · hooks+tools+core+launcher+guard+install.sh+harness.
- App/CLI follow-up committed (serve real, .mcp.json servers, audits, type services in check; suite then 587/855 with packs mid-migration). Code-fix wave running: forge-packs · check+model · app+cli+apply · hooks+tools+core+launcher+guard+services+capabilities+ecosystems+install.sh+harness. Pack-case triage still running.
- check+model fixes committed (s03/s04/s08 184/257 mid-fix; many s08 failures are fixtures lacking tests — fixture agent on it). Leftovers for the next triage: s11_26 vs 08.20, s04_48 (no code), s08_45 (ty.yaml regex), workspace-protocol (project-root listing), s04_19/s03_5a/s04_70/s04_85 unconfirmed; stand-in-configured patch sent to app agent.
- app+cli+apply fixes committed. Round-2 leftovers: s10_13 (03.16/03.52 vs 10.13), s06_111_a (python/ruff pack), s05_90 (ruff version unreadable), s11_26 (check), s12_41 (packs), s04_54 (hooks), R180 (forge-core note subject), R190 (pack test deps install), stand-in-configured patch (model + hooks parts).
- R157 amended to the fixture form (no {text, path}). Round 2 must: enforce it in forge-packs (plain text only for a one-literal-path scope), state it in spec 04's test format, make the pack-test runner use the fixture path, convert bundled text cases via migrate.py.
- Pack cases after app fixes: 1,336/4,292 failing (no gain yet): 757 `where` rules (type service in pack test → forge-check), 203 need R190, 66 tools missing, 197 unanalysed. Round 2 priority.
- Pack-test runner fixed (case paths, pack activation, type services started, inactive reason); counts unchanged because 757 `where` cases need forge-check to ask the type service, 203 need R190 (write-deps code kind missing), 66 tools, 197 unanalysed. Removed a unit test an agent added to forge-app. TODO R5: a guard test that rejects #[test]/#[cfg(test)] in library crates.
- Misc-crate fixes committed (hooks, guard, launcher, tools, core, SDK WriteDepsFn, install.sh, harness bun helper). Round 2 running: check+model (type service for `where` rules: 757 pack cases) · packs+ecosystems+R190 deps install+R157 amended · core R180 + hooks leftovers + s10_13 spec conflict. Fixture-tests agent still running.
- Disk at 95% (12 GB free after deleting stale test temp dirs). target/ is 12 GB from many scratch-workspace builds: `cargo clean` when agents are idle after round 2.
- Fixture tests committed. Suite now 430/855 only because bundled packs still hold plain text cases the amended 04.83 refuses (round-2 packs agent converts them via migrate.py).
- Core/hooks round 2 committed: R180 done; R192 (s10_13); chapters 09–11 213/216.
- STOPPED HERE (usage limit). Still running when stopped: round-2 forge-check+model (type service for `where`
  rules) and round-2 packs (R190 deps install, pack fixes, no-finding triage) — their work is uncommitted in the tree.
  Next: commit those after checking they build; s04_54 (public single-action edit in forge-apply for hooks);
  s06_96_d fixture (cold apply --yes with FORGE_NO_DOWNLOAD=1); forge-app pack.rs:562 clippy; run 2 of the full
  suite + pack cases; `cargo clean` (target 12 GB, disk 95%); then R5 (docs, README, CI with nextest, guard test
  against unit tests, benchmark, delete old/, merge).
- s04_54 + s06_96_d fixed and committed. Unasked side change in that commit: `toml` setup keys read string values as TOML text — review in round-2 triage. Stopped a 3h `--test packs` nextest run (each trial process re-ran the whole pack test: harness cache has no lock; lock fix drafted, awaiting owner).
- 23:13 cleanup: owner saw agents stuck. Found: 8 orphan `pack test` processes from the stopped nextest run; leaked `serve types` + ty servers (ppid 1) — BUG: a type server outlives its parent/idle; a full `pack test --json` running 2h53 (type service per case) — BUG: pack test must share one type service per language across cases. Killed them; stopped 3 finished agents held open by leftover shells. Rule for agents: targeted `pack test <ids>` only, never a full run or `--test packs` while iterating.
- check+model round 2 committed: `where` rules ask the type service (11/11 on two rules), readers, workspace-protocol, R193, pack test stops each case's services. R194 (one case repo per language → one type service) queued for round 3 with: s04_19 (packs: accept_hint with hint), s03_5_a (app status deferred reads env), s04_70 (ruff reader no code), s04_85 (pack runner code cases → audit), stand-in patch (model + app not_in_effect + build_with callers): /private/tmp/claude-503/s/451711510412/scratchpad/model-standin-applied.patch
- Packs round 2 committed (R190 deps install, 270 case deps, 30 negation-only scopes fixed; no-finding group 196→113 failing on targeted runs). R195 (no pack cache), R196 (declare all deps, install only what tools read). Round 3 running (both with hard rules: targeted runs under timeout, report ≤60 min): pack-test runner (R194 shared case repo per language, R196, stand-ins/tool config layer in pack test, s04_85/19/70, s12_41) · model/app/check/launcher (stand-in configured R88, s03_5_a, s08_45, s05_90, review the toml setup change).
- Round 3 committed: R88 stand-ins via build_with, s03_5_a, s08_45, s04_19/42/47/54/70, s12_41, R194/R196 in pack test (untimed), R170 typed values. Left: s04_85 (tool-only rule cases judged by the audit, forge-app audit.rs), no-test-edits pack, R197 (agent running). Next: run 2 (full suite + full pack test, timed).
- Round 6 committed (R207–R212). Re-run of the 90 previously failing items: 399 pass, 33 fail (from 203 failing rule cases at the recount). Round 7: one agent on the last 33. Then: full suite once (behaviour + pack), R5.
- Watchdog caught one `serve types` left by a pack-test re-run, alive 30 min then gone (its idle exit). Leak to fix in R5 polish: pack test must stop every type service it started, also on the shared-repo path.
- Final pass (run 3): 854/855 behaviour, every rule/policy pack case passes (609 capability cases await the owner's --record). s06_105_a regression fixed. Workspace formatted with rustfmt.toml (width 120) per owner ('keep and commit'). R5 running: docs (site, README, CONTRIBUTING, SPECS, ARCHITECTURE) · CI + unit-test guard + pack-test type-server leak + leftover dirs · benchmark (harness to new CLI, musl build, one roy trial). Left after: delete old/ + design/old-spec + migrate.py, final full suite, merge.
- Final suite: behaviour 858/858 green. Packs binary (through the harness): 771 rule cases fail only there — isolated env lacks node/docker on PATH and uv falls back to system Python 3.9; direct `pack test` passes them. Agent fixing the harness env (R225). Merge waits for it and the benchmark.
- DONE 2026-12-06: forge/rework opened as a pull request to main (owner's choice over a local merge). Final state: behaviour
  858/858; pack cases 4,291/4,900 with the 609 failing all capability cases awaiting the owner's
  `forge pack test --record`; benchmark trial bvf-roy-forge-rework-bbd18948-1 ran (reward 0, same fit failure as
  forge-0.2.0 runs; no Forge error; two false denies fixed after). Left for the owner: record capability answers;
  review and merge the PR (CI's first run on GitHub); decide whether the benchmark gets more trials.
