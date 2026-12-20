import json
O='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
F=[]
def f(code,family,concept,at,others,what,evidence,severity,inp=""):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"verdict":"confirmed","gap":"G13"}
    if inp: d["input"]=inp
    F.append(d)
f("DR1","packs-loading-model","key path of pack data","crates/forge-packs/src/model/values.rs:259",
  ["crates/forge-model/src/doc.rs:11","crates/forge-model/src/eval/atoms.rs:193","crates/forge-check/src/exec/keys.rs:64","crates/forge-check/src/exec/keys/ops.rs:98","crates/forge-check/src/exec/keys/ops.rs:133","crates/forge-check/src/exec/keys/ops/requirements.rs:144","crates/forge-check/src/exec/files/sets.rs:260","crates/forge-model/src/deps.rs:332","crates/forge-tools/src/read/json.rs:22","crates/forge-core/src/keypath.rs:158"],
  "Key paths written in packs (condition key.at, keys enforcement keys, KeyIf.key, in-set keys, a dependency read's key, tool reader json paths) are kept as strings and parsed (with any /regex/ segment compiled) at every use; no load step parses them, and most use sites drop a parse failure silently (navigate .ok()?, filter_map, false, unwrap_or_default).",
  "pub struct KeyPath(String); ... pub(crate) fn new(text) -> KeyPath { KeyPath(text.into()) }  //  doc.rs:11 KeyPath::parse(key).ok()?.value(doc)",
  "defect","a condition `key: {file: package.json, at: 'scripts./[/'}`: `forge pack validate` accepts it; at evaluation navigate() returns None, the atom reads as Missing and the condition is silently false; the same text in a keys enforcement's `keys` is a run-time skip (DoesNotCompile) instead")
f("ERR","ecosystems","import a type server cannot resolve (unresolved-import line)","crates/forge-ecosystems/src/python/types.rs:38",
  ["crates/forge-services/src/types/config.rs:174","crates/forge-packs/src/model/tool_diagnostics.rs:33","crates/forge-packs/src/model/values.rs:23"],
  "The tool file's unresolved pattern is compiled at load as a fancy_regex Pattern, turned back into its text for the type service, then recompiled with the regex crate and a failure dropped with .ok(): a pattern only fancy_regex accepts loads fine and then silently never matches.",
  "let unresolved = launch.unresolved.as_deref().and_then(|p| regex::Regex::new(p).ok());",
  "defect","ty.yaml `unresolved: {pattern: '(?<!x)\\[unresolved-import\\] ... (?P<module>...)'}` (a look-behind): load accepts it (fancy_regex), the Python type service gets None and reports no module as unimportable (06.164)")
f("DR1","checks-files" if False else "conditions-plan","file-pattern list of a files check","crates/forge-check/src/exec/files/sets.rs:40",
  ["crates/forge-packs/src/load/globs.rs:48","crates/forge-packs/src/model/files.rs:299","crates/forge-check/src/exec/files/related.rs:58","crates/forge-check/src/exec/files/forbidden.rs:71","crates/forge-check/src/exec/files/pair.rs:179"],
  "A files enforcement's globs and @roles (Selection.files, related files/named, depends_on, companion first) stay Vec<String> in the model and are parsed per rule run by forge-check's own file-pattern parser (!, @role, /anchored), a copy of forge-packs load/globs.rs::patterns; the loader never compiles them, so a bad glob passes validation and only skips at run time. Same question (a file-pattern list), two parsers.",
  "sets.rs:50 Entry::Anchored(Glob::new(anchored, Dialect::FILES).map_err(|e| e.to_string())?)  //  model/files.rs:299 pub files: Option<Vec<String>>",
  "defect","a rule `files: {forbidden: {files: ['src/[a']}}`: `forge pack validate` reports nothing; every run skips the rule with DoesNotCompile")
f("DR1","conditions-plan","pack-data globs kept as text","crates/forge-packs/src/model/tool_audit.rs:187",
  ["crates/forge-model/src/deps.rs:193","crates/forge-model/src/deps.rs:287","crates/forge-app/src/servers.rs:244","crates/forge-check/src/exec/action/tool.rs:190","crates/forge-app/src/environments.rs:221","crates/forge-app/src/environments.rs:375","crates/forge-check/src/exec/keys/tree.rs:39","crates/forge-tools/src/serve.rs:71"],
  "Pack globs stored as Vec<String>/String in the model (tool audit sources, a dependency source's files, a serve language's files, a reader's names/cannot, an environment way's path/holds, a keys place's file, a serve native pattern) are compiled on every call and a failure is swallowed (is_ok_and, unwrap_or_default, let-else, .ok()?), so a bad glob silently matches nothing instead of being a load issue.",
  "let globbed = |g: &str| Glob::new(g, Dialect::FILES).is_ok_and(|g| files.iter().any(|f| g.is_match(f)));",
  "drift")
f("DR1","tool-run","grep enforcement pattern","crates/forge-check/src/exec/pattern.rs:63",
  ["crates/forge-packs/src/load/items/enforce.rs:95","crates/forge-packs/src/model/grep.rs:21"],
  "A grep pattern is compiled at load only to validate it (the Pattern is dropped), kept as String in the model, and compiled again on every rule run with RegexBuilder; the load and run compiles are two owners of one pattern.",
  "enforce.rs:95 if let Err(m) = Pattern::new(text) { ... }  //  pattern.rs:72 Compiled { regex: compile(p, g.ignore_case)?, ..}",
  "drift")
f("DR1","tool-run","ast-grep rule of an enforcement","crates/forge-check/src/exec/astgrep.rs:112",
  ["crates/forge-check/src/exec/astgrep.rs:50","crates/forge-check/src/exec/astgrep.rs:36"],
  "An ast-grep rule object is deserialised and compiled at load (Grammars::check_ast_grep) and the result discarded; every rule run clones the map and deserialises/compiles it again.",
  "fn check_ast_grep(..) { compile(\"check\", lang, map).map(|_| ()) }  //  fn compiled(..) { compile(job.rule.id.as_str(), lang, &a.rule) }",
  "drift")
f("PERF","hooks-session","test blocks compiled from the catalog","crates/forge-app/src/hook/runtime/mod.rs:334",
  ["crates/forge-check/src/functions/tests.rs:232","crates/forge-app/src/hook/decide/post.rs:84","crates/forge-app/src/hook/decide/post.rs:221"],
  "In one PostToolUse process for an edit of a test file, approvals() calls the test_edits port, which compiles every test-block ast-grep rule of the catalog (TestBlocks::of_catalog) and reads the base through git; the after-edit run then executes the test-edits engine function, which compiles all test blocks again and reads the base again. TestBlocks is pack data compiled at use (DR1) with no owner kept per process.",
  "runtime/mod.rs:334 let blocks = TestBlocks::of_catalog(self.planning.catalog()?)  //  functions/tests.rs:232 let blocks = match TestBlocks::of_catalog(engine.catalog) {",
  "smell")
f("PERF","tool-resolution-provision","tool specs of a catalog","crates/forge-app/src/hook/runtime/planning.rs:149",
  ["crates/forge-app/src/hook/runtime/planning.rs:186","crates/forge-app/src/check.rs:165","crates/forge-app/src/wiring.rs:292","crates/forge-app/src/hook/runtime/mod.rs:497","crates/forge-app/src/project.rs:233","crates/forge-tools/src/spec.rs:25"],
  "ToolSpecs::from_catalog deep-clones every Tool of the catalog (Arc::new(t.clone())). A hook process with a stale plan cache does it in tools_same (planning.rs:186), again in plan() (planning.rs:149), and again in ready() for the after-edit run (check.rs:165 via ToolBase::new); forge check does it in Loaded::plan (project.rs:233) and again in ready(). The value is per command but is rebuilt per step.",
  "ToolSpecs { by_id: tools.into_iter().map(|t| (t.id.clone(), Arc::new(t.clone()))).collect() }",
  "smell")
f("DRIFT","hooks-session","session plan cache freshness","crates/forge-app/src/hook/runtime/planning.rs:183",
  ["crates/forge-app/src/hook/cache.rs:428","crates/forge-app/src/hook/runtime/planning.rs:1"],
  "On a project-level cache hit, tools_same calls self.catalog() (a full Catalog::load of the bundled and project packs) and clones every tool spec before looking at the recorded answers, even when there are none; spec 09.20 says an unchanged plan is read 'without planning' and the module says 'the hook cache answers the common case without any of them', but every hook that reads the session plan loads the catalog.",
  "Some(root) => self.catalog().is_ok_and(|catalog| { let specs = ToolSpecs::from_catalog(catalog); ... answers.iter().all(..) })",
  "drift")
f("PERF","hooks-session","file text at the turn's base","crates/forge-app/src/hook/runtime/mod.rs:117",
  ["crates/forge-app/src/hook/runtime/catalogues.rs:33","crates/forge-app/src/hook/runtime/edits.rs:76","crates/forge-app/src/hook/runtime/types.rs:217","crates/forge-app/src/hook/runtime/mod.rs:338","crates/forge-core/src/world/git.rs:250"],
  "base_text spawns `git rev-parse HEAD` (when the turn has no base) and one `git cat-file blob` per call; in one PostToolUse it is called per catalogue x file, per wanted setup action, by test_edits and per file of the type check, with no reuse of HEAD or of a file already read, while the Git port offers show_many.",
  "None => git.head()?, ... Some(rev) => Ok(git.show(&rev, path)?)",
  "smell")
f("PERF","hooks-session","session plan cache fingerprint","crates/forge-app/src/hook/cache.rs:420",
  ["crates/forge-app/src/hook/cache.rs:433"],
  "On a cache miss the hook process fingerprints the inputs (reads and hashes the records, forge.yaml, the personal file and every file under .forge/) in fresh(), then again in store() for the new plan.",
  "if cached.key != fingerprint(inputs, &cached.files()) {  //  plan.key = fingerprint(inputs, &plan.files());",
  "smell")
f("PERF","capabilities","capabilities of a plan","crates/forge-app/src/hook/runtime/mod.rs:445",
  ["crates/forge-app/src/hook/runtime/mod.rs:165","crates/forge-app/src/hook/decide/post.rs:177","crates/forge-app/src/hook/decide/post.rs:187"],
  "A PostToolUse on a shell command that names forge gathers the plan's capabilities in capabilities_at (trigger) and again in loads(), in the same process.",
  "let capabilities = Capabilities::gather(plan);  //  forge_capabilities::loads(line, &Capabilities::gather(plan), ..)",
  "smell")
f("ERR","capabilities","selector configuration","crates/forge-app/src/hook/runtime/mod.rs:149",
  ["crates/forge-capabilities/src/config.rs:67","crates/forge-app/src/report/sources/machine.rs:65"],
  "The hook drops a selector.yaml read or parse error with .ok(), so the capability path treats a broken configuration as OffReason::NoConsent; status reports the same file's error.",
  "let config = SelectorConfig::load(world.home.selector_configuration().as_deref()).ok();",
  "defect","a selector.yaml with a YAML syntax error and consent given: the hook selects no capability and says nothing of the error; `forge status` shows it")
f("ERR","capabilities","capability triggers","crates/forge-app/src/hook/runtime/mod.rs:113",
  ["crates/forge-capabilities/src/triggers.rs:170"],
  "The embedded triggers are parsed once per hook process and a failure (shape or YAML) is dropped with .ok(): every trigger then answers nothing with no note.",
  "self.triggers.get_or_init(|| Triggers::embedded().ok()).as_ref()",
  "smell")
f("DR1","tool-run","version-at-least version","crates/forge-packs/src/model/keys.rs:434",
  ["crates/forge-packs/src/model/keys.rs:284","crates/forge-check/src/exec/keys/ops/versions.rs:43","crates/forge-core/src/version.rs:160"],
  "The loader parses a version-at-least `version` as a VersionRange and drops it; the model keeps the String and the check compares it as a dotted version (compare_dotted, non-digits read as 0). Two readings of one value: range at load, dotted text at use.",
  "VersionRange::parse(v).map_err(..)?; ... version: a.version.clone()  //  compare_dotted(&lo.to_string(), want).is_lt()",
  "defect","`version-at-least: {version: '>=3.0'}`: load accepts it; at use want reads as 0.0.0, so no value is ever below it and the rule never fires")
f("DR1","tool-run","pack data regex of an extension","crates/forge-extensions/src/typescript/test_runners/edit.rs:226",
  ["crates/forge-extensions/src/docker/nonroot.rs:38","crates/forge-extensions/src/terraform/tflint.rs:138","crates/forge-extensions/src/docker/compose/advice.rs:78","crates/forge-packs/src/load/data.rs:96"],
  "Regular expressions in extension data (Edits.object, docker nonroot_images, tflint used, compose-services imports) are checked at load only as strings by the data schema and compiled per call; a bad one surfaces only at run time, and Edits.object's failure is dropped (.ok()?), so the runner edit is silently not proposed.",
  "let re = Regex::new(pattern).ok()?;",
  "drift")
f("PERF","tool-run","duration and version literals","crates/forge-check/src/exec/keys/ops/requirements.rs:32",
  ["crates/forge-check/src/exec/keys/ops/requirements.rs:45","crates/forge-check/src/exec/keys/ops/requirements.rs:53","crates/forge-check/src/exec/keys/ops/versions.rs:66"],
  "Literal regexes are compiled on every call (three per duration_seconds, one per full_version) and a compile failure returns None silently, unlike the crate's OnceLock literals.",
  "let short = Regex::new(r\"^([0-9]+(?:\\.[0-9]+)?)(ms|s|m|h|d|w)$\").ok()?;",
  "smell")
f("ERR","tool-run","line of a key in a document","crates/forge-check/src/exec/keys/doc.rs:67",
  [],
  "The line lookup of a key compiles a regex per call from the escaped key and drops a compile failure with .ok()?, giving a finding without a line.",
  "let re = Regex::new(&format!(\"(?m){pattern}\")).ok()?;",
  "smell")
f("DUP","other","regex literal compiled once","crates/forge-extensions/src/support/mod.rs:24",
  ["crates/forge-ecosystems/src/python/mod.rs:49","crates/forge-tools/src/output.rs:9","crates/forge-tools/src/read/diagnostics.rs:14","crates/forge-check/src/exec/shell.rs:108","crates/forge-tools/src/versions.rs:151"],
  "Three idioms answer 'a literal regex compiled once': the extensions' regex! macro (LazyLock, expect), ecosystems' inline LazyLock+expect, and forge-tools/forge-check OnceLock<Option<Regex>> with .ok() that silently disables the matcher. No forge-core owner.",
  "static RE: OnceLock<Option<regex::Regex>> = OnceLock::new(); ... .ok()  //  macro_rules! regex { .. LazyLock::new(|| regex::Regex::new($src).expect(\"a valid regex\")) }",
  "drift")
f("DUP","notes-text-output","location line of tool output","crates/forge-check/src/exec/shell.rs:110",
  ["crates/forge-tools/src/read/diagnostics.rs:16"],
  "Two regexes read 'path:line[:column][:] message': the shell action's allows a path without an extension and with spaces, the tool diagnostics' requires `name.ext` and no spaces.",
  "shell.rs: ^(?P<path>[^:\\s][^:]*?):(?P<line>[0-9]+)...  //  diagnostics.rs: ^(?P<path>[^\\s:]+\\.[^\\s:]+):(?P<line>[0-9]+)...",
  "drift","`Makefile:3: missing separator`: the shell action reads a finding at Makefile:3; the diagnostics reader reads no location")
f("DUP","packs-loading-model","{name} placeholders of a template","crates/forge-packs/src/model/values.rs:240",
  ["crates/forge-core/src/template.rs:45","crates/forge-packs/src/load/checks.rs:235","crates/forge-packs/src/load/checks.rs:117"],
  "forge-packs keeps its own placeholder scanner for load checks; forge_core::template (the one reader that fills templates at run) treats a `{{...}}` span as literal text, the copy does not.",
  "values.rs: while let Some(start) = rest.find('{') { ... }  //  template.rs: if template[s..].starts_with(\"{{\") { i = ...; continue; }",
  "defect","shell action `docker ps --format '{{files}}'`: load (checks.rs:235) counts it as receiving {files}; at run the {{files}} span is literal and no files are passed")
f("DUP","conditions-plan","version range from bounds","crates/forge-model/src/plan.rs:941",
  ["crates/forge-packs/src/load/migrations.rs:87","crates/forge-packs/src/load/migrations.rs:106","crates/forge-ecosystems/src/python/mod.rs:130"],
  "A range between two parsed Versions is built by formatting `>=a <b` and reparsing the text, with .ok() dropping a failure, in three places; forge-core's VersionRange has no constructor from bounds.",
  "let text = match to { Some(to) => format!(\">={from} <{to}\"), None => format!(\">={from}\") }; VersionRange::parse(&text).ok()",
  "smell")
f("ERR","packs-loading-model","migration move condition","crates/forge-packs/src/load/migrations.rs:42",
  ["crates/forge-packs/src/load/migrations.rs:47"],
  "A migration's condition that fails to convert becomes Condition::always() and a range that fails to parse becomes 'any release' (uses(tool, None)): both failures widen the move silently instead of being load issues.",
  "Condition::try_from_node(node).unwrap_or_else(|_| Condition::always())  //  fn range(text) -> Option<VersionRange> { VersionRange::parse(text).ok() }",
  "smell")
f("DR1","tool-run","command models of a catalog","crates/forge-check/src/exec/pattern.rs:143",
  ["crates/forge-guard/src/model.rs:29","crates/forge-app/src/hook/runtime/planning.rs:222"],
  "A grep enforcement with records.installs rebuilds CommandModels from the catalog on every rule run (clones every command model and checks alias collisions, a load-time validation done downstream); the hook keeps one per process, the run does not.",
  "Some(r) if r.installs.is_some() => match forge_guard::CommandModels::from_catalog(exec.catalog) {",
  "smell")
f("DUP","test-harness","escape sequences of terminal output","crates/forge-tests/src/terminal.rs:261",
  ["crates/forge-tools/src/output.rs:12"],
  "The harness strips escapes with its own copy of strip_ansi's regex whose CSI parameter class lacks ':'.",
  "terminal.rs: \\x1b\\[[0-9;?<=>]*[ -/]*[@-~]  //  output.rs: \\x1b\\[[0-?]*[ -/]*[@-~]",
  "smell","`\\x1b[38:5:1m`: forge strips it, the harness leaves it in the text it asserts on")
f("ERR","other","Claude Code minimum version","crates/forge-app/src/apply/ask.rs:37",
  [],
  "The constant CLAUDE_CODE_MIN is parsed at use and a parse failure silently skips the 12.6 refusal.",
  "let Ok(minimum) = Version::parse(CLAUDE_CODE_MIN) else { return Ok(()); };",
  "smell")
with open(O+'c13-perf.findings.jsonl','w') as fh:
    for d in F: fh.write(json.dumps(d)+'\n')
rows=[{"id":"c13-1","file":"crates/forge-app/src/hook/runtime/planning.rs","line":183,"concept":"session plan cache freshness (tool table answers unchanged)","family":"hooks-session","kind":"local","same_as":[],"note":"closure tools_same inside Planning::session; loads the catalog and clones ToolSpecs on every project-level cache hit (DRIFT 09.20)"},
      {"id":"c13-2","file":"crates/forge-extensions/src/support/mod.rs","line":24,"concept":"regex literal compiled once","family":"other","kind":"owner","same_as":["crates/forge-tools/src/output.rs:9","crates/forge-tools/src/read/diagnostics.rs:14","crates/forge-check/src/exec/shell.rs:108","crates/forge-tools/src/versions.rs:151"],"note":"regex! macro; other crates use OnceLock<Option> with .ok() or inline LazyLock"}]
with open(O+'c13-perf.rows.jsonl','w') as fh:
    for r in rows: fh.write(json.dumps(r)+'\n')
print(len(F))
