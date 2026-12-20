import json
W='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/_f3w/'
L=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
d={r['concept']:r for r in L}
ops=[]
def S(c,fields,why): 
    assert c in d,c; ops.append({'op':'set','concept':c,'fields':fields,'why':why})
# 1
S('JSON in-place edit, key paths, file URIs, relative paths',
 {'implementations':[{'at':'crates/forge-core/src/json_edit.rs:1','kind':'owner'},{'at':'crates/forge-core/src/keypath.rs:1','kind':'local'},{'at':'crates/forge-core/src/file_uri.rs:1','kind':'local'},{'at':'crates/forge-core/src/relpath.rs:1','kind':'local'}],
  'status':'single','owner_now':'crates/forge-core/src/json_edit.rs:1'},
 "not one mechanism: four forge-core modules each with its own header and records — json_edit.rs:1 \"A JSON(C) object document edited in place\", keypath.rs:1 \"The one key-path language over a document read as a value\", file_uri.rs:1 \"`file://` URIs of paths, as language servers write them\", relpath.rs:1 \"Path normalisation, lexical only\"; the ledger owns them in \"JSON(C) document edited in place\", \"key path as written\", \"file uri of a path\", \"lexical normal form of a path\". This record is kept only for its ARCHITECTURE.md Owns-table DOC finding; the three other modules are marked local (owned in their own records)")
# 24
S('crate description of forge-capabilities',
 {'status':'multi-differ','implementations':[{'at':'crates/forge-capabilities/src/lib.rs:3','kind':'owner'},{'at':'crates/forge-capabilities/Cargo.toml:3','kind':'copy'}],
  'differences':[{'input':'how many gates a capability passes, and whether capabilities have tests','answers':['crates/forge-capabilities/Cargo.toml:3: \"the three gates ... delivery, capability tests and `forge use`\"','crates/forge-capabilities/src/lib.rs:3: \"Two gates, each with one owner: **active** ... and **relevant**\"; its module list (lib.rs:7-15) names no capability tests']}],
  'owner_should':'forge_capabilities lib.rs crate doc; Cargo.toml description one line derived from it',
  'enforce':'scripts/ci/architecture.py compares each crate Cargo.toml description with the first line of its lib.rs doc (equal text)'},
 "copy that differs: Cargo.toml:3 `description = \"Layer 4 of Forge: capability triggers, the three gates, the capability selector port and its configured implementation, delivery, capability tests and `forge use`.\"` vs lib.rs:3 `//! A capability reaches the agent only when the task needs it. Two gates, each with one owner:`")
# 32
S('dry run of a setup command',
 {'status':'multi-differ',
  'implementations':[{'at':'crates/forge-app/src/writing.rs:20','kind':'owner'},{'at':'crates/forge-app/src/apply/round.rs:244','kind':'copy'},{'at':'crates/forge-app/src/remove.rs:96','kind':'copy'},{'at':'crates/forge-app/src/writing.rs:25','kind':'local'},{'at':'crates/forge-app/src/apply/mod.rs:33','kind':'local'},{'at':'crates/forge-app/src/apply/round.rs:123','kind':'local'},{'at':'crates/forge-app/src/remove.rs:23','kind':'local'},{'at':'crates/forge-tests/tests/forge/s10_apply/record.rs:102','kind':'test'},{'at':'crates/forge-tests/tests/forge/s10_apply/record.rs:91','kind':'test'}],
  'differences':[{'input':'a level with drift (an owned file edited by hand since the record), run with --dry-run','answers':['forge apply --dry-run (apply/round.rs:244-247 `if flags.dry_run { ctx.out.print(&diff_text(&a.prepared.changes))?; return Ok(answers.ended(Exit::Done)); }`): the diffs, then the drift lines (writing.rs:25-26 `crate::report::diff_text(change_lines(cs)..., cs.drift().iter().map(ToString::to_string))`)','forge remove --dry-run (remove.rs:96-98 `if flags.dry_run { ctx.out.print(&diffs(&cs))?; return Ok(Exit::Done); }`): the diffs only (writing.rs:20-21 `change_lines(cs).into_iter().map(|c| c.diff).collect()`), the drift is not shown']}],
  'owner_should':'forge_app::writing: one dry-run text of a change set (diffs then drift) used by apply and remove',
  'enforce':'remove.rs and round.rs call one writing::dry_run(ctx, cs); a behaviour test of forge remove --dry-run on a drifted level pins the drift lines'},
 "two dry runs, each its own branch, printing different texts: round.rs:244 prints `diff_text(...)` (writing.rs:25 \"`forge diff`'s text of a change set (11.23): its diffs, then its drift\") and remove.rs:96 prints `diffs(&cs)` (writing.rs:20, diffs only)")
# 60
S('module map of a crate',
 {'status':'multi-differ',
  'implementations':[
   {'at':'crates/forge-tools/src/lib.rs:3','kind':'owner'},{'at':'crates/forge-tools/README.md:8','kind':'copy'},
   {'at':'crates/forge-apply/src/lib.rs:9','kind':'copy'},{'at':'crates/forge-apply/README.md:13','kind':'copy'},
   {'at':'crates/forge-core/src/lib.rs:3','kind':'copy'},{'at':'crates/forge-core/README.md:7','kind':'copy'},
   {'at':'crates/forge-capabilities/src/lib.rs:7','kind':'copy'},{'at':'crates/forge-capabilities/README.md:15','kind':'copy'},
   {'at':'crates/forge-ecosystems/src/lib.rs:5','kind':'copy'},{'at':'crates/forge-ecosystems/README.md:8','kind':'copy'},
   {'at':'crates/forge-guard/src/lib.rs:3','kind':'copy'},{'at':'crates/forge-guard/README.md:15','kind':'copy'},
   {'at':'crates/forge-model/src/lib.rs:7','kind':'copy'},{'at':'crates/forge-model/README.md:19','kind':'copy'},
   {'at':'crates/forge-packs/src/lib.rs:4','kind':'copy'},{'at':'crates/forge-packs/README.md:11','kind':'copy'},
   {'at':'crates/forge-services/src/lib.rs:6','kind':'copy'},{'at':'crates/forge-services/README.md:14','kind':'copy'},
   {'at':'crates/forge-tests/src/lib.rs:6','kind':'copy'},{'at':'crates/forge-tests/README.md:35','kind':'copy'},
   {'at':'crates/forge-app/README.md:34','kind':'copy'},{'at':'crates/forge-check/README.md:16','kind':'copy'},
   {'at':'crates/forge-extensions/README.md:10','kind':'copy'},{'at':'crates/forge-sdk/README.md:11','kind':'copy'},
   {'at':'crates/forge-launcher/README.md:6','kind':'copy'}],
  'owner_now':'crates/forge-tools/src/lib.rs:3',
  'differences':[
   {'input':'forge-tools: which modules the crate has (lib.rs:23-39 `pub mod audit; config; format; launch; ops; output; provision; read; resolve; runner; sdk; serve; served; spec; unit; versions`)','answers':['crates/forge-tools/src/lib.rs:3-17 lists spec, resolve, provision, ops, read, config, audit, format, launch, served, serve, sdk (no runner, unit, output, versions)','crates/forge-tools/README.md:8-17 table lists spec, resolve, provision, runner, ops, read, config, audit, serve, unit (no format, launch, served, sdk, output, versions)']},
   {'input':'where a crate keeps its module map','answers':['in both README.md and the lib.rs crate doc: forge-apply, forge-capabilities, forge-core, forge-ecosystems, forge-guard, forge-model, forge-packs, forge-services, forge-tests, forge-tools','in README.md only (lib.rs has no `//! - ` module list): forge-app (README.md:34 \"## Inside\"), forge-check, forge-extensions, forge-launcher, forge-sdk']}],
  'owner_should':'each crate\'s lib.rs crate doc (one module list, next to the `pub mod` lines); README.md links to it and lists no modules',
  'enforce':'scripts/ci/architecture.py: every `pub mod` of a crate\'s lib.rs is named in its crate-doc module list and nothing else is; README.md holds no module list'},
 "copies per crate that differ: forge-tools lib.rs:3 `//! - [`spec`]: the Catalog's tools by id` ... vs README.md:8 `| `spec` | `ToolSpecs`: the Catalog's tools by id.` with `| `runner` |` and `| `unit` |` rows lib.rs lacks; the old site forge-app README.md:135 is the \"## Gaps\" section (\"Audits read `effective` only through `effective.op`\"), not a module map, so it is replaced by README.md:34 \"## Inside\"")
# 64
S('no tests in library crates',
 {'status':'multi-same',
  'implementations':[{'at':'ARCHITECTURE.md:73','kind':'owner'},{'at':'design/adr/0007-tests-one-way-real-tools.md:12','kind':'copy'}],
  'owner_now':'ARCHITECTURE.md:73','owner_should':'ARCHITECTURE.md INV8 (ADR 0007 records the decision)',
  'enforce':'scripts/ci/architecture.py: no `#[cfg(test)]`/`#[test]` under crates/*/src and no crates/*/tests outside forge-tests; nothing checks it today'},
 "the rule is stated twice and enforced nowhere: ARCHITECTURE.md:73 `8. No compatibility code. No unit tests or doctests in library crates` and ADR 0007:12 `Library crates have no unit tests or doctests.`; the old site .github/workflows/ci.yml:30 is the lint job's checkout (`- uses: actions/checkout@...`), whose steps are only `cargo fmt --all --check`, `cargo clippy ...`, `python3 scripts/ci/architecture.py ...`, `qlty_gate.py`; grep finds no unit-test check in scripts/ci or the workflow, so ci.yml is dropped from the implementations")
# 68
S('operation reference in a tool file',
 {'status':'multi-differ',
  'implementations':[{'at':'crates/forge-packs/src/load/support/tool.rs:306','kind':'copy'},{'at':'crates/forge-packs/src/load/support/versions.rs:90','kind':'copy'}],
  'owner_now':'crates/forge-packs/src/load/support/tool.rs:306',
  'differences':[{'input':'an operation key that is not a valid OpName (e.g. `Bad_Op`) under a reader (`read:`) vs under a range\'s `ops:`','answers':['load/support/tool.rs:306-308 (reader): `OpName::parse(name).map_err(|e| ctx.issues.error(file, p.clone(), e.to_string())).ok()?` reports the parse error, then `if !operations.contains_key(&op) { ... \"the operation {name} is not declared in operations\" }`','load/support/versions.rs:90-98 (range ops): `match OpName::parse(name) { Ok(n) if operations.contains_key(&n) => ..., _ => ctx.issues.error(..., format!(\"the operation {name} is not declared in operations\")) }`: a name that does not parse is reported as undeclared']}],
  'owner_should':'one forge_packs::load::support fn op_ref(name, operations, file, pointer, ctx) -> Option<OpName> used by readers, range ops and every other operation reference',
  'enforce':'grep: `operations.contains_key` appears only in op_ref'},
 "copy with a difference: two hand-written checks of an operation name against the declared operations, tool.rs:306-308 and versions.rs:90-98 (grep `not declared in operations` finds exactly these two), already recorded as this record's DUP finding")
# 87
S('request part read as a type',
 {'status':'multi-same',
  'implementations':[{'at':'crates/forge-sdk/src/error.rs:33','kind':'owner'},{'at':'crates/forge-sdk/src/action.rs:336','kind':'copy'},{'at':'crates/forge-sdk/src/action.rs:410','kind':'copy'},{'at':'crates/forge-sdk/src/setup.rs:32','kind':'copy'},{'at':'crates/forge-sdk/src/data.rs:24','kind':'copy'},{'at':'crates/forge-extensions/src/support/mod.rs:211','kind':'delegate'},{'at':'crates/forge-extensions/src/support/mod.rs:278','kind':'delegate'},{'at':'crates/forge-extensions/src/support/mod.rs:54','kind':'delegate'}],
  'owner_now':'crates/forge-sdk/src/error.rs:33',
  'owner_should':'one forge_sdk fn read_part<T>(part, value) -> Result<T, SdkError> building the one shape error; settings/with/value/data call it',
  'enforce':'grep: `SdkError::DataShape {` is constructed only in read_part'},
 "same answer written four times: action.rs:337-338 `T::deserialize(&self.settings).map_err(|e| SdkError::DataShape { name: \"settings\".to_owned(), message: e.to_string() })`, action.rs:411-412 `... name: \"with\".to_owned() ...`, setup.rs:33-34 `... name: \"value\".to_owned() ...`, data.rs:26 `T::deserialize(value).map_err(|e| SdkError::DataShape { name: name.to_owned(), message: e.to_string() })` (grep `DataShape` finds exactly these four plus the variant at error.rs:33); each part differs only by its name")
# 129
S('where a report is read from',
 {'status':'single',
  'implementations':[{'at':'crates/forge-tools/src/read/json.rs:60','kind':'owner'},{'at':'crates/forge-tools/src/read/json.rs:36','kind':'local'},{'at':'crates/forge-tools/src/read/json.rs:46','kind':'local'},{'at':'crates/forge-tools/src/read/json.rs:89','kind':'local'},{'at':'crates/forge-tools/src/read/json.rs:119','kind':'local'},{'at':'crates/forge-tools/src/read/json.rs:136','kind':'local'},{'at':'crates/forge-tools/src/read/json.rs:13','kind':'glue'},{'at':'crates/forge-tools/src/read/json.rs:112','kind':'local'},{'at':'crates/forge-tools/src/read/lines.rs:102','kind':'delegate'},{'at':'crates/forge-packs/src/model/tool_reader.rs:367','kind':'glue'},{'at':'crates/forge-packs/src/model/tool_reader.rs:375','kind':'local'}],
  'owner_now':'crates/forge-tools/src/read/json.rs:60','owner_should':'forge_tools::read::json (document, items) over forge_packs::model::tool_reader::JsonRead'},
 "layering, and three sites that are not this concept dropped: model/tool_reader.rs:367 `pub struct JsonRead { pub items: String, pub fields }` is the data; forge-tools read/json.rs:60 `pub fn document(output: &str, items: &str)` finds the JSON document in the output and json.rs:89 `pub fn items(doc, spec, clean, line_of)` reads its items (helpers `holds` :36, `split_holder` :46, `field` :119, `source` :136); read/lines.rs:102 `fn json` calls them (`let doc = json::document(text, &spec.items)?;`). Dropped: forge-app report/sources/mod.rs:29 `pub(crate) struct Sources` and :103 `fn level(&self) -> Level { self.plan.level() }` build the `forge status` report, not a tool's report; read/lines.rs:185 `fn matched(patterns: &[LinePattern], ...)` matches line patterns (record \"reader's line part\")")
# finding on 22
ops.append({'op':'add_finding','concept':'config place of a code','finding':{'code':'DUP','at':'crates/forge-packs/src/model/support.rs:540','others':['crates/forge-tools/src/config/mod.rs:372'],'what':'The syntax of an `audit.effective.at` pointer (JSON-pointer escapes, `-` as append, `{group}` placeholders) is read by hand in two crates: forge-packs code_keys decodes `~1`/`~0` and cuts at `-` or `{`, forge-tools code_place fills placeholders and tests `ends_with(\"/-\")`.','evidence':'support.rs:544 `let pointer = |p: &str| cut(p.split(\'/\').skip(1).map(|s| s.replace(\"~1\", \"/\").replace(\"~0\", \"~\")));` / config/mod.rs:385-386 `let pointer = fill_pointer(at.pointers.first()?, code, &groups); let value = if pointer.ends_with(\"/-\") {`','severity':'smell','input':'a pointer `/tool/ruff/lint/extend-select/-`'},
 'why':'read both: support.rs:540-552 and forge-tools config/mod.rs:372-389 each parse the same pointer strings of `pub struct CodeAt { pub pointers: Vec<String> }` (tool_audit.rs:115)'})
json.dump(ops,open(W+'ops_special.json','w'))
print(len(ops))
