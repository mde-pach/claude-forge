import json

ROOT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
T = "crates/forge-tests/tests/forge/"
P = T + "s04_rules/policies"
R = T + "s04_rules/rules"
S = T + "s05_norms_capabilities_setups"
H = "crates/forge-tests/src/"
TH = "test-harness"
TS = "tests"

F = []
def f(code, family, concept, at, others, what, evidence, severity, inp=""):
    F.append({"code": code, "family": family, "concept": concept, "at": at, "others": others, "what": what,
              "evidence": evidence, "severity": severity, "input": inp})

f("DUP", TH, "guard policy item of a test", P + ".rs:17", [P + ".rs:35", P + "/guards.rs:53", P + "/file.rs:74", P + "/guards.rs:202"],
  "guard() and decider_policy() hard-code their `tests` (match 'deploy prod' / 'npx cowsay') whatever command or decider they are given, so most policies built with them carry match cases that are false: the fixtures violate the pack contract they claim to follow ('with tests').",
  "\"tests\": {\"match\": [\"deploy prod\"], \"no_match\": [\"true\"]},  ...  guard(\"Resetting the database loses its data.\", \"deny\", json!({\"name\": [\"prisma\"], \"sub\": [\"migrate\", \"reset\"]}))",
  "defect", "s04_100's pack (prisma migrate reset guard) or s04_113's package-add policy: `forge pack test acme/no-reset` / `acme/adds` fails the match case 'deploy prod' / 'npx cowsay'")
f("DUP", TH, "parsed JSON file of the project", P + ".rs:54", [H + "fixtures.rs:384", H + "fixtures.rs:390"],
  "json_file re-implements the harness's json_at/read_json; the copies differ on an absent file (Null here, panic there).",
  "fn json_file(p: &Project, rel: &str) -> Value { if !p.exists(rel) { return Value::Null; } serde_json::from_str(&p.read(rel))...",
  "smell")
f("DUP", TH, "strings of a JSON array", P + ".rs:68", [H + "fixtures.rs:402"],
  "strings() copies the body of fixtures::strings_at (filter_map as_str, unwrap_or_default); only the dotted-path walk differs.",
  "value.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()",
  "smell")
f("DUP", "other", "this machine's OS as policies name it", P + ".rs:62", ["crates/forge-app/src/pipeline.rs:108"],
  "The test oracle re-derives the OS name from std::env::consts::OS while the product maps Platform::current(); they disagree on any OS other than linux/macos.",
  "let here = std::env::consts::OS; (here, if here == \"linux\" { \"macos\" } else { \"linux\" })  vs  Some(PlatformOs::Darwin) => Os::Macos, _ => Os::Linux,",
  "drift", "a run on FreeBSD: product treats the machine as linux, test says 'freebsd' (and picks 'linux' as the other OS)")
f("DR5", "other", "this machine's OS as policies name it", "crates/forge-app/src/pipeline.rs:108", ["crates/forge-core/src/platform.rs:7", "crates/forge-packs/src/model/items.rs:790"],
  "Two Os enums for one concept (forge-core platform::Os {Linux, Darwin}, forge-packs model::Os {Macos, Linux}) bridged by this_os, whose catch-all maps an unknown platform (Platform::current() == None) to Linux.",
  "match Platform::current().map(|p| p.os) { Some(PlatformOs::Darwin) => Os::Macos, _ => Os::Linux, }",
  "drift", "a platform Forge publishes nothing for: linux os_notes and linux-only sandbox entries are applied")
f("DUP", TH, "committed applied project holding packs", P + "/behaviours.rs:10", [H + "fixtures.rs:368", P + "/guards.rs:13", P + "/guards.rs:22"],
  "Three local variants of fixtures::ready (Project::new, pack, app.txt, commit, apply), and 46 inline copies of `p.file(\"app.txt\", \"x\\n\").commit(\"init\"); p.apply();` across the suite (policies/*.rs, setups.rs, s07, s08).",
  "p.pack(&Pack::new(\"acme\").policy(\"builds\", behaviour_policy(behaviour)));\n    p.file(\"app.txt\", \"x\\n\").commit(\"init\");\n    p.apply();",
  "smell")
f("DUP", TH, "behaviour policy item of a test", P + ".rs:44", [P + "/behaviours.rs:121", P + "/behaviours.rs:158", P + "/behaviours.rs:271"],
  "behaviour_policy fixes `tests`, so three tests re-write the whole policy (same description string) to change them.",
  "\"description\": \"Several builds in a row: read the last build's output before building again.\",",
  "smell")
f("ERR", TS, "04.116 no bundled pack sets sandbox enabled", P + "/behaviours.rs:35", [P + ".rs:54"],
  "The test reads the settings file with unwrap_or_default: when settings.local.json is absent (or unreadable) it passes without checking anything; it never looks at settings.json.",
  "let local = std::fs::read_to_string(p.root().join(\".claude/settings.local.json\")).unwrap_or_default();\n    assert!(!local.contains(\"\\\"enabled\\\"\"), \"{local}\");",
  "smell")
f("DUP", TS, "pre-turn-changes deny names the discarded file", P + "/file.rs:119", [P + "/guards.rs:268"],
  "s04_91's third part and s04_115 build the same discard policy and project and assert the same denial naming a.txt.",
  "\"guards\": [{\"decision\": \"deny\", \"command\": {\"name\": [\"git\"], \"sub\": [\"restore\"]}, \"decider\": \"pre-turn-changes\"}] ... s.pre_tool(&s.bash(\"git restore a.txt\")).denies(\"a.txt\")",
  "smell")
f("DUP", TS, "default severity error in the full report", R + "/file_scope.rs:277", [R + "/file_scope.rs:241"],
  "s04_16's second half re-pins s04_14 (a marker finding in the full report is an error).",
  "run.exit(1);\n    assert_eq!(run.findings_of(\"acme/marker\")[0][\"severity\"], \"error\");",
  "smell")
f("DUP", TH, "texts of a run report's notes", R + ".rs:47", [H + "report.rs:10"],
  "notes_text re-implements report::note_texts without the kind filter.",
  "run.notes().iter().map(|n| n[\"text\"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>().join(\"\\n\")",
  "smell")
f("DUP", TH, "pack declaring the machine fact acme.mode", R + "/file_scope.rs:198", [H + "fixtures.rs:30"],
  "machine_fact_pack re-declares fixtures::facts_pack's acme.mode fact and its ACME_MODE signal instead of using the shared pack.",
  "\"signals\": {\"acme.mode\": [{\"rank\": 10, \"value\": \"on\", \"when\": {\"env\": {\"var\": \"ACME_MODE\"}}}]},",
  "smell")
f("DUP", TH, "rule running one shell command as its whole action", R + "/files_run.rs:18", [H + "gg.rs:147", R + ".rs:27"],
  "files_run::shell_rule has the name and concept of gg::shell_rule with another contract (unscoped, lint only, case src/a.txt); two builders answer the same question differently.",
  "fn shell_rule(shell: &str) -> Value { rule_with(\"Runs a shell command.\", shell_run(shell), \"x\\n\") }  vs  pub fn shell_rule(phase: &str, shell: &str) -> Value",
  "smell")
f("DUP", TH, "ruff S307 rule item of a test", R + "/tool_keys.rs:9", [T + "s06_tools/support.rs:17", R + "/patterns.rs:336"],
  "Three ruff S307 rules: tool_keys::ruff_rule (unscoped), s06 support::ruff_rule (scoped to **/*.py, whose comment says an unscoped one counts as the formatter of every file apply writes, 10.13), and an inline one in s04_42.",
  "fn ruff_rule(tool: Value) -> Value { json!({\"description\": \"No eval.\", \"enforce\": [{\"tool\": tool}], ...",
  "drift")
f("DUP", TH, "sorted messages of a rule's findings", R + "/patterns.rs:30", [H + "run.rs:394", R + "/files_run.rs:87", R + "/files_run.rs:125", R + "/tool_keys.rs:269"],
  "Run::finding_paths sorts but Run::finding_messages does not; patterns.rs adds a local sorter and files_run/tool_keys sort inline three more times.",
  "let mut messages = run.finding_messages(rule);\n    messages.sort();",
  "smell")
f("DUP", TH, "whether a rule's first enforcement is in effect", R + "/tool_keys.rs:27", [R + "/fix_tests.rs:133"],
  "first_enforced is local to tool_keys while s04_86 reads the same status path inline.",
  "status_entry(p, \"rules\", rule)[\"enforcements\"][0][\"enforced\"] == json!(true)",
  "smell")
f("NAME", TS, "04.80 applied advice", R + "/fix_tests.rs:35", [],
  "The test name says nothing of the behaviour (the advice text after a fix), unlike every other s04 test name.",
  "fn s04_80_applied_advice() {", "smell")
f("DUP", TH, "`claude-forge use <name>` as the agent runs it", S + "/capabilities.rs:38", [S + "/migrations.rs:9", S + "/catalogues.rs:46"],
  "Three module-local helpers run the same command; use_cap and use_guide have identical bodies.",
  "p.forge_cmd().from_agent().args([\"use\", name]).run()", "smell")
f("DUP", TH, "apply --user consenting to the selector", S + "/capabilities.rs:55", [H + "project.rs:433", H + "selector.rs:194"],
  "apply_user re-builds Project::apply_user and Selector::consent with options (consent flag, key) instead of extending them.",
  "let mut cmd = p.forge_cmd().args([\"apply\", \"--user\", \"--yes\"]); if consent { cmd = cmd.arg(\"--capability-selector\"); }",
  "smell")
f("LIT", TH, "timeout of the test selector configuration", S + "/capabilities.rs:50", [H + "selector.rs:186"],
  "Two bare timeouts for one test-selector configuration: 500 ms here, 3000 ms in Selector::configure.",
  "write_selector_config(p, endpoint, KEY_VARIABLE, 500);  vs  write_selector_config(p, &format!(\"{}{CALL_PATH}\", self.url), KEY_VARIABLE, 3000);",
  "smell")
f("DUP", TH, "status entry of an item", S + "/capabilities.rs:70", [H + "fixtures.rs:156", S + "/catalogues.rs:290"],
  "capability_status copies fixtures::status_entry but searches with find_id instead of report::entry; catalogues s05_105 inlines the find_id lookup.",
  "find_id(&report[\"capabilities\"], id).cloned().unwrap_or_else(|| panic!(\"no {id} in capabilities:\\n{report:#}\"))",
  "smell")
f("DR7", TS, "whether the selector was asked", S + "/capabilities.rs:77", [S + "/capabilities.rs:137", S + "/capabilities.rs:150", S + "/capabilities.rs:252"],
  "Absence of a selector call is asserted as absence of a note whose text contains 'selector': if the note wording changes, s05_34/36/42 pass even when a call is made.",
  "p.take_notes().into_iter().filter(|n| n[\"text\"].as_str().is_some_and(|t| t.contains(\"selector\"))).collect()",
  "smell")
f("DUP", TS, "an unreachable selector leaves the prompt hook without opinion", S + "/capabilities.rs:284", [S + "/capabilities.rs:372"],
  "s05_46 and s05_61 build the same unreachable_selector project and pin the same `prompt(...).no_opinion()`.",
  "answer.no_opinion();  /  s.prompt(\"Do the procedure.\").no_opinion();", "smell")
f("DUP", TH, "decision lines of the capability log", S + "/selection.rs:465", [H + "selector.rs:242", S + "/capabilities.rs:363"],
  "The capability log is parsed by tab columns in three places of the suite (selector::decisions, s05_48, s05_60): one on-disk format, three readers (DR9 in the harness).",
  "let fields: Vec<&str> = line.split('\\t').collect(); assert_eq!(fields.len(), 6, ...)  /  l.split('\\t').skip(2).collect::<Vec<_>>() == [\"load\", \"acme/alpha\"]",
  "smell")
f("DUP", TH, "started session", S + "/selection.rs:51", [S + "/capabilities.rs:132", S + "/capabilities.rs:144", S + "/norms.rs:210", S + "/setups.rs:569"],
  "selection::started is local; 11 other chapter-05 tests write `let s = p.session(); s.session_start(\"startup\");` inline.",
  "let s = p.session();\n    s.session_start(\"startup\");", "smell")
f("LIT", TS, "default selection threshold", S + "/selection.rs:129", ["crates/forge-capabilities/src/select.rs:11"],
  "The default threshold is written as 0.7 in the assertion beside HOLDS instead of being named once.",
  "assert!(bread.selected && value(&bread, 0).is_some_and(|v| v >= 0.7), \"{bread:?}\");", "smell")
f("DUP", TH, "pack validation run and its output", S + "/catalogues.rs:100", [H + "state.rs:113", H + "state.rs:154", H + "run.rs:379", S + "/catalogues.rs:177", S + "/catalogues.rs:313", S + "/setups.rs:284", S + "/setups.rs:533"],
  "Tests run `forge pack validate` by hand and join stdout+stderr with format! instead of pack_validate/assert_refused_saying and Run::output (7 such joins in the suite).",
  "let run = p.forge([\"pack\", \"validate\"]); assert_ne!(run.code, 0, \"{run:?}\"); assert!(format!(\"{}{}\", run.stdout, run.stderr).contains(says)",
  "smell")
f("ERR", TS, "05.106 an untested catalogue is refused", S + "/catalogues.rs:313", [],
  "Any non-zero validate exit passes; the refusal reason (no tests) is never checked.",
  "let run = p.forge([\"pack\", \"validate\"]);\n    assert_ne!(run.code, 0, \"{run:?}\");", "smell")
f("DUP", TH, "added context of a write cycle", S + "/norms.rs:36", [H + "session.rs:437"],
  "norms::contexts re-implements session::contexts over a Cycle's post and batch responses.",
  "[&cycle.post, &cycle.batch].iter().filter_map(|r| r.context()).collect::<Vec<_>>().join(\"\\n\")", "smell")
f("SIZE", TS, "05.107 bundled packs give their move", S + "/migrations.rs:249", [],
  "161-line test whose two tables pin ~65 bundled migrations by URL fragment: pack data asserted in the engine behaviour suite.",
  "for (name, source) in [ (\"angular-22\", \"https://angular.dev/update-guide\"), ... ] { use_guide(&npm, &format!(\"migrate-{name}\")).success().stdout_has(source); }",
  "smell")
f("SIZE", TS, "04.126 policy cases judged each their way", P + "/behaviours.rs:239", [],
  "64-line test with five inline policies.", "fn s04_126_permission_guard_and_behaviour_cases_are_judged_each_their_way() {", "smell")
f("DUP", TS, "preferred-tool project of the move tests", S + "/migrations.rs:466", [S + "/migrations.rs:25"],
  "s05_107_k re-builds s05_107_a's old->gg preferred project inline.",
  "old[\"preferred\"] = json!({\"tool\": \"gg\", \"guide\": \"Replace old with gg.\", ...}); p.pack(&Pack::new(\"t\").tool(\"old\", old).tool(\"gg\", tool(\"gg-lint\")).norm(\"t holds.\"));",
  "smell")
f("DUP", TH, "setups section of status as text", S + "/setups.rs:29", [H + "report.rs:50", S + "/setups.rs:722", T + "s06_tools/versions.rs:344"],
  "setups_json duplicates report::section_has's job and is itself re-written inline in s05_67_e and s06 versions.rs.",
  "p.status_json()[\"setups\"].to_string()", "smell")
f("DUP", TH, "executable of Forge's uv pin", S + "/setups.rs:49", [H + "uv.rs:28", H + "fixtures.rs:220"],
  "Two ways to obtain the uv pin: uv_exe installs it via a throwaway `forge check` and searches the read-only tool cache; uv::pinned_uv reads Forge's copy else downloads its own, ignoring the read-only cache.",
  "installed_pin(\"uv\", &bundled_pin(\"uv\"), \"uv\", || { ... })  vs  let forge_copy = paths::shared_cache_root().join(\"tools/uv\").join(&version).join(\"uv\");",
  "drift", "a run with only the read-only tool cache populated: uv_exe finds uv there, pinned_uv downloads another copy")
f("DUP", TS, "gg tool with a gg-config setup", S + "/setups.rs:140", [S + "/setups.rs:683"],
  "s05_67_d and s05_67_f copy-paste the same gg tool and gg-config setup pack (12 lines).",
  "let mut gg = forge_tests::gg::gg();\n    gg[\"config\"] = json!({\"locations\": [{\"file\": \"gg.toml\"}]});", "smell")
f("DUP", TS, "Python project text of the setup tests", S + "/setups.rs:708", [S + "/setups.rs:34", H + "fixtures.rs:343", S + "/setups.rs:523"],
  "s05_67_e re-writes uv_project's [tool.uv] pyproject and python_shop's ty project inline; s05_87_b re-writes ruff_project's pyproject.",
  "\"[project]\\nname = \\\"app\\\"\\nversion = \\\"0\\\"\\nrequires-python = \\\">=3.12\\\"...[tool.uv]\\nexclude-newer = \\\"7 days\\\"\\nrequired-version = \\\">=0.9.17\\\"\\n\"",
  "smell")
f("NAME", TS, "type-checker setup recommendation", S + "/setups.rs:731", [S + "/setups.rs:752"],
  "Tests named after 05.83 and 05.67 pin bundled packs' setups (python/django type-checker, docker/compose testcontainers extension) that those spec items do not state.",
  "fn s05_83_a_setup_recommends_a_type_checker_from_the_most_specific_pack_and_declaring_one_closes_them()", "smell")
f("INV8", TS, "command-model reading of the guard", P + "/guards.rs:1", ["crates/forge-guard/tests/guard.rs:1", P + "/permissions.rs:95", "crates/forge-core/tests/core.rs"],
  "The behaviour suite tests one line per guard behaviour and defers every form to forge-guard's own test crate, which tests 04.96/04.98-04.115 on Guard::decide rather than through the binary (INV8: behaviour is tested through the binary).",
  "//! (every form of each behaviour) is tested in forge-guard's own tests (`crates/forge-guard/tests/guard.rs`), on\n//! `Guard::decide`.",
  "drift")
f("DUP", "capabilities", "refusal text of use for an unavailable name", "crates/forge-app/src/capability.rs:39", ["crates/forge-capabilities/src/use_cmd.rs:8"],
  "The 05.59 message is written in two crates: the typed NotAvailable error is discarded (`if let Ok`) and the edge re-formats the same text (DR7: failures stay typed until rendered).",
  "ctx.out.tell(&format!(\"No capability named \\\"{name}\\\" is available here.\"));  vs  #[error(\"No capability named \\\"{name}\\\" is available here.\")]",
  "drift")
f("DUP", "notes-text-output", "command line that loads a capability or catalogue", "crates/forge-app/src/catalogue.rs:158", ["crates/forge-capabilities/src/deliver.rs:31", "crates/forge-app/src/report/text.rs:178", "crates/forge-packs/src/load/migrations.rs:168"],
  "`claude-forge use <name>` is spelt literally in three places while deliver.rs builds it from forge_core::PROGRAM and USE.",
  "format!(\"({} more: claude-forge use {} {at})\", ...)  vs  \"- {name}: {description} To use it, run: {PROGRAM} {USE} {name}\"",
  "drift")
f("DUP", "paths-files", "file-system-safe name of an id or unit path", "crates/forge-apply/src/desired/norms.rs:21", ["crates/forge-app/src/pack/policy.rs:180", "crates/forge-app/src/pack/catalogue.rs:43", "crates/forge-check/src/exec/shell.rs:233", "crates/forge-check/src/exec/action/code.rs:142", "crates/forge-check/src/exec/action/tool.rs:96"],
  "Ids and unit dirs are flattened with replace('/', \"-\") in 8 places; the mapping is not injective, so distinct ids share a name (pinned in this batch by norms.rs is_unit_set_file / s05_3's 'a child's / becomes -').",
  "format!(\"forge-{}\", pack.replace('/', \"-\"))",
  "drift", "a project pack `github` with child `actions` beside the bundled `github-actions`, both with norms: both write .claude/rules/forge-github-actions.md (unless the loader refuses it; no such check found)")

with open(ROOT + "/p1/t19.findings.jsonl", "w") as out:
    for x in F:
        out.write(json.dumps(x, ensure_ascii=False) + "\n")
print(len(F))
