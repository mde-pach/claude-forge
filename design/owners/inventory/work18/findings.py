import json
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
R='crates/forge-cli/tests/refusals.rs'
C='crates/forge-core/tests/core.rs'
G='crates/forge-guard/tests/guard.rs'
M='crates/forge-model/tests/conditions.rs'
P='crates/forge-packs/tests/schemas.rs'
F='crates/forge-tests/tests/forge/'
H='crates/forge-tests/src/'
out=[]
def f(code,family,concept,at,others,what,evidence,severity,input=''):
    d=dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity)
    if input: d['input']=input
    out.append(d)
TH='test-harness'
# --- refusals.rs
f('NAME','tests','02.14 a pack naming itself or its subtree is refused',R+':203',[F+'s02_packs/activation.rs:178',F+'s02_packs/activation.rs:174','spec/02-packs.md:51','spec/02-packs.md:53'],
  'The test pins 02.14 (a pack naming itself or a pack of its own subtree in `packs`) but is named s02_16; 02.16 is "forge status shows why each pack is active", which activation.rs:178 pins. activation.rs:174 points here for 02.14.',
  'fn s02_16_a_packs_atom_naming_the_pack_itself_or_its_subtree_is_refused()  /  - **02.14** ... or a pack naming itself or a pack of its own subtree, is rejected.','defect',
  "cargo t -E 'test(/s02_14_/)' (and nextest over both binaries) does not run it; a filter on s02_16 runs two unrelated behaviours")
f('DUP',TH,'assertion of a load issue at a file and JSON pointer',R+':107',[H+'state.rs:140'],
  'Load::assert_refused_at is a verbatim copy of the harness Project::assert_refused_at (same find, same panic text); only the source of the issues differs.',
  'i["file"].as_str().is_some_and(|f| f.contains(file)) && i["pointer"].as_str().is_some_and(|ptr| ptr.starts_with(pointer))','drift')
f('DUP',TH,'assertion of a load issue in a file saying a message',R+':94',[H+'state.rs:127'],
  'Load::assert_refused is a verbatim copy of Project::assert_refused.','issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(file)) && i["message"]...contains(message))','drift')
f('DUP',TH,'assertion of a load issue whose message contains a text',R+':121',[H+'state.rs:154'],
  'Load::assert_refused_saying is a verbatim copy of Project::assert_refused_saying.','.find(|i| i["message"].as_str().is_some_and(|m| m.contains(text)))','drift')
f('DUP',TH,'load errors of a refused load',R+':78',[H+'state.rs:119',H+'state.rs:165',R+':86'],
  'Load::load_errors/assert_loads re-decide "the load failed" in memory (Err from Catalog::load) while the harness decides it by `pack validate` exit 1; the two Project-like types share an API but not an implementation (no shared trait or issues source).',
  'assert!(failed && !issues.is_empty(), "the packs load")  vs  run.exit(1); run.load_issues()','drift')
f('DUP',TH,'registry of the code compiled into this Forge',R+':17',['crates/forge-cli/src/code.rs:7'],
  'REGISTRY re-composes the binary\'s registry() line for line (ecosystems, extensions, check, guard builtins). A registration added to code.rs is not added here, so the refusal tests would load with less code than the binary and refuse references the binary accepts.',
  'forge_ecosystems::register(&mut registry); forge_extensions::register(&mut registry); forge_check::register(&mut registry); registry.builtins(forge_guard::builtins());','drift',
  'a new code kind registered in forge-cli/src/code.rs (e.g. forge_services::register) and a pack rule naming it: the binary loads it, refusals.rs reports an unknown code reference')
f('DUP',TH,'load issues of the packs as forge pack validate --json prints them',R+':57',['crates/forge-app/src/pack/mod.rs:46','crates/forge-app/src/pack/mod.rs:41','crates/forge-packs/src/source.rs:174'],
  'Load::issues re-implements `forge pack validate`: Catalog::load, keep Error-level issues, render {file,pointer,message}. It differs from validate: bundled_checks Trusted (validate: Inputs::with_project -> Full), no severity key, failed = Err rather than any Error issue.',
  'bundled_checks: BundledChecks::Trusted,  /  json!({"file": i.file, "pointer": i.pointer, "message": i.message})  vs  json!({"file": i.file, "pointer": i.pointer, "severity": ..., "message": i.message})','drift')
f('DOC','tests','load refusals as forge pack validate reports them',R+':1',['crates/forge-app/src/pack/mod.rs:46','crates/forge-packs/src/source.rs:174'],
  'The header says the cases see "what `forge pack validate` reports"; the loader runs with BundledChecks::Trusted, which validate never uses, so a refusal raised only by a check Trusted skips is not what validate reports.',
  '//! ... with the code this Forge is built with: what `forge pack validate` reports  /  bundled_checks: BundledChecks::Trusted','smell')
f('DUP',TH,'project item files of a pack layout below .forge',R+':45',[H+'pack.rs:148',H+'project.rs:254'],
  'Load::items re-derives Pack::write_items by position (skip the first file, strip the leading "/" of an empty id). It differs: Pack::files() includes child packs\' files, write_items does not.',
  'items.files().into_iter().skip(1).map(|(path, text)| (path[1..].to_owned(), text.into_bytes()))','drift',
  'Load::rule with a Pack::new("").child(..) item set: refusals.rs writes the child\'s files below .forge/, the harness does not')
for (a,b,c,ev) in [
 (R+':234',F+'s02_packs/items.rs:8','marker rule replacing ids','fn replacing(ids: &[&str]) -> Value { let mut rule = grep_rule_in("No STRICT-MARK in text files." ...'),
 (R+':224',F+'s02_packs/items.rs:223','rule calling the bundled docker-nonroot check','fn nonroot_rule() -> Value { json!({"description": "Images run as a non-root user." ...'),
 (R+':599',F+'s03_conditions/roles.rs:25','role document over a default description','forge_tests::merge(json!({"description": "Some files."}), fields)'),
 (R+':673',F+'s04_rules/policies.rs:35','policy with one decider guard','"tests": {"match": ["npx cowsay"], "no_match": ["true"]}'),
 (R+':795',F+'s04_rules/rules/files_run.rs:9','rule with one files enforcement and a head/files match case','"tests": {"match": [{"head": {"a.txt": "one\\n"}, "files": {"a.txt": "two\\n"}}]}'),
 (R+':812',F+'s04_rules/rules.rs:18','rule with one enforcement and a src/a.txt match case','"tests": {"match": [{"files": {"src/a.txt": sample}}]}'),
 (R+':975',F+'s04_rules/rules/patterns.rs:20','grep rule over .txt files with a grep entry','"scope": {"files": ["**/*.txt"]}, "enforce": [{"grep": grep}]'),
 (R+':985',F+'s04_rules/rules/patterns.rs:9','ast-grep print rule with extra entry fields','json!({"rule": {"pattern": "print($$$A)"}})'),
 (R+':1112',F+'s04_rules/rules/tool_keys.rs:9','ruff S307 rule with a tool entry','"enforce": [{"tool": tool}], "tests": {"match": [{"files": {"app.py": "eval(\'1\')\\n"}}]}'),
 (R+':1183',F+'s06_tools/support.rs:17','ruff rule switching codes on python files','"enforce": [{"tool": forge_tests::merge(json!({"tool": "ruff", "codes": codes}), fields)}]'),
 (R+':1304',F+'s06_tools/versions.rs:16','gg tool with version ranges','let mut tool = gg(); tool["versions"]["ranges"] = ranges;'),
 (R+':911',F+'s04_rules/rules/fix_tests.rs:20','shell fix replacing MARK by done','const SED_FIX: &str = "for f in {files}; do sed \'s/MARK/done/\' ...'),
 (R+':1301',F+'s06_tools/versions.rs:22','gg lint template grepping TODO','const TODO: &[&str] = &["grep", "--no-index", "-n", "-e", "TODO", "--", "{files}"];'),
]:
    f('DUP',TH,c,a,[b],'Verbatim copy of a behaviour-suite helper: the refusal tests moved out of the suite and took their helpers with them instead of the helper moving to forge_tests::fixtures, where both could use it.',ev,'drift')
f('DUP',TH,'rule document without a field',R+':712',[R+':914',R+':968'],'drop_field is defined three times in one file, once per module.','fn drop_field(rule: &mut Value, key: &str) { if let Some(map) = rule.as_object_mut() { map.remove(key); } }','smell')
f('DUP',TH,'enforcement entry appended to a rule',R+':804',[R+':996',R+':1105'],'push_enforce is defined three times in one file.','fn push_enforce(rule: &mut Value, entry: Value) { if let Some(list) = rule["enforce"].as_array_mut() { list.push(entry); } }','smell')
f('NAME',TH,'ruff rule builders',R+':1112',[R+':1183'],'Two functions named ruff_rule in one file build different rules (one takes a whole tool entry and has no scope; the other takes codes and fields and scopes to **/*.py).','fn ruff_rule(tool: Value) -> Value  /  fn ruff_rule(codes: &[&str], fields: Value) -> Value','smell')
f('DEAD','tests','imports of the refusal modules',R+':133',[R+':216',R+':358',R+':489',R+':541',R+':591',R+':703',R+':786',R+':902',R+':959',R+':1096',R+':1169',R+':1222',R+':1289'],
  'Every module opens with #![allow(unused_imports)] and imports forge_tests::fixtures::* twice (and gg::* twice in the s06 modules), plus Run, report and files helpers no test there uses: the copied import blocks are kept alive by the allow.',
  '#![allow(unused_imports)] ... use forge_tests::fixtures::*;\n    use forge_tests::fixtures::*;','smell')
f('INV8','tests','behaviour tested through the binary',R+':1',[C+':1',G+':1',M+':1',P+':1','ARCHITECTURE.md:73','crates/forge-tests/README.md:36'],
  'INV8 says no unit tests in library crates and behaviour is tested through the binary; forge-core, forge-guard, forge-model and forge-packs carry tests/ targets that call library APIs, and refusals.rs pins spec behaviours 02-06 through Catalog::load, not the binary. The forge-tests README calls them "unit tests". Either the invariant or the layout is wrong.',
  '8. No compatibility code. No unit tests or doctests in library crates: behaviour is tested through the binary.  /  | unit tests | The pure cores, in the crate that owns them: `forge-core/tests/core.rs` ...','drift')
f('DOC','docs-ci','test binaries of the suite','CONTRIBUTING.md:83',['crates/forge-tests/README.md:31','crates/forge-tests/README.md:36',G+':1',P+':1'],
  'CONTRIBUTING and the forge-tests README say there are two test binaries; there are seven test targets (forge, packs, refusals, core, guard, conditions, schemas). The README table lists core.rs, conditions.rs and refusals.rs under "unit tests" but not guard.rs or schemas.rs.',
  '- **Two test binaries.** `forge` (`tests/forge/`) ... `packs` (`tests/packs/`)  /  There are two test binaries:','smell')
# core.rs
f('DOC','tests','line diff through the binary',C+':2',[F+'s08_runs.rs:8'],
  'core.rs says the behaviour suite checks each core through the binary once; s08_runs.rs declares 08.12 (how added lines are computed) not observable, so the line diff has no suite test.',
  '//! ... The behaviour suite (crates/forge-tests) checks each through the binary once  /  //! - 08.12, 08.13, 08.14 (how added lines are computed ...: internal to attribution)','smell')
# guard.rs
f('DUP',TH,'bundled command models',G+':149',['crates/forge-packs/src/source.rs:67','crates/forge-packs/build.rs:71','crates/forge-app/src/hook/runtime/planning.rs:237'],
  'bundled_commands is a second reader of packs/**/commands/*.yaml: its own directory walk, yaml::parse_strict and serde into Command, bypassing Catalog::load (id rules, fact references, the bundled tree the binary embeds). The test guard is then built from these, not from FileTree::bundled() as the product is.',
  'let json = forge_core::yaml::parse_strict(&text)...; let model = serde_json::from_value(json)...; out.push((CommandId::parse(stem)..., model));','drift',
  'a bundled command model that the loader refuses or rewrites (e.g. a managed_by naming an unknown fact, 06.9): the guard tests read it as valid')
f('DR9','tests','reader of command model files',G+':162',['crates/forge-packs/src/load/mod.rs:209'],
  'One reader per on-disk format: the command-model format has a second reader in the guard tests.','let model = serde_json::from_value(json).expect("a bundled command model reads");','smell')
f('DUP',TH,'in-memory catalog load of test packs',G+':120',[R+':57',M+':66'],
  'Three test files each build Inputs{FileTree::empty|bundled, FileTree::project_from_files(..), BundledChecks::..} and a hand-written Inventory to load packs from memory; the harness has no helper for it, and the three disagree on bundled tree (bundled vs empty) and checks (Trusted vs Full).',
  'let inputs = Inputs { bundled: FileTree::empty(), project: FileTree::project_from_files(files), bundled_checks: BundledChecks::Full };','drift')
f('DUP',TH,'inventory with no compiled pack code',G+':30',[M+':18','crates/forge-sdk/src/registry.rs:301'],
  'Two NoCode Inventory stubs; they differ in builtins (guard returns forge_guard::builtins(), conditions none).','fn builtins(&self) -> Vec<(String, Builtin)> { forge_guard::builtins().map(..).collect() }  vs  { Vec::new() }','smell')
f('KNOB','guard-commands','command models of a guard','crates/forge-guard/src/guard.rs:150',[G+':607'],
  'Guard::models is pub and its only caller is the guard test (bundled_models).','pub fn models(&self) -> &CommandModels { &self.models }','smell')
f('DUP','guard-commands','parse of a command line from a directory','crates/forge-guard/src/guard.rs:155',['crates/forge-app/src/hook/runtime/mod.rs:254','crates/forge-check/src/exec/records.rs:147',G+':200'],
  'Guard::parse (Start from cwd and home, Line::parse with the guard\'s models) is called only by the guard test; the hook runtime and forge-check build the Start and call Line::parse themselves.',
  'Line::parse(text, &self.models, &Start { cwd: cwd.to_path_buf(), home: home.map(Path::to_path_buf) })  vs  let start = Start { cwd: self.planning.scope.cwd.clone(), home: self.home_dir.clone() }; Line::parse(command, self.planning.models()?, &start)','drift')
f('KNOB','packs-loading-model','project tree from files in memory','crates/forge-packs/src/source.rs:114',[R+':60',G+':137',M+':70'],
  'FileTree::project_from_files is pub and only the three test files call it; its doc names "a session\'s cached plan" as a caller, and none exists.',
  '/// A project tree from files in memory, by path relative to `.forge/` (a session\'s cached plan, a test fixture)','smell')
f('NAME',TH,'host tool name of a file tool',G+':600',['crates/forge-app/src/host/mod.rs:59','crates/forge-packs/src/model/items.rs:709'],
  'The test names the file tool for ToolCall.tool with Debug formatting; the product names it with strum Display. They agree only while no variant is renamed for Display.',
  'let name = format!("{tool:?}");  vs  FileTool::iter()...map(|t| t.to_string())','smell')
f('DUP',TH,'policy with one command guard',G+':175',[F+'s04_rules/policies.rs:17',F+'s04_rules/policies.rs:26',F+'s04_rules/policies.rs:35',G+':184'],
  'guard, deploy and decider re-write the suite\'s guard/deploy_guard/decider_policy (without tests, which Acme::guard then patches in).','json!({"description": description, "guards": [{"decision": decision, "command": command}]})','smell')
f('DUP','tests','04.96 hook permission policy',G+':586',[F+'s04_rules/policies/permissions.rs:79'],
  'The five-permission policy of s04_96 is written out verbatim in both test binaries.','{"decision": "deny", "rule": "Read(docs/*.md)", "via": "hook"}, ... {"decision": "deny", "rule": "Read(**/private.key)", "via": "hook"}','smell')
f('NAME',TH,'in-memory surroundings of a guard decision',G+':56',['ARCHITECTURE.md:31'],
  'The Surroundings test double is named World, the name ARCHITECTURE gives the bundle of world ports.','struct World { files: Vec<PathBuf>, facts: BTreeMap<String, String>, turn: Option<Vec<String>> }','smell')
# schemas.rs
f('ERR',TH,'committed schema files',P+':9',[P+':13',P+':38'],
  'The walk drops read_dir errors and unreadable or non-UTF-8 files silently, and the regeneration ignores remove_dir_all\'s error; an unreadable schemas/ reads as "differs" and is overwritten.',
  'for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() { ... } else if let Ok(text) = std::fs::read_to_string(&path)  /  let _ = std::fs::remove_dir_all(&dir);','smell')
f('DUP',TH,'files below a directory by relative path',P+':8',[H+'files.rs:45',G+':150','crates/forge-packs/build.rs:71'],
  'Another recursive directory walk (relative path -> content); forge_tests::files::tree does the same as bytes, guard.rs and forge-packs build.rs have their own.','fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>)','smell')
# main.rs
f('DOC','tests','crate layer map',F+'main.rs:34',['ARCHITECTURE.md:56','ARCHITECTURE.md:58'],
  'The test says its MAP is the crate map of ARCHITECTURE.md; it lists forge-hooks (no such crate exists) at layer 5, forge-launcher at layer 1 and forge-tests at layer 7, where ARCHITECTURE gives both "—".',
  '("forge-launcher", 1), ... ("forge-hooks", 5), ... ("forge-tests", 7),','drift')
f('DEAD','tests','crate layer map entry',F+'main.rs:48',[],'("forge-hooks", 5) names a crate that does not exist (crates/ has no forge-hooks): the entry never matches.','("forge-hooks", 5),','smell')
f('SIZE','tests','crate layer map',F+'main.rs:32',[],'60 code lines: two tables, a cargo metadata run and a nested loop in one test.','fn crates_depend_down_the_layers_only() {','smell')
# suite
f('DUP',TH,'PATH of a test process',F+'s03_conditions/managers.rs:47',[H+'project.rs:171',F+'s03_conditions/managers.rs:79',F+'s03_conditions/managers.rs:143'],
  'path_with re-derives base_env\'s PATH (bin first, then paths::base_path()) but leaves out the sandbox bin that base_env puts first; p.env("PATH", path_with(..)) then removes claude-forge and forge from PATH for every later run.',
  'format!("{}:{}", bin.display(), forge_tests::paths::base_path())  vs  format!("{}:{}", self.sandbox_bin().display(), paths::base_path())','drift',
  'a later step in s03_68_b/c that runs a hook or git pre-commit hook calling `claude-forge` by name after p.env("PATH", &path_with(&bin))')
f('DUP',TH,'norms files a project holds',F+'s05_norms_capabilities_setups.rs:21',['crates/forge-apply/src/desired/norms.rs:37',F+'s10_apply.rs:39'],
  'The forge-*.md naming of norms files is re-derived twice on the test side (s05 norms_files by directory, s10 norms_file by forge.lock) besides the product owner.',
  'name.starts_with(&format!("forge-{prefix}")) && name.ends_with(".md")  /  f.starts_with(".claude/rules/forge-") && f.ends_with(".md")','smell')
f('ERR',TH,'norms files a project holds',F+'s05_norms_capabilities_setups.rs:23',[],'read_dir and read_to_string failures become an empty list / empty text.','.unwrap_or_default()','smell')
f('DUP',TH,'record key path joined by dots',F+'s10_apply.rs:63',['crates/forge-apply/src/record.rs:318','crates/forge-apply/src/place.rs:135',H+'record.rs:14'],
  'key_path re-parses the record\'s TOML array text by splitting on "," and trimming quotes, where the product joins the segments it holds.',
  'inner.split(\',\').map(|s| s.trim().trim_matches(\'"\'))','drift','a record entry path = ["a,b", "c"]: key_path gives "a.b.c", drift lines name "a,b.c"')
f('DUP',TH,'forge block markers in a text',F+'s10_apply.rs:47',['crates/forge-apply/src/edit/block.rs:9','crates/forge-apply/src/edit/block.rs:11',F+'s10_apply/tools.rs:196'],
  'unmarked drops any line containing "# forge:", not the BEGIN/END markers the product writes; tools.rs re-finds the markers by their full text.',
  'text.lines().filter(|l| !l.contains("# forge:"))','smell')
f('DUP',TH,'committed project with the normed pack',F+'s10_apply.rs:77',[F+'s10_apply.rs:29'],'served() re-writes fresh()\'s body (README, normed pack, commit) plus two Python files instead of calling it.','p.file("README.txt", "A test project.\\n"); ... p.pack(&normed()); p.commit("init");','smell')
f('DUP',TH,'pack of rules running unavailable tools',F+'s11_outputs_cli.rs:701',[F+'s09_session/start.rs:165'],'unchecked is a verbatim copy of the pub(crate) s09_session::start::unchecked.','.tool(&tool, forge_tests::gg::unavailable()).rule(&format!("r{i}"), forge_tests::gg::run_rule(&tool, "lint"))','smell')
f('DUP',TH,'agent texts of a check run',F+'s11_outputs_cli.rs:66',[F+'s04_rules/rules/tool_keys.rs:264'],'The agent_text mapping is written in two test files; the harness Run has no accessor for it.','run.findings().iter().map(|f| f["agent_text"].as_str().unwrap_or_default().to_string())','smell')
f('DUP',TH,'whether a probe pack is active at the root',F+'s03_conditions/facts.rs:11',[F+'s03_conditions/conditions.rs:21',F+'s03_conditions/facts.rs:104'],'"active = its marker rule has a finding" is re-written as closures in conditions.rs s03_1 and facts.rs s03_30.','!p.check().findings_of(&format!("{id}/marker")).is_empty()','smell')
f('DUP',TH,'forge check run with one more variable',F+'s03_conditions/conditions.rs:203',[F+'s03_conditions/facts.rs:156',F+'s03_conditions/facts.rs:181'],'checked_with is re-written inline in facts.rs s03_32 (without its exit check).','p.forge_cmd().args(["check", "--json"]).env(key, value).run()','smell')
f('DUP',TH,'message of the gg grep rules',F+'s08_runs.rs:25',[H+'gg.rs:125',H+'gg.rs:135'],'SAYS repeats the description literal of gg::grep_rule/run_rule instead of a shared constant.','const SAYS: &str = "No TODO is left in the text files.";','smell')
f('DUP',TH,'rule id of the gg rules',F+'s03_conditions/environments.rs:14',[H+'fixtures.rs:173'],'RULE repeats forge_tests::fixtures::RULE.','const RULE: &str = "t/no-todo";','smell')
f('DUP',TH,'refused rule with an undefined name field',F+'s02_packs/validation.rs:25',[F+'s02_packs/validation.rs:46',F+'s02_packs/validation.rs:60',F+'s02_packs/validation.rs:98',F+'s02_packs/validation.rs:134',F+'s02_packs/validation.rs:108'],
  'The same refused rule (marker_rule with name = "x") is set up six times in one file.','let mut rule = marker_rule(); rule["name"] = json!("x");','smell')
f('DUP',TH,'Forge command with stdout closed',F+'s11_outputs_cli.rs:282',[H+'project.rs:414',H+'project.rs:170'],
  's11_16 re-builds the Forge process by hand (path to sandbox bin, env_clear, base_env) because the harness builder cannot close stdout.','let mut cmd = Command::new(p.sandbox_bin().join("claude-forge")); cmd...env_clear(); for (k, v) in p.base_env() {','smell')
f('LIT','tests','hook events',F+'s11_outputs_cli.rs:609',['crates/forge-app/src/hook/event.rs:29'],'The hook event list is a hand copy; a new event is not covered by 11.33.','for event in ["session-start", "prompt", "pre-tool", "post-tool", "post-tool-types", ...','smell')
f('LIT','tests','report section keys',F+'s11_outputs_cli.rs:314',[F+'s11_outputs_cli.rs:343',F+'s11_outputs_cli.rs:374'],'Section keys and their text headings are listed three times in the file (SECTIONS, s11_18 headings, s11_19 order).','const SECTIONS: &[&str] = &["forge", "counts", ...','smell')
f('DOC','tests','kept observations store',F+'s03_conditions/roles.rs:246',['crates/forge-core/src/world/home.rs:235',F+'s09_session.rs:8'],
  's03_65 reads and deletes the store file "memory" by name, while s09_session.rs lists the store\'s items as files (09.106) as not observable.','let memory = p.repo_state().join("memory");','smell')
f('NAME',TH,'which marker rules are in effect',F+'s03_conditions/roles.rs:193',[],'pack_states returns rule entries of the status rules section (its doc: "The rules in effect").','fn pack_states(p: &Project) -> String { ... entry(&status["rules"], id) ...','smell')
f('DOC',TH,'role document over a default description',F+'s03_conditions/roles.rs:24',[R+':598'],'The doc says "A role `name`" but the function takes no name (both copies).','/// A role `name` with `fields` over the description.\nfn role(fields: Value) -> Value','smell')
f('SIZE','tests','03.65 kept observations',F+'s03_conditions/roles.rs:202',[],'53 code lines with a seven-closure step table.','let steps: [&dyn Fn(&Project); 7] = [','smell')
# duplicate pins
for at,others,what,ev in [
 (F+'s11_outputs_cli.rs:260',[F+'s11_outputs_cli.rs:413',F+'s11_outputs_cli.rs:570'],'`explain acme/nope` exits 2 is pinned by s11_14, s11_22 and s11_31.','p.forge(["explain", "acme/nope"]).exit(2)'),
 (F+'s11_outputs_cli.rs:271',[F+'s11_outputs_cli.rs:630',F+'main.rs:23'],'`claude-forge --version` naming the program is pinned by smoke_version, s11_15 and s11_34.','p.forge(["--version"]).stdout.starts_with("claude-forge ")'),
 (F+'s11_outputs_cli.rs:166',[F+'s11_outputs_cli.rs:638'],'The launcher note "This project pins Forge 0.0.1" under FORGE_NO_DOWNLOAD is pinned by s11_8 and s11_35.','.env("FORGE_NO_DOWNLOAD", "1").run().stderr_has("forge: note: This project pins Forge 0.0.1")'),
 (F+'s11_outputs_cli.rs:570',[F+'s11_outputs_cli.rs:646',F+'s11_outputs_cli.rs:433'],'s11_31 re-pins status outside git exit 2 (s11_36) and diff exit 1 on drift (s11_24).','Project::without_git().forge(["status"]).exit(2); ... p.forge(["diff"]).exit(1);'),
 (F+'s02_packs/validation.rs:83',[F+'s02_packs/validation.rs:23',F+'s02_packs/validation.rs:132'],'`pack validate` exit 1 on a load issue is pinned by s02_51, s02_58 and s02_61.','refused.pack_validate().exit(1);'),
 (F+'s03_conditions/conditions.rs:42',[F+'s02_packs/activation.rs:68'],'s03_3 and s02_9 set up the same units (api, web, root on.flag) and assert the same paths; only the site of the condition differs (rule when vs pack when).','assert_eq!(p.check().finding_paths("acme/marker"), ["a.txt", "api/a.txt", "web/a.txt"]);'),
 (F+'s03_conditions/facts.rs:147',[F+'s03_conditions/conditions.rs:140'],'s03_32 and s03_10 both pin a machine-fact rule unknown at plan time and met at run time with ACME_MODE.','.env("ACME_MODE", "1").run(); run.exit(1).has_finding_at("acme/marker", "a.txt");'),
 (F+'s03_conditions/files_units.rs:232',[F+'s03_conditions/files_units.rs:194'],'s03_3_c and s03_23_b both pin uv exclude-newer at the root only and apply writing it there.','assert_eq!(run.finding_paths("python/uv/exclude-newer"), ["pyproject.toml", "pyproject.toml"]);'),
]:
    f('DUP','tests','one behaviour pinned by several tests',at,others,what,ev,'smell')
with open(S+'/p1/t18.findings.jsonl','w') as fh:
    for d in out: fh.write(json.dumps(d)+'\n')
print(len(out))
