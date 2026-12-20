import json
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
rows=[json.loads(l) for l in open(S+'/p1/p09.jsonl')]
extra=[
 {"file":"crates/forge-extensions/src/python/whole.rs","line":22,"label":"Located::path","concept":"file a whole-project finding is reported in","family":"extensions","kind":"local","same_as":[],"note":"trait method, implemented by condor Hit and import-linter PlacedChain"},
 {"file":"crates/forge-extensions/src/python/whole.rs","line":28,"label":"Located::key","concept":"identity of a whole-project finding across runs","family":"git-change-turn","kind":"local","same_as":[],"note":"trait method; the engine's rerun keys (forge-check drop_seen) answer the same question"},
 {"file":"crates/forge-extensions/src/python/whole.rs","line":30,"label":"Located::line","concept":"line of a whole-project finding","family":"extensions","kind":"local","same_as":[],"note":"trait method, for ordering only"},
 {"file":"crates/forge-extensions/src/supply_chain/new_deps/mod.rs","line":182,"label":"table::EMPTY","concept":"empty JSON object for a missing table","family":"documents-config","kind":"local","same_as":[],"note":"static fallback of table()"},
 {"file":"crates/forge-extensions/src/support/mod.rs","line":26,"label":"regex!::RE","concept":"regex compiled once","family":"notes-text-output","kind":"local","same_as":[],"note":"the static each regex! expansion declares"},
]
def src(f,l):
    try: return open(R+f).read().split('\n')[l-1].strip()[:160]
    except Exception: return ''
# corrections: (file,line) -> (verdict, why)
C={}
def c(f,l,why): C[('crates/forge-extensions/src/'+f,l)]=why
c('support/text.rs',30,"kind is copy, not owner: same 'a, b and c' joiner in forge-guard/src/decider/package.rs:152 (list) and inline in forge-app/src/hook/decide/post.rs:243; same_as must list both")
c('support/mod.rs',216,"add DR1: a check's `with` is deserialised per call; the registry (forge-sdk registry.rs:195) registers schemas for data only, so a `with` that does not fit is found at run time, never at load")
c('support/mod.rs',273,"add DR1: a setup action's `value` has no load-time schema (registry registers data only); value structs without deny_unknown_fields accept a misspelt key silently")
c('support/tools.rs',11,"add DR1: the op literal (ToolCall::new(tool, \"lint\")) is checked against the tool file only at run time; an unknown op becomes ToolAnswer::Skipped -> ExtError::Skipped, i.e. a ran rule with a note")
c('support/tools.rs',21,"add DR1: same as read_tool: op names and reader/no-reader expectation (ExtError::NoReader) checked only at run time")
c('support/env_template.rs',74,"same_as lists the row itself (env_template.rs:74); data hygiene (G16): drop the self reference")
c('kubernetes/helm/lint.rs',49,"same_as lists the row itself (lint.rs:49); drop the self reference")
c('kubernetes/helm/lint.rs',55,"same_as lists lint.rs:78, a line of this same function, as a copy; drop it")
c('terraform/tflint.rs',115,"same_as lists the row itself (tflint.rs:115); drop the self reference")
c('terraform/tflint.rs',155,"same_as lists the row itself (tflint.rs:155); drop the self reference")
c('terraform/tflint.rs',71,"same_as lists tflint.rs:155 (its own helper) as a copy; the copies are the other create_dir_all+map_err sites only")
c('typescript/snapshot_stale.rs',102,"same_as lists the row itself (snapshot_stale.rs:102); drop the self reference")
c('typescript/public_api.rs',207,"same_as lists public_api.rs:208, a line of this same function; drop it")
c('typescript/snapshot_stale.rs',19,"kind is copy, not local: a per-extension cap on findings duplicates the run's cap (forge-check settle.rs:148, policy.rs:245 CAP=15, Unlimited in the full report) and drops the rest silently")
c('typescript/snapshot_stale.rs',34,"add DUP: caps its candidates at MAX_SHOWN itself (line 60), the run's disposition owns the cap (08.50/08.51)")
c('docs/mentions.rs',26,"kind is copy, not local: SHOWN=5 with its own '(and N more)' re-makes the run's cap and count (08.51) inside one candidate's message")
c('docs/mentions.rs',106,"add DUP: message() caps hits and writes '(and N more)' itself; settle.rs owns cap and '... and <n> more'")
c('docs/mentions.rs',42,"add INV4: the docs pack's extension knows Python and TS/JS definition syntax by name (Lang, python_defs, script_defs); a third language needs Rust")
c('openapi/specs.rs',28,"kind is copy, not local: Redocly's config file is also listed by packs/openapi/tools/redocly.yaml:34 and config-ratchet.yaml:6 (which adds .redocly.yaml)")
c('openapi/specs.rs',29,"kind is copy, not local, and the copies differ: spectral.yaml:33 lists .spectral.js too; a project with only .spectral.js gets Redocly's recommended rules, not its ruleset")
c('openapi/specs.rs',75,"add DUP: picks the linter from its own config-file lists (REDOCLY_CONFIG, SPECTRAL_RULESETS) instead of the tool files' config places")
c('typescript/test_runners/mod.rs',205,"same_as should be the engine's installed-package directory (forge-app/src/servers.rs:347 package_dir: environment record, hoisted dirs above the unit); this reads only <unit>/node_modules/<name>/package.json: DUP with a difference")
c('docker/compose/services.rs',143,"kind is copy, not local: the settings shape is declared twice, as JSON schema in packs/docker/compose/pack.yaml:17 (validated at load) and as this Rust struct")
c('docker/compose/setup.rs',20,"add DR1: action value without deny_unknown_fields and without a load-time schema")
c('docker/compose/setup.rs',32,"add DR1: Modules has no deny_unknown_fields; `extra:` for `extras:` loads and is ignored")
c('python/pytest_settings/mod.rs',28,"add DR1: action value (and Layout, PluginOff, Plugin, Strict, Forms) without deny_unknown_fields or load-time schema")
c('typescript/test_runners/mod.rs',28,"add DR1: action value (and Network, Package, Runner, Edits, SetupFile, RunnerVersion, Texts) without deny_unknown_fields or load-time schema")
c('python/condor.rs',64,"add DEAD/DOC: data/condor.yaml left_to entries carry `tool` and `op` keys no field reads (no deny_unknown_fields), and the doc comment names them as if read")
c('docker/compose/advice.rs',29,"add LIT: the NotImported reason names conftest.py for every language, a JS/TS suite included")
c('kubernetes/manifests.rs',83,"add DR9: YAML top-level keys read by line prefix (`apiVersion:`), not by forge-core's YAML reader; a quoted key is missed")
c('typescript/public_api.rs',297,"add DR9: JS/TS read by regex with comments blanked by a regex, while the crate parses TS with tree-sitter (snapshot_stale.rs:113); `//` inside a string blanks the rest of the line")
c('python/public_api.rs',146,"add PERF: warners and categories found by a fixed point that restarts a full scan (each `warns` a dfs) after every insertion: quadratic in the project's defs")
c('python/import_linter.rs',26,"add DR8: lint-imports' exit meanings live in Rust; tool files declare them (`read: exit: {ok, found}`, e.g. spectral.yaml:22)")
c('python/import_linter.rs',27,"add DR8: as EXIT_KEPT")
c('supply_chain/new_deps/npm.rs',92,"add DUP: npm's public registry URL is data (new-deps.yaml registries.npm.url) and again a Rust regex here")
c('python/pinned_requirements.rs',10,"agree; note the files are whatever the rule's scope gives: no role read")
items=[]
for r in rows+extra:
    f,l=r['file'],r['line']; lab=r.get('label') or r.get('type')
    key=(f,l)
    ev=f"{f}:{l} `{src(f,l)}`"
    if key in C:
        items.append({"item":f"{f}:{l} {lab}","verdict":"correct","why":C[key],"evidence":ev})
    elif r in extra:
        items.append({"item":f"{f}:{l} {lab}","verdict":"new","why":"no p09 row: "+r['note'],"evidence":ev})
    else:
        items.append({"item":f"{f}:{l} {lab}","verdict":"agree","why":f"read in full: {r['concept']} ({r['kind']}, {r['family']})"+(f"; {r['note']}" if r.get('note') else ''),"evidence":ev})
with open(S+'/close/c15-ext.items.jsonl','w') as o:
    for i in items: o.write(json.dumps(i)+'\n')
with open(S+'/close/c15-ext.rows.jsonl','w') as o:
    for r in extra:
        o.write(json.dumps({"file":r['file'],"line":r['line'],"label":r['label'],"concept":r['concept'],"family":r['family'],"kind":r['kind'],"same_as":r['same_as'],"note":r['note']})+'\n')
print(len(items), sum(1 for i in items if i['verdict']=='correct'), len(C))
missed=[k for k in C if k not in {(r['file'],r['line']) for r in rows+extra}]
print('unmatched corrections',missed)
