H='crates/forge-tests/src/'
S='crates/forge-tests/tests/forge/'
c("logical records of a Dockerfile (continuations joined, comments dropped, stages)",
 "crates/forge-check/src/exec/records.rs:17 with packs/docker/data/dockerfile.yaml syntax",
 "forge-check records() with the pack's RecordSyntax, exposed to extensions through forge-sdk",
 ["crates/forge-check/src/exec/records.rs:17", P+"docker/data/dockerfile.yaml:1-5", "crates/forge-extensions/src/docker/nonroot.rs:78", "crates/forge-extensions/src/docker/nonroot.rs:108"],
 ["CRLF: both agree (str::lines strips the \\r; the p09 claim that CRLF continuations differ does not hold)",
  "continuation test: nonroot `\\\\\\s*$` (any whitespace, e.g. a trailing form feed) vs data `\\\\[ \\t]*$`; comment test `^\\s*#` vs `^[ \\t]*#`; a blank line inside a continuation is dropped by nonroot, joined as empty by records()",
  "nonroot re-derives stages (FROM image AS name, USER) that the data `stage: FROM` gives the engine"],
 "forge-sdk records(path, syntax) call; delete nonroot::records; CI grep for 'fn records' in crates/forge-extensions")

c("Forge's own install methods named in the engine (self-update hint)",
 "crates/forge-app/src/self_update.rs:60",
 "forge-app self_update (Forge's own distribution, not pack knowledge) - acceptable owner; only the literal tool names collide with INV4 wording",
 ["crates/forge-app/src/self_update.rs:56-61", Y+"commands/pipx.yaml:1", Y+"uv/tools/uv.yaml:39"],
 ["no behaviour difference; the hint names uv and pipx (tools also modelled by packs)"],
 "Exempt by a documented INV4 carve-out for Forge's own distribution, or move hints into the launcher's release metadata")

c("pack item file path of a kind (pack layout directories)",
 "crates/forge-packs/src/load/layout.rs:13-69 (RESERVED, ItemKind::of_dir)",
 "forge-packs layout; the harness restates it as the spec-level contract (INV8 forbids reaching into the crate)",
 ["crates/forge-packs/src/load/layout.rs:14", H+"pack.rs:74", H+"pack.rs:79", H+"pack.rs:84", H+"pack.rs:89", H+"pack.rs:94", H+"pack.rs:99", H+"pack.rs:104", H+"pack.rs:109", H+"pack.rs:114", H+"pack.rs:119", H+"project.rs:254-290", "crates/forge-cli/tests/refusals.rs:38", "crates/forge-cli/tests/refusals.rs:45", "crates/forge-cli/tests/refusals.rs:52"],
 ["refusals.rs:45 re-derives Pack::write_items by skip(1)/path[1..] and includes child packs' files; Pack::write_items writes only self.files",
  "refusals.rs:28 is a second Project-like type with the same refusal assertion API, in memory"],
 "Harness: one place (pack.rs) for the layout; refusals.rs uses Pack::files/write_items; test copy allowed (spec contract)")

c("grep rule fixture with match and no_match cases",
 H+"fixtures.rs:87 grep_rule_at",
 H+"fixtures.rs grep_rule_at (one builder)",
 [H+"fixtures.rs:76 (grep_rule_in)", H+"fixtures.rs:87 (grep_rule_at)", H+"gg.rs:133 (grep_rule)", H+"fixtures.rs:19 (marker_rule)", S+"s03_conditions/roles.rs:10", S+"s04_rules/rules/patterns.rs:20", S+"s04_rules/rules.rs:18", S+"s09_session/post_tool.rs:30", S+"s10_apply/apply.rs:309"],
 ["gg::grep_rule(\"FIXME\") builds description 'No TODO is left in the text files.' whatever the pattern (s10 apply.rs:309 pins that wrong text); no_match text 'fine\\n' vs grep_rule_at's 'nothing to see\\n'",
  "grep_rule_in fills globs naively: '{a,b}' or '[ab]' globs give paths no glob matches (fixtures.rs:97)",
  "post_tool.rs:30 = gg::grep_rule(\"FIXME\") but over all files"],
 "Harness: grep_rule delegates to grep_rule_at with a description built from the pattern; test copies call the harness")

c("rule fixture running one shell command",
 H+"gg.rs:147 shell_rule",
 H+"gg.rs shell_rule",
 [H+"gg.rs:147", S+"s04_rules/rules.rs:27", S+"s04_rules/rules/files_run.rs:18", H+"gg.rs:158 (CLEAN_SHELL)", H+"gg.rs:162 (or_broken)"],
 ["files_run.rs:18 same name and concept: unscoped, phase fixed to lint, match case src/a.txt instead of a.txt BROKEN", "or_broken re-writes CLEAN_SHELL's BROKEN grep"],
 "Harness builder with options")

c("marker rule / marked pack fixture",
 H+"fixtures.rs:19-24",
 H+"fixtures.rs marked_when",
 [H+"fixtures.rs:19", H+"fixtures.rs:24", H+"fixtures.rs:70", S+"s03_conditions/fixtures.rs:8", S+"s03_conditions/fixtures.rs:29", S+"s09_session/stop.rs:20"],
 ["s09 stop.rs:20 shadows harness fixtures::marked(id) (glob-imported) with a different pack (run-marker rule)"],
 "Rename the shadowing local; harness only")

c("on-demand capability fixture",
 "two harness fixtures",
 H+"fixtures.rs capability()",
 [H+"fixtures.rs:102 (capability)", H+"fixtures.rs:309 (WEB_CHECK)", S+"s07_decisions/file_and_decisions.rs:370"],
 ["WEB_CHECK is a YAML text with its own relevant/text; s07 re-types capability JSON differing only in `relevant`"],
 "WEB_CHECK built with capability()")

c("policy fixture denying rm",
 "two harness fixtures",
 "one builder with options",
 [H+"fixtures.rs:112 (deny_policy)", H+"fixtures.rs:319 (no_rm_policy)", S+"s04_rules/policies.rs:17", S+"s10_apply/entries.rs:9"],
 ["deny_policy: rm with -r/-rf/--recursive, no reason; no_rm_policy: any rm, reason 'rm is not used here'; s04 policies.rs generalises it but its tests always match 'deploy prod' whatever command is"],
 "One builder")

c("setup fixture adding one ignore line",
 H+"fixtures.rs:130 gitignore",
 H+"fixtures.rs:130",
 [H+"fixtures.rs:130", H+"fixtures.rs:138"], ["ignore_setup delegates; no difference"], "None")

c("finding texts restating fixture descriptions",
 "the fixtures' descriptions",
 "derive the expected text from the fixture constant",
 [H+"fixtures.rs:251 (TODO_RULE)", H+"fixtures.rs:260", H+"fixtures.rs:263 (NOTE_RULE)", H+"fixtures.rs:272", H+"fixtures.rs:275 (SHIPIT_DENY)", H+"fixtures.rs:286", S+"s09_session/post_tool.rs:9", S+"s09_session/pre_tool.rs:9", S+"s09_session/pre_tool.rs:138", P+"code/tools/serena.yaml:110"],
 ["hand copies of description/reason text; pre_tool.rs:138 asserts pack data texts of serena.yaml"],
 "Expected texts computed from the fixture value")

c("rule id of the gg rules",
 H+"fixtures.rs:173 RULE",
 H+"fixtures.rs RULE",
 [H+"fixtures.rs:173", H+"gg.rs:172-174", S+"s03_conditions/environments.rs:14"], ["gg_project writes 't' and 'no-todo' separately; environments.rs re-states the value"], "Build from RULE")

c("gg project builder",
 H+"gg.rs:172 gg_project",
 H+"gg.rs",
 [H+"gg.rs:53", H+"gg.rs:172", S+"s06_tools/resolution.rs:8", S+"s06_tools/versions.rs:8", S+"s06_tools/support.rs:93", S+"s06_tools/reading.rs:244", S+"s06_tools/config.rs:58", S+"s06_tools/config.rs:319", S+"s05_norms_capabilities_setups/migrations.rs:18", S+"s08_runs/steps.rs:190", S+"s06_tools/reading.rs:8", S+"s06_tools/reading.rs:33"],
 ["5+ builders plus ~15 inline copies; steps.rs:190 and config.rs:319 re-type gg's read.lint pattern"],
 "Harness builder with options (test-harness group)")

c("Python project type-checked with ty (fixture)",
 H+"uv.rs:88 six_project + fixtures.rs:328 ty_rule",
 H+"uv.rs",
 [H+"uv.rs:88", H+"fixtures.rs:328", S+"s06_tools/provisioning.rs:22", S+"s06_tools/servers.rs:300", S+"s08_runs/steps.rs:677", S+"s06_tools/provisioning.rs:418", S+"s06_tools/resolution.rs:441", S+"s09_session/start.rs:189"],
 ["same shape built 3-4 times inline"], "Harness builder")

c("facts pack fixture (acme.mode)",
 H+"fixtures.rs:30 facts_pack", H+"fixtures.rs",
 [H+"fixtures.rs:30", S+"s04_rules/rules/file_scope.rs:198"], ["file_scope.rs re-declares acme.mode and ACME_MODE verbatim (description differs)"], "Use facts_pack")

c("workspace ecosystem pack fixture",
 H+"fixtures.rs:143", H+"fixtures.rs",
 [H+"fixtures.rs:143", S+"s03_conditions/files_units.rs:20", S+"s03_conditions/conditions.rs:66"], ["conditions.rs writes a subset inline"], "Use the fixture")

c("acme pack of the session tests",
 H+"fixtures.rs:362 todo_pack", H+"fixtures.rs",
 [H+"fixtures.rs:362", S+"s09_session/support.rs:50", S+"s10_apply.rs:24"], ["pack id 'acme' names 4 different packs"], "Distinct ids")

c("no-increase TODO grep rule fixture",
 H+"fixtures.rs:289", H+"fixtures.rs",
 [H+"fixtures.rs:289", S+"s07_decisions/personal_accept_settings.rs:250", S+"s08_runs/change.rs:241", S+"s08_runs/change.rs:357"], ["re-typed JSON 3 times"], "Use the fixture")

c("pack norm / when setters in the pack builder",
 H+"pack.rs:43,59", H+"pack.rs field/norm_with",
 [H+"pack.rs:43", H+"pack.rs:49", H+"pack.rs:54", H+"pack.rs:59", H+"pack.rs:68", H+"pack.rs:130", H+"pack.rs:138", H+"project.rs:242", H+"project.rs:248"],
 ["norm_with silently leaves a non-array norms field as is; Pack::file dedents (Doc::from) while Project::file writes as is"], "None (delegates)")

c("TypeScript compiler tool per TypeScript generation (tsc, typescript, typescript-native)",
 "three tool files", "keep per generation; LSP map from the language (see LSP language ids)",
 [T+"tools/tsc.yaml", T+"tools/typescript.yaml", T+"tools/typescript-native.yaml", T+"tools/typescript-language-server.yaml"],
 ["different binaries per TypeScript generation (legit); only the LSP languages map is a copy"], "None beyond the LSP map")

c("Python manager tool asked only for sync (pdm, pipenv)",
 "two tool files", "keep per manager (different CLIs and verified releases)",
 [Y+"pdm/tools/pdm.yaml", Y+"pipenv/tools/pipenv.yaml"],
 ["same structure, different evidence and lock (pdm.lock vs Pipfile.lock with --dev); no defect"], "None")

c("installs bypassing the project's package manager",
 "packs/python/policies/pip-install.yaml (decider package-manager) with the managers' command models",
 "the package-manager decider in forge-guard reading the command models' manager blocks",
 [Y+"policies/pip-install.yaml:1-4", Y+"uv/commands/uv.yaml"],
 ["uv.yaml's pip install / tool run blocks duplicate pip.yaml and uvx.yaml (see pip install and uv tool run option model); the policy itself is the one decider"], "None beyond the command-model aliases")

c("jscpd activation",
 "packs/code/jscpd/pack.yaml when", "the pack's when; the reader inherits it",
 [P+"code/jscpd/pack.yaml:2", P+"code/jscpd/tools/jscpd.yaml:14"],
 ["identical today: jscpd read.duplicates-json.when == pack when; a config name changed in one place leaves reader and pack active on different projects"], "Reader when defaults to the pack's")

c("Testcontainers setup per language",
 "two setup files", "keep per language (different packages); shared description",
 [P+"docker/compose/setups/python-testcontainers/setup.yaml", P+"docker/compose/setups/typescript-testcontainers/setup.yaml"],
 ["different packages and order (python order: 50); no defect"], "None")

c("SQL text passed to execute() (raw SQL vs placeholder style)",
 "two packs deciding opposite answers",
 "one decision: python/sqlalchemy/no-raw-execute restricted by `where: type` to SQLAlchemy connections/sessions",
 [Y+"sqlalchemy/rules/no-raw-execute.yaml:5", Y+"psycopg/rules/placeholder-style.yaml:23", Y+"psycopg/pack.yaml:6"],
 ["deps sqlalchemy 2.0 + psycopg 3; `def f(conn: psycopg.Connection): conn.execute(\"UPDATE users SET name = %s WHERE id = %s\", (n, i))`: sqlalchemy/no-raw-execute blocks it (no type where), while the psycopg pack prescribes exactly that form (also sqlite3 cursors)"],
 "where: type on the receiver; a cross-pack pack test with both packs active")

c("rule test cases that put other file kinds into one placeholder file",
 "none", "cases written at real paths of each scope entry",
 [Y+"uvicorn/rules/forwarded-allow-all.yaml:8", Y+"uvicorn/rules/no-legacy-ws-impl.yaml:7", Y+"uvicorn/rules/uvicorn-worker.yaml:7", Y+"rules/no-dev-server-in-image.yaml:13", Y+"torch/rules/no-unsafe-load-env.yaml:7", Y+"pytest/rules/no-plugin-opt-out.yaml:8", P+"supply-chain/rules/audit-ignore-ratchet.yaml:2", P+"supply-chain/rules/no-dependency-confusion.yaml:9", P+"supply-chain/rules/no-tls-disable.yaml:9"],
 ["Procfile/Compose/gunicorn/Makefile/tox texts written into a file named Dockerfile or example.py: scope entries @procfile, @compose, **/Makefile never exercised, so a scope typo goes undetected"],
 "pack test: each scope glob/role matched by at least one case path (load-time coverage check)")
