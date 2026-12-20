import json
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/work20/gen.py').read().split("rows={}")[0])
F=[]
def f(code,family,concept,at,others,what,evidence,severity,inp=""):
    F.append(dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity,input=inp))
S6R=S6.rstrip('/')+".rs"
f("DOC","tests","spec items left untested",S6R+":21",[SV+":37",SV+":217",SV+":233",SV+":261",SV+":467",SV+":579",SV+":606",SV+":629"],
  "Chapter 06's module doc lists 06.123, 06.126, 06.133 and 06.137 as needing LSP/MCP clients and untested, yet servers.rs tests each of them.",
  "//   driven over time: 06.114, 06.115, 06.116, 06.118, 06.120, 06.121, 06.123, 06.125, 06.126, ... 06.133, ... 06.137", "drift")
f("DUP","test-harness","project with a gg tool and t/no-todo rule",RS+":8",[VE+":8",SU+":93",RD+":244",GGP,IN+":12",IN+":34",IN+":63",IN+":87",RD+":43",RD+":105",RD+":220",RD+":344",RS+":80",RS+":253",RS+":267",RS+":282",VE+":95",CF+":60",CH+":204",ST+":23",ST+":378"],
  "One project shape (pack t with a gg tool and rule no-todo calling it, plus a text file) has 5 builders (with_tool, with, out_project, unread_project, harness gg_project) and about 17 inline copies. No harness builder takes a tool and a rule.",
  "p.pack(&Pack::new(\"t\").tool(\"gg\", tool).rule(\"no-todo\", run_rule(\"gg\", \"lint\")));","smell")
f("DUP","test-harness","processes a command ran, from the debug log",SV+":420",[SV+":472",SV+":491",AU+":178",ST+":304",ST+":315",ST+":329",RD+":117"],
  "Six tests build the FORGE_DEBUG log path, set the variable, and grep the raw JSON text for '\"ran\"' plus an argument fragment. The harness has no reader of the 11.39 log, and the fragments depend on the arg order in the bundled ruff tool file.",
  "text.lines().filter(|l| l.contains(\"\\\"ran\\\"\") && l.contains(\"\\\"--no-fix\\\",\\\"--output-format\\\"\")).collect();","smell")
f("DUP","test-harness","process id of a started background action",ST+":527",[ST+":572",ST+":594",SV+":233"],
  "The setup where an action writes $$ and then runs exec sleep 300 is copied 4 times. The copies read the pid differently. s08_38 panics when it cannot be read. s08_38_b and s08_68 fall back to pid 0: Pid::from_raw(0) is None, so process_alive is false and the 'action stopped' check passes without checking anything. s06_126_d's send_signal(0) is a no-op, so the sleep leaks.",
  "let pid: u32 = fs::read_to_string(&started).unwrap_or_default().trim().parse().unwrap_or_default();\nassert!(wait_until(10, || !process_alive(pid)), ...)","defect",
  "the started file is empty or holds no number, e.g. the action's echo failed: s08_38_b and s08_68 pass and never check that the process stopped")
f("DUP","test-harness","type service sockets of a repository",SV+":138",[TSOCK,HTSOCK,SOCKADDR],
  "type_sockets re-implements Project::types_socket as a list, with a looser TMPDIR filter: any forge-*.sock, against the harness regex ^forge-[0-9a-f]{16}\\.sock$. s06_124_b re-types the regex a third time.",
  "chain(in_tmp.filter(|f| ... .is_some_and(|n| n.starts_with(\"forge-\"))))  vs  Regex::new(r\"^forge-[0-9a-f]{16}\\.sock$\")","drift",
  "a file forge-old.sock in the test's TMPDIR is counted by type_sockets and ignored by Project::types_socket")
f("DUP","test-harness","waiting until a condition holds",SV+":225",[SV+":250",POLL,WAIT],
  "s06_126_b and s06_126_d hand-roll a deadline loop with a 200 ms sleep and a bare 30 s. process::poll is documented as 'the one wait of the harness', and files::wait_until wraps it.",
  "while services.iter().any(answering) && std::time::Instant::now() < deadline { std::thread::sleep(Duration::from_millis(200)); }","smell")
f("DUP","test-harness","sorted paths of a rule's findings",CH+":335",[CH+":109",CH+":350",CH+":448",ST+":140",PA+":346",FPATHS,ST+":295",ST+":317",ST+":331"],
  "Six tests map finding_tuples to .0 (and sort) where Run::finding_paths does exactly that. Three tests sort the result of finding_paths again, though it is already sorted.",
  "let mut paths: Vec<String> = finding_tuples(&run, RULE).into_iter().map(|f| f.0).collect(); paths.sort();","smell")
f("DUP","test-harness","report has a note of kind with text",RD+":60",[RD+":71",RD+":84",RD+":149",NOTEWITH],
  "note_texts(..).iter().any(|t| t.contains(x)) re-implements Run::has_note_with(kind, x).",
  "assert!(note_texts(&run, \"forge-failure\").iter().any(|t| t.contains(\"gg could not check the files\")), ...)","smell")
f("DUP","test-harness","recorded notes of a kind",FD+":205",[TAKEOF,H+"run.rs:414"],
  "s07_13_b filters status_json()['notes'] by kind by hand, which is what take_notes_of and array_at already do.",
  "status[\"notes\"].as_array().into_iter().flatten().any(|n| n[\"kind\"] == \"config\" && ...)","smell")
f("DUP","test-harness","notes a hook recorded",FD+":53",[FD+":225",TAKENOTES,H+"project.rs:480",NOTESDIR],
  "s07_3_b and s07_13_c read <state>/<repo-id>/notes/ on disk. The harness reads notes through forge status (take_notes, assert_note), so these tests are a second reader of the notes format (DR9).",
  "assert!(some_file_has(&p.repo_state().join(\"notes\"), \"forge.yaml\"), ...)","smell")
f("DUP","test-harness","on-demand capability item",FD+":372",[CAP],
  "s07_18 re-types the capability JSON. fixtures::capability(description, text) gives the same item, and only the relevant line differs.",
  "\"relevant\": [\"The task writes or edits notes.\"], \"deliver\": \"on-demand\",","smell")
f("DUP","test-harness","ty unresolved-reference rule",CF+":17",[CF+":138",CF+":181",CF+":296"],
  "The same ty rule JSON is typed 4 times in config.rs, once inside ty_rule_project and 3 times inline.",
  "\"enforce\": [{\"tool\": {\"tool\": \"ty\", \"codes\": [\"unresolved-reference\"]}}]","smell")
f("DUP","test-harness","editable setuptools project served by an import hook",PR+":418",[RS+":441",SIX],
  "editable_project and s06_151_c build the same project: the same six_project extra, code/__init__.py, app.py and uv sync.",
  "package-dir = {\\\"mylib\\\" = \\\"code\\\"}","smell")
f("DUP","test-harness","virtual environment with the project installed",RS+":29",[RS+":121",RS+":148",RS+":471",RS+":490",RS+":505",IN+":226",IN+":263",MKVENV],
  "uv venv (+ pip install) is typed 9 times. venv_with_app exists in the same file and is used only 3 times. s09 has its own make_venv.",
  "p.uv([\"venv\", \"--quiet\", \"--python\", \"3.12\", \".venv\"]).run().success();","smell")
f("DUP","test-harness","a command line in the agent's shell",PR+":472",[AGENT,INSHELL],
  "s06_102_d re-types Session::agent_bash, and s09 in_shell is another copy. The inline copy leaves out CLAUDE_PROJECT_DIR, which agent_bash sets.",
  ".arg(format!(\". \\\"$CLAUDE_ENV_FILE\\\"; {line}\")).from_agent().env(\"CLAUDE_ENV_FILE\", ...)","drift")
f("DUP","test-harness","tool launchers on the session PATH",PR+":352",[S09_26,LAUNCH],
  "launched() and s09_26 each parse the env file's export PATH lines and re-derive <cache>/launch/<tool>. provisioning also re-reads the env file 6 times with unwrap_or_default.",
  "env.lines().any(|l| l.starts_with(\"export PATH=\") && l.ends_with(\":$PATH\") && ...)","smell")
f("DUP","test-harness","pin directory of a tool release",PR+":12",[INSTPIN,TOOLDIR,PR+":73",PR+":131",PR+":253",PR+":262",PR+":272",PR+":280",PR+":301"],
  "The pin directory layout <cache>/tools/<tool>/<version> is computed by pin_dir, by installed_pin's lookup and inline in 7 tests. The lock name .{pin}.lock is re-derived twice, copying home.rs tool_lock.",
  "p.cache_root().join(\"tools\").join(tool).join(version)","smell")
f("DUP","test-harness","listing of a tool's cache directory without its lock",PR+":114",[PR+":132","crates/forge-core/src/world/home.rs:83"],
  "s06_86 and s06_88 copy the same read_dir, filter out the lock, collect sequence.",
  ".filter(|n| *n != format!(\".{pin}.lock\"))","smell")
f("DUP","test-harness","log file of a repository's server",SV+":94",[SV+":662",SV+":942",SRVLOG],
  "Three tests find the type service log three ways: any *.log under repo_state, files starting 'types' under state_root/repo_id, and repo_state/types.log.",
  "fs::read_to_string(p.repo_state().join(\"types.log\"))","smell")
f("DUP","test-harness","no-increase TODO rule",CH+":241",[CH+":357",PA+":250",HACKS,T+"s04_rules/rules/fix_tests.rs:52"],
  "The same no-increase grep rule, cases included, is typed in s08_6_j, in s08_11 and in counted. fixtures::NO_MORE_HACKS is the shared form.",
  "\"enforce\": [{\"grep\": {\"pattern\": \"TODO\", \"mode\": \"no-increase\"}}],","smell")
f("DUP","test-harness","advice-only gg out project",CH+":203",[CH+":227",ST+":22"],
  "The tool line gg_out(\"printf 'app.txt:1:warning:style\\n'\", severity_reader()) and its pack setup are copied 3 times.",
  "let tool = gg_out(\"printf 'app.txt:1:warning:style\\\\n'\", Some(severity_reader()));","smell")
f("DUP","test-harness","LSP client with an open document asked diagnostics",SV+":586",[SV+":612"],
  "s06_133_a and s06_137 share the same initialize, didOpen and diagnostic steps and the same code extraction. s06_133_a also re-parses ping servers, which running_servers does.",
  "lsp.notify(\"textDocument/didOpen\", json!({\"textDocument\": {\"uri\": uri, \"languageId\": \"python\", ...","smell")
f("DUP","test-harness","timed type question",SV+":815",[SV+":891",SV+":694"],
  "The 'ask a types question and time it' closure is written separately in s06_164_a, s06_163_b and s06_162.",
  "let t = std::time::Instant::now(); let answer = ask_socket(&sock, &[&q]).remove(0); (answer, t.elapsed())","smell")
f("DUP","test-harness","python project type-checked with ty",SV+":300",[PR+":22",ST+":679",SIX],
  "served_project, ty_project, s08_45 inline and uv::six_project each build the same shape: pack t with ty_rule plus a minimal pyproject. The minimal pyproject literal itself is typed 31 times across tests and src.",
  "p.pack(&Pack::new(\"t\").rule(\"types\", forge_tests::fixtures::ty_rule())); p.file(\"pyproject.toml\", \"[project]\\nname = \\\"app\\\"\\nversion = \\\"0\\\"\\n\");","smell")
f("DUP","test-harness","gg lint templates",VE+":22",[H+"gg.rs:62",RS+":244"],
  "The TODO const copies gg()'s lint template, and the FIXME const copies gg2()'s. If gg() changes, TODO stops matching the tool it stands for.",
  "const TODO: &[&str] = &[\"grep\", \"--no-index\", \"-n\", \"-e\", \"TODO\", \"--\", \"{files}\"];","drift")
f("DUP","test-harness","bundled packs active in a text project",PA+":138",[BOFF],
  "s07_27 hard-codes the bundled packs active in its project (code, git, secrets, safety, yaml), while 14 other tests derive bundled packs from the dump through bundled_off(). Adding a bundled pack that activates there changes the tour this test drives.",
  "let file = \"decisions: {t/child: project, code: project, git: project, secrets: project, safety: project, yaml: project}\\n\";","drift")
f("DUP","test-harness","dated codes of a tool file",IN+":279",[CODESLOAD],
  "bundled_dated_codes re-reads the tool file's codes shape and treats every key except list and renames as a code. The loader (load/support/tool.rs) is the owner of that shape, and a new key there would be read as a code.",
  ".filter(|k| !matches!(k.as_str(), \"list\" | \"renames\"))","drift")
f("DUP","test-harness","bundled-only sections of a tool file",SU+":28",["crates/forge-packs/src/load/support/tool.rs:277"],
  "bundled_without_provision hard-codes which tool sections only bundled packs may hold (provision, serve, operations.*.served). If the loader refuses another key in project packs, every test that uses it fails at load.",
  "fields.remove(\"provision\"); fields.remove(\"serve\"); ... op.remove(\"served\");","drift")
f("DUP","tests","06.28 uncovered: absent",RS+":293",[VE+":59"],
  "s06_28 sets version.uncovered: absent and asserts the very note s06_36 asserts without that setting, so nothing shows the option has any effect. Two tests pin one output.",
  "&format!(\"not enforced: no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later)\")","smell")
f("DUP","tests","08.6.k commit-check cap",CH+":261",[ST+":749"],
  "s08_6_k is s08_51 minus one assertion: same setup and the same 15-finding count.",
  "assert_eq!(run.findings_of(RULE).len(), 15, ...)","smell")
f("DUP","tests","08.4/08.49 full report finds",CH+":73",[ST+":722"],
  "s08_4 and s08_49 build the same project and both assert exit 1 with a finding at app.txt. s08_49 adds a commit, s08_4 adds forge.lock being absent.",
  "run.exit(1).has_finding_at(RULE, \"app.txt\");","smell")
f("DUP","tests","06.104 audit listed",AU+":45",[AU+":113"],
  "s06_104 asserts only a subset of what s06_111_a asserts, on the same project.",
  "section_has(&status, \"audits\", \"satisfied\");","smell")
f("DUP","tests","08.3.a outside git does not run",CH+":53",[ST+":796"],
  "The not_run case of s08_62 is the same project and the same exit 2 as s08_3_a.",
  "let not_run = Project::without_git(); ... not_run.check_all().exit(2);","smell")
f("DUP","tests","personal layers given to the session",CF+":285",[CF+":295",S09_27],
  "s06_69_a (ruff --config in the context) and s06_69_b (export TY_CONFIG_FILE) pin the same two outputs that s09_27 pins again.",
  "start.has_context(\"--config .forge/personal/tools/ruff.toml\");","smell")
f("DUP","tests","pinned tool launchers on session PATH",PR+":359",[S09_26],
  "s06_101_a and s09_26 both assert that a tool the project uses gets its <cache>/launch/<tool> directory on the env file's PATH.",
  "assert!(launched(&p, \"ty\"), ...)","smell")
f("NAME","tests","spec item a test pins",RS+":463",[RS+":484",PR+":417"],
  "s06_151_d and s06_151_e are named after 06.151 (a provided value is another tool's output), but they pin environment detection (spec 03: 'no environment found'; a global Python is never the project's environment).",
  "fn s06_151_d_a_global_python_the_project_is_installed_in_is_no_environment() { ... stdout_has(\". (pypi): no environment found\")","smell")
f("NAME","tests","case letters of a behaviour",IN+":110",[SV+":451",RD+":200",RD+":213",FI+":18",VE+":92",SV+":535"],
  "Case lettering is not followed: 06.51 has an unlettered test plus s06_51_a, and 06.77 has an unlettered test plus s06_77_b. s06_5_b, s06_38_b and s06_152_a stand alone, with no a or b beside them.",
  "fn s06_51_an_operation_without_a_reader...  /  fn s06_51_a_a_shell_command_naming...","smell")
f("NAME","test-harness","helpers of one name for two concepts",IN+":125",[SV+":389",PR+":352",RS+":362"],
  "ruff_project means 'pack u replaces ruff, pack t turns codes on' in invocation.rs and 'applied ruff-lint project' in servers.rs. launched means 'env file puts tool on PATH' in provisioning.rs and 'project with a manager launch' in resolution.rs.",
  "fn ruff_project(ruff: Value, codes: &[&str]) / fn ruff_project(rules: &[(&str, Value)])","smell")
f("DOC","test-harness","status json after apply",AU+":23",[H+"project.rs:463"],
  "The doc of audits_after_apply says it returns 'the audits section ... as text', but it returns the whole forge status --json Value. Every caller then indexes ['audits'] itself.",
  "/// The `audits` section of `forge status --json`, as text, after `forge apply --yes`.\nfn audits_after_apply(p: &Project) -> Value { p.apply(); p.status_json() }","smell")
f("DEAD","test-harness","branches no caller takes",AU+":17",[FD+":328",RS+":18"],
  "audited (ruff_toml empty), curl_policy (forge_yaml empty) and project_only (options not null) each have a branch that none of their callers reaches.",
  "if !ruff_toml.is_empty() { ... }  /  if !forge_yaml.is_empty() { ... }  /  if options.is_null() { json!([\"project\"]) } else { ... }","smell")
f("DR4","test-harness","booleans and null for meaning in builders",ST+":190",[RD+":247",RS+":18"],
  "units_project takes files: bool, and unread_project and project_only use Value::Null as an 'absent' sentinel instead of an Option or a variant.",
  "fn units_project(apart: &[&str], files: bool)  /  if !diagnostics.is_null()","smell")
f("ERR","tests","result of a run the test relies on",CF+":102",[IN+":90"],
  "s06_60 discards the check's result, and s06_48 asserts only that a note is absent. A run that fails to run at all (exit 2) makes both tests pass.",
  "p.forge([\"check\", \"--all\", \"--json\"]);","smell",
  "a pack load error in the project: s06_60 still passes (no layer is written because nothing ran)")
f("LIT","tests","timing thresholds",SV+":709",[SV+":712",SV+":719",SV+":834",SV+":914"],
  "s06_162, s06_164_a and s06_163_b assert wall-clock ratios and limits: sleeps of 300 ms and 1 s, elapsed < 2 s, blind*3 < seeing, iterated < plain*4. They are flaky on a loaded machine.",
  "std::thread::sleep(Duration::from_millis(300)); ... assert!(t.elapsed() < Duration::from_secs(2), ...)","smell")
f("LIT","tests","bare waits beside the harness's named waits",ST+":545",[ST+":584",ST+":607",SV+":243",SV+":592",SV+":184",SV+":209",H+"serve.rs:17",H+"process.rs:15"],
  "Tests pass bare 120, 60, 30 and 10 second waits, while the harness names START_SECS (60) and FINISH_SECS (120).",
  "running.wait_for_file(&started, 120) ... lsp.request(\"textDocument/diagnostic\", ..., 60)","smell")
f("LIT","tests","socket path limit",SV+":123",[SOCKADDR],
  "s06_124_a re-types the 103-byte socket path limit that forge-services names SUN_PATH_MAX.",
  "assert!(sock.display().to_string().len() <= 103, ...)","smell")
f("COMPAT","provisioning","an earlier layout's entry at a PATH directory",PR+":336",["crates/forge-tools/src/provision/path.rs:34"],
  "06.100 and its test pin replacing 'an earlier layout's link' where a tool's PATH directory goes. This is stale-state handling, and the code comment calls it compatibility with an earlier layout. The rule 'a directory Forge owns holds only what it puts there' covers it without layout history.",
  "// an earlier layout's link where ty's directory goes\nstd::os::unix::fs::symlink(\"/bin/sh\", p.cache_root().join(\"path/ty\"))","smell")
f("DUP","state-cache","state paths of a repository",FAILP,["crates/forge-app/src/exec.rs:44","crates/forge-app/src/activate.rs:109","crates/forge-core/src/world/home.rs:229"],
  "ARCHITECTURE gives forge-core the cache and state paths (Home has memory_file, notes_dir, capability_log, server_log and others), yet failures.json, launch.json and activation.json are joined onto repo_state_dir in forge-tools and forge-app. Found while checking s06_94_a's oracle.",
  "self.home.repo_state_dir(self.repo).join(\"tools\").join(\"failures.json\")","drift")
f("SIZE","tests","06.164.a",SV+":753",[],
  "s06_164_a is about 80 lines with four closures. Its library setup, its batch-question builder and its timing belong in helpers.",
  "fn s06_164_a_a_file_that_cannot_see_a_package_is_not_asked_its_types_and_costs_next_to_nothing() {","smell")
f("DUP","test-harness","text of a file, empty when absent",FD+":334",[H+"project.rs:222",PR+":353",PR+":366",SV+":428",AU+":184",ST+":314",CF+":310"],
  "The harness has only read (which panics) and exists. Tests build 'read or empty' themselves: file_or_empty, and about 15 fs::read_to_string(...).unwrap_or_default() calls on the env file and the logs.",
  "fn file_or_empty(p: &Project, rel: &str) -> String { if p.exists(rel) { p.read(rel) } else { String::new() } }","smell")
f("DUP","test-harness","tool packaged on npm as gg-lint",VE+":219",[VE+":273",VE+":320",VE+":333"],
  "The 06.158 tests set tool['packages'] = {npm: gg-lint} and write the matching package.json four times.",
  "tool[\"packages\"] = json!({\"npm\": \"gg-lint\"});","smell")
with open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/t20.findings.jsonl","w") as o:
    for x in F: o.write(json.dumps(x,ensure_ascii=False)+"\n")
print(len(F))
