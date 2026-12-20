import sys; sys.path.insert(0,'.')
from account import *
import copy
R=[copy.deepcopy(r) for r in recs]
byc={r['concept']:r for r in R}
assert len(byc)==len(R)
def F(code,fam,concept,at,others,what,evidence,sev,src,gap,inp=''):
    return {"code":code,"family":fam,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":sev,"input":inp,"verdict":"confirmed","gap":gap,"src":src if isinstance(src,list) else [src],"placed_by":"final assembly"}
def add(concept,f):
    r=byc[concept]; f['family']=f['family'] or r['family']; f['concept']=concept; r['findings'].append(f)
disp={}  # source key -> disposition
# --- orphans
for fn,o in orph:
    tgt=o.get('handoff_concept') or o.get('concept')
    key=(o.get('src') or [o.get('source')])[0] if (o.get('src') or o.get('source')) else fn
    r=byc.get(tgt)
    if r and not any(norm_at(x.get('at'))==norm_at(o.get('at')) and x.get('code')==o.get('code') for x in r['findings']):
        f={k:v for k,v in o.items() if k not in ('handoff_concept','handoff_group','home_group','why_orphan','source')}
        f.setdefault('src',[o.get('source')] if o.get('source') else []); f['concept']=tgt; f.setdefault('family',r['family']); f.setdefault('gap','G3'); f['placed_by']='final assembly (orphan handoff)'
        r['findings'].append(f)
# g05 orphan 'name of a lone placeholder' -> covered by 'placeholders of a template' config.rs:230
# --- placements
P=[]
def place(src,concept,f): add(concept,f); disp[src]=('placed',concept,f['code'],f['at'])
place('fam/g05:F160','MCP servers set up in a project',F('DUP','','', 'crates/forge-app/src/hook/cache.rs:265',['crates/forge-app/src/servers.rs:258','crates/forge-app/src/report/sources/machine.rs:179','crates/forge-app/src/servers.rs:195'],
 "Which MCP servers a project has is selected three ways: apply (mcp_holding: active pack and a holding language), the hook plan (every catalog tool with serve.mcp), status (tools the plan's table resolves), and the type service's relays (every catalog tool's serve.mcp languages).",
 "cache.rs:265 `catalog.tools().filter_map(|t| Some(server_of(t.id.to_string(), t.serve.as_ref()?.mcp.as_ref()?)))`",'drift','fam/g05:F160','G2',"a serve.mcp tool of an inactive pack: no .mcp.json entry, yet hooks classify its tools by name and the type service relays its languages"))
place('fam/g08:F35','phase and base of a files enforcement',F('DR4','','', 'crates/forge-packs/src/load/checks.rs:93',[],"The 04.65 check keys files enforcements by (Phase, bool) where the bool is `base == BaseRef::Branch`, collapsing the base enum to a flag instead of comparing (Phase, BaseRef).",
 "checks.rs:93 `let phase_bases: BTreeSet<(Phase, bool)> = files.iter().map(|f| (f.phase, f.base == BaseRef::Branch)).collect();`",'smell','fam/g08:F35','G2'))
place('fam/g10:F330','executable of a pin',F('LIT','','', 'crates/forge-tests/tests/forge/s06_tools/support.rs:80',['crates/forge-tests/tests/forge/s06_tools/support.rs:49'],"actionlint_exe passes the literal \"actionlint\" twice beside the ACTIONLINT constant it also uses.",
 "support.rs:80 `installed_pin(\"actionlint\", &bundled_pin(ACTIONLINT), \"actionlint\", actionlint_project)`",'smell','fam/g10:F330','G2'))
place('fam/g10:F344','file modification time set to the past',F('LIT','','', 'crates/forge-tests/src/files.rs:89',[],"The harness spawns `touch -t 202001010000` to back-date a file; std File::set_modified does it in-process, and the date is a bare literal.",
 "files.rs:89 `Command::new(\"touch\").args([\"-t\", \"202001010000\"]).arg(path)`",'smell','fam/g10:F344','G2'))
place('fam/g10:F347',"platform triple of Forge's release archive",F('DUP','','', 'crates/forge-tests/src/release.rs:14',['crates/forge-core/src/platform.rs:65'],"The harness re-derives the release triple (Linux always musl) beside forge-core's forge_triple; they agree today and nothing ties them.",
 "release.rs:14-17 `pub fn triple() -> String { ... _ => \"unknown-linux-musl\"`",'drift','fam/g10:F347','G2'))
place('fam/g10:F279','pack test results written once per build',F('DUP','','', 'crates/forge-tests/src/pack_test.rs:200',['crates/forge-tests/src/paths.rs:187'],"ensure prunes old pack-test result directories by modification age with its own loop, a copy of paths.rs clear_old_runs' age pruning.",
 "pack_test.rs:200 `let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());` / paths.rs:187 same expression",'smell','fam/g10:F279','G2'))
place('fam/g10:F279#err','pack test results written once per build',F('ERR','','', 'crates/forge-tests/src/pack_test.rs:185',[],"When the results tmp directory cannot be created, ensure returns silently and the build has no recorded results.",
 "pack_test.rs:185 `if fs::create_dir_all(&tmp).is_err() {` (returns)",'smell','fam/g10:F279','G2'))
disp.pop('fam/g10:F279#err')
place('ver/g01:missed12','whether a path is strictly below a directory',F('DUP','','', 'crates/forge-model/src/units.rs:122',['crates/forge-apply/src/setup/propose.rs:324','crates/forge-check/src/exec/keys/tree.rs:97','crates/forge-check/src/run/steps.rs:153','crates/forge-model/src/facts.rs:344','crates/forge-model/src/roles/parts.rs:109','crates/forge-model/src/units.rs:192'],
 "'path strictly below a directory' (the directory itself excluded) is written inline at seven sites; forge-core relpath has no owner for it (split from 'at or under a directory', whose sites answer equality differently).",
 "e.g. units.rs:122 / steps.rs:153 `p.starts_with(&format!(\"{d}/\"))`-shaped prefix tests",'drift','ver/g01:missed12','G2'))
place('ver/g02:missed0','text of a JSON value',F('DUP','','', 'crates/forge-model/src/roles/source.rs:62',['crates/forge-core/src/keypath.rs:11'],"roles::source items() is a further copy of 'text of a JSON value': it renders numbers with serde's to_string, so a whole float reads differently than keypath::text.",
 "source.rs:62 `Value::Bool(_) | Value::Number(_) => vec![v.to_string()],`",'defect','ver/g02:missed0','G2',"a role source value 1.0 (TOML/JSON float): items() gives \"1.0\", keypath::text gives \"1\""))
place('ver/g02:missed5','data entry <data>.<key>',F('DUP','','', 'crates/forge-check/src/exec/action/tool.rs:238',['crates/forge-tools/src/sdk.rs:184','crates/forge-core/src/keypath.rs:11','crates/forge-check/src/exec/action.rs:205'],"A reader write `from: data` renders a non-string data value with serde's to_string, so a declared key whose value is null is written as the text \"null\" (keypath::text gives \"\"); the Null fallback for a missing entry in action.rs:205 is unreachable because load refuses it.",
 "tool.rs:236-239 `WrittenFrom::Data(entry) => match data_entry(exec, entry) { serde_json::Value::String(s) => s, other => other.to_string() }`",'drift','ver/g02:missed5','G2',"a data file with `key: null` named by a reader's writes: the written file holds `null`"))
place('close/c11-spec:missed0','probe of a found environment',F('DRIFT','','', 'crates/forge-app/src/environments.rs:350',['crates/forge-app/src/environments.rs:132'],"03.69: without a probe a file found is no environment; the no-probe branch makes the file's parent directory the root, so the caller's 'a file is not an environment' check never sees None.",
 "environments.rs:350 `let root = if path.is_dir() { path.to_path_buf() } else { path.parent()?.to_path_buf() };` / :132 `if probed.is_none() && found...is_some_and(|p| !p.is_dir()) { return None; }`",'defect','close/c11-spec:missed0','G11',"an ecosystem without a probe whose way finds a file (an interpreter path): it becomes an environment rooted at the file's directory"))
place('close/c11-spec:missed1','probe of a found environment',F('GAP','','', 'crates/forge-app/src/environments.rs:131',[],"03.69: no test pins a file found without a probe (no environment) nor a directory whose probe answers nothing (root without values).",
 "no sNN test for 03.69 names either case",'smell','close/c11-spec:missed1','G11'))
place('conv/fresh-r0:27','a level made ready',F('DUP','','', 'crates/forge-app/src/hook/runtime/mod.rs:489',['crates/forge-app/src/check.rs:157','crates/forge-app/src/activate.rs:136'],"SessionStart's activations build ToolBase, machine and FactsUnits themselves instead of going through check::ready, skipping WithEnvironments and resolver.finish, while `forge activate` reaches the same answer through checking -> ready.",
 "mod.rs:496-498 `ToolBase::new(..); wiring::machine(..); FactsUnits::of(..)` / check.rs:157 `pub(crate) fn ready<R>(..)`",'drift','conv/fresh-r0:27','G1'))
place('conv/fresh-r1:10','rule template copied across rules',F('GAP','','', 'crates/forge-check/src/exec/astgrep.rs:37',['packs/typescript/nextjs/rules/server-action-auth.yaml:14','packs/typescript/prisma/rules/no-query-in-loop.yaml:1'],"Engine gap behind the pack DUPs of this concept: every ast-grep rule is compiled with empty GlobalRules and the pack format has no shared-utility data, so a matcher block shared by rules can only be copied; the owner mechanism is missing.",
 "astgrep.rs:37 `RuleConfig::try_from(ser, &GlobalRules::default())`",'drift','conv/fresh-r1:10','G1'))
place('conv/fresh-r1:11','ast-grep type binding of a receiver',F('DUP','','', 'packs/python/sqlalchemy/rules/session-context.yaml:18',['packs/python/sqlalchemy/rules/no-commit-in-repository.yaml:8','packs/python/sqlalchemy/rules/no-query-in-loop.yaml:17','packs/python/sqlalchemy/rules/no-query-api.yaml:12','packs/python/fastapi/rules/no-session-in-background-task.yaml:15','packs/python/sqlalchemy/rules/no-concurrent-session.yaml:18'],"'What type is a SQLAlchemy session' (and a Drizzle database, in the drizzle and nextjs packs) is restated in every rule that binds a metavariable to it, and the lists differ.",
 "session-context.yaml:18 `C: {type: {package: sqlalchemy, name: [Session, AsyncSession]}}` / no-commit-in-repository.yaml:8 `name: [Session, AsyncSession, scoped_session, async_scoped_session]`",'defect','conv/fresh-r1:11','G1',"a scoped_session receiver: a session for no-commit-in-repository and no-query-in-loop, not for session-context"))
place('conv/fresh-r1:15',"test dependency versions of a pack's rule tests",F('DUP','','', 'packs/python/fastapi/rules/bounded-pagination.yaml:83',['packs/python/fastapi/rules/cors-credentials-wildcard.yaml:13','packs/python/fastapi/rules/basic-auth-compare-digest.yaml:26','packs/python/fastapi/rules/cors-explicit-origins.yaml:24','packs/typescript/tools/tsc.yaml:144'],"Each rule test pins its own version of the pack's framework with no pack-level owner (tests.defaults exists only in tsc.yaml), so one pack tests against several framework versions by accident.",
 "bounded-pagination.yaml:83 `version: \"0.162.0\"` / cors-credentials-wildcard.yaml:13 `version: 0.165.2`",'drift','conv/fresh-r1:15','G1'))
# --- moves for the M9 split
under=byc['whether a path is at or under a directory']; below=byc['whether a path is strictly below a directory']
keep=[]
for x in under['findings']:
    if x['at'] in ('crates/forge-check/src/run/steps.rs:153','crates/forge-model/src/facts.rs:344'):
        x=dict(x); x['concept']=below['concept']; x['note']='moved from "whether a path is at or under a directory" (M9 split, ver/g01:missed12)'; below['findings'].append(x)
    else: keep.append(x)
under['findings']=keep
# --- additions to existing findings (others) and corrections
def edit(concept,at,fn):
    hit=0
    for x in byc[concept]['findings']:
        if x['at']==at: fn(x); hit+=1
    assert hit,(concept,at)
edit('named groups of a regex match','crates/forge-tools/src/audit.rs:17',lambda x:(x['others'].append('crates/forge-check/src/exec/action/once.rs:186'),x.setdefault('src_extra',[]).append('ver/g04:missed5')))
disp['ver/g04:missed5']=('merged','named groups of a regex match','DUP','crates/forge-tools/src/audit.rs:17 (once.rs:186 attribution_key added to others)')
edit('unit holding a path','crates/forge-app/src/hook/cache.rs:47',lambda x:(x['others'].append('crates/forge-app/src/pipeline.rs:207'),x.setdefault('src_extra',[]).append('ver/g03:missed1')))
disp['ver/g03:missed1']=('merged','unit holding a path','DUP','crates/forge-app/src/hook/cache.rs:47 (pipeline.rs:207 consumer added to others)')
def fix_input(x):
    x['input']="`forge internal <function>` with no working directory (no cwd and no CLAUDE_PROJECT_DIR): repository() is NoWorkingDirectory, internal loads the bundled packs only and answers 'no such function' for a project pack's extension, while every other command refuses."
    x.setdefault('corrections',[]).append('ver/g08:missed3: repository() returns only NoGit, NoWorkingDirectory or NotInRepository; the I/O-error input was wrong')
edit('catalog of a level','crates/forge-cli/src/internal.rs:46',fix_input)
disp['ver/g08:missed3']=('correction applied','catalog of a level','DUP','crates/forge-cli/src/internal.rs:46 input corrected')
n=0
for r in R:
    for x in r['findings']:
        if 'crates/forge-model/src/deps.rs:16' in (x.get('others') or []):
            x['others']=['crates/forge-model/src/facts.rs:267' if o=='crates/forge-model/src/deps.rs:16' else o for o in x['others']]; x.setdefault('corrections',[]).append('ver/g09:missed8: deps.rs:16 is a use line; the lookup is facts.rs:267'); n+=1
        if r['concept']=='interpreter of an environment' and 'crates/forge-ecosystems/src/python/reach.rs:266' in (x.get('others') or []):
            x['others']=[o for o in x['others'] if o!='crates/forge-ecosystems/src/python/reach.rs:266']; x.setdefault('corrections',[]).append('ver/g09:missed8: reach.rs:266 derives the environment from a given interpreter, not an interpreter copy'); n+=1
assert n>=2
disp['ver/g09:missed8']=('correction applied','dependency a manifest declares; interpreter of an environment','-','deps.rs:16 -> facts.rs:267 in others; reach.rs:266 dropped from copies (install.sh:43 is correct where cited: release asset line)')
# --- merged (covered by an existing finding)
M={
 'fam/g05:F163':('waiting until a deadline','DOC ARCHITECTURE.md:85 (clock in library crates vs decision 7.14); DR6/INV3 twins refuted by close/c10-dr.ver:6'),
 'p1/p05#76':('monotonic clock read','DOC ARCHITECTURE.md:85; DR6 twins refuted by close/c10-dr.ver:6'),
 'p1/p06#36':('monotonic clock read','DOC ARCHITECTURE.md:85; DR6 twins refuted by close/c10-dr.ver:6'),
 'fam/g04:F51':('monotonic clock read','DOC ARCHITECTURE.md:85; DR6 twins refuted by close/c10-dr.ver:6'),
 'fam/g06:F104':('JSON shape of a note','DUP drift spec/11-outputs-and-cli.md:118 (same text)'),
 'fam/g06:F112':('exit code of a run status','DUP drift crates/forge-app/src/check.rs:118; size in one apply round SIZE crates/forge-app/src/apply/round.rs:236'),
 'fam/g07:F221':('exit of a use case','DOC smell crates/forge-app/src/activate.rs:124'),
 'fam/g07:F222':('kept launch and activation state','ERR smell crates/forge-app/src/exec.rs:47 (let _ = write_json for launch.json/activation.json)'),
 'fam/g08:F151':('entries of a record file','DR9 drift crates/forge-tests/src/record.rs:14'),
 'fam/g09:F63':('base tree copy','DUP defect crates/forge-extensions/src/python/whole.rs:105 and its siblings'),
 'fam/g09:F94':('exit of a use case','LIT/DUP/DR8 findings at crates/forge-cli/src/main.rs:158-178 over exit.rs'),
 'fam/g09:F100':('comparison with a base rerun','INV2 drift crates/forge-extensions/src/python/whole.rs:40'),
 'fam/g09:F154':('engine function run as an action','ERR smell crates/forge-check/src/exec/action/code.rs:30'),
 'ver/g02:missed1':('whether a value reads as on','DUP drift crates/forge-extensions/src/python/pytest_settings/file.rs:74 (input already states xfail_strict = 1: truthy off, key_true on)'),
 'ver/g03:missed4':('unit holding a path','DUP defect crates/forge-app/src/exec.rs:81 and unit whose directory is a directory DUP defect crates/forge-model/src/units.rs:133'),
 'ver/g01:missed3':('JSON pointer of key segments','DUP drift crates/forge-packs/src/issues.rs:172'),
 'ver/g04:missed0':('whether this Claude Code is new enough','ERR smell crates/forge-app/src/apply/ask.rs:35; DUP defect crates/forge-app/src/apply/ask.rs:40 in first executable on PATH'),
 'ver/g04:missed1':('whether the project configures a tool','DEAD drift crates/forge-check/src/tools.rs:31 (differs for an unknown tool)'),
 'ver/g04:missed2':('installed version of a package','DUP defect crates/forge-app/src/wiring.rs:122'),
 'ver/g04:missed3':('placeholders an operation template may name','DUP crates/forge-check/src/exec/action/tool.rs:72 ({dir} two meanings)'),
 'ver/g04:missed6':('version read from a written text','DOC drift crates/forge-core/src/version.rs:26'),
 'ver/g04:missed7':("launcher script running a tool's argv",'RACE crates/forge-check/src/exec/shell.rs:245'),
 'ver/g06:missed8':('terminal escape sequences removed','ERR smell crates/forge-tools/src/output.rs:12'),
 'ver/g07:missed0':('variables a declaration command sets','DUP drift crates/forge-guard/src/line/walk.rs:214'),
 'ver/g07:missed1':('which permissions the guard decides','DUP drift crates/forge-app/src/pack/policy.rs:170'),
 'ver/g07:missed2':('paths a tool call names','DUP defect crates/forge-app/src/hook/decide/events.rs:169'),
 'ver/g07:missed3':("length of a delivery's context",'DUP smell crates/forge-capabilities/src/deliver.rs:144'),
 'ver/g08:missed2':('project config refused','DUP drift crates/forge-app/src/hook/runtime/planning.rs:93 (config parsing adds no warnings today) and packs do not load DUP drift planning.rs:79 (the packs inversion)'),
 'ver/g08:missed4':('whether a pack file name is YAML','DUP drift crates/forge-packs/src/load/layout.rs:188 (input already: parsed, then refused once)'),
 'ver/g09:missed1':('template with named values filled','DUP drift crates/forge-services/src/launch.rs:102; {name} template filling DUP drift crates/forge-app/src/audit.rs:299'),
 'ver/g12:missed2':('capability has no test cases','DUP drift spec/05 (05.62) tests.selected vs docs'),
}
for k,(c,why) in M.items():
    assert c in byc,(k,c)
    disp[k]=('merged',c,'-',why)
C={
 'ver/g03:missed2':'correction: Units::parent is not dead; no DEAD finding on units.rs:138 remains in the ledger (record "parent unit" lists environments.rs:166 as a delegate)',
 'ver/g07:missed4':'correction: the python -Im miss does not occur; no ledger finding states it',
 'ver/g08:missed9':'correction: sha256s delegates to Sha256Hex::parse; the ledger finding at tool_provision.rs:20 only says it repeats sha256()\'s parse+error mapping per entry, which holds',
 'ver/g09:missed7':'correction: misattached inputs/severities of fam/g09 F62/F66/F84/F89/F90; the ledger carries F66/F84/F90 as drift with no input and F89 with its own input; F64 refuted',
}
for k,why in C.items(): disp[k]=('correction applied','-','-',why)
RF={
 'close/c07-err-3#10':'refuted by close/c07-err-3.ver:10 (entry refused at load, load/mod.rs:169-179)',
 'fam/g04:F186':'refuted by the same mechanism as close/c07-err-3.ver:10: an absent data entry named by keep is refused at load (load/mod.rs:169-179, support/tool.rs:312-322), so once.rs:114 never sees Null for a loaded pack',
 'fam/g08:F188':'refuted at assembly: items.rs:239 records the error in Issues before returning a placeholder; the load then fails, so nothing is dropped silently (the loader\'s accumulate-all-issues pattern)',
 'p1/p00#63':'refuted by ver/g06:6 (M5/F5)','fam/g06:F5':'refuted by ver/g06:6','fam/g06:F69':'refuted by ver/g06:13',
 'p1/p10#13':'refuted by ver/g07:62 (F146)','close/c10-inv#4':'refuted by close/c10-inv.ver:4',
 'close/c14-modules#27':'refuted by close/c14-modules.ver:6','close/c08-api#49':'refuted by close/c08-api.ver:7',
 'p1/p12#37':'refuted by ver/g09:183 (F143) and ver/g09:50 (M50)','close/c10-dr#38':'refuted by close/c10-dr.ver:6','close/c10-dr#40':'refuted by close/c10-dr.ver:6',
 'conv/fresh-r0:24':'own verdict refuted','conv/fresh-r1:?':'',
}
RF.pop('conv/fresh-r1:?')
for k,why in RF.items(): disp[k]=('refuted','-','-',why)
for k,v in refuted.items():
    if k not in disp and status.get(k,('',))[0]=='refuted': disp[k]=('refuted','-','-',v)
disp['ver/g05:missed9']=('merged','placeholders of a template','DUP',"crates/forge-services/src/types/config.rs:230 (g05 orphan handed to g02, same claim)")
disp['conv/fresh-r1:1']=('refuted','-','-','own verdict refuted')
json.dump(disp,open('disp.json','w'),indent=0)
with open(B+'final/ledger.jsonl','w') as out:
    for r in sorted(R,key=lambda r:r['concept']): out.write(json.dumps(r,ensure_ascii=False)+'\n')
print('records',len(R),'dispositions',len(disp))
