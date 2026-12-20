import json
L=[json.loads(l) for l in open('ledger.jsonl')]
idx={r['concept']:i for i,r in enumerate(L)}
fresh=[]
def F(code,family,concept,at,others,what,evidence,severity,inp,gap,src):
    f={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,
       "severity":severity,"input":inp,"verdict":"confirmed","gap":gap,"src":[src]}
    return f
def add_to(concept, f, impls=(), diffs=()):
    r=L[idx[concept]]
    have={i['at'] for i in r['implementations']}
    for im in impls:
        if im['at'] not in have: r['implementations'].append(im)
    r['differences']+=list(diffs)
    if r['status']=='single' and len(r['implementations'])>1:
        r['status']='multi-differ' if r['differences'] else 'multi-same'
    if diffs and r['status']=='multi-same': r['status']='multi-differ'
    f['concept']=r['concept']
    r['findings'].append(f); r['sources'].append(f['src'][0])
    fresh.append(f)
def new(rec, f):
    rec.setdefault('sources',[]).append(f['src'][0]); rec['findings']=[f]; f['concept']=rec['concept']
    L.append(rec); fresh.append(f)

# s0-08
add_to("directories of the inherited PATH",
  F("DUP","paths-files","","crates/forge-app/src/activate.rs:158",["crates/forge-core/src/world/env.rs:121"],
    "activate::lines reads PATH by name through Env::get and splits it on ':' itself instead of Env::path_dirs (split_paths over the raw OsStr). Env::get drops a non-UTF-8 value, so the whole inherited PATH is lost.",
    "activate.rs:158 `let path = world.env.get(\"PATH\").unwrap_or(\"\"); dirs.extend(path.split(':')...)`; env.rs:121 `self.get_os(\"PATH\").map(|p| std::env::split_paths(p)...)`",
    "defect","PATH holding one directory whose name is not UTF-8 (e.g. /opt/caf\\xe9/bin:/usr/bin): forge activate prints `export PATH='<env bin>'`, dropping /usr/bin and every other inherited directory; Env::path_dirs keeps them all.",
    "value-flow","final/sweep-r0-0:F8"),
  impls=[{"at":"crates/forge-app/src/activate.rs:158","kind":"copy","same_as":["crates/forge-core/src/world/env.rs:121"]}],
  diffs=[{"input":"PATH with a non-UTF-8 directory","answers":["crates/forge-core/src/world/env.rs:121 path_dirs: every directory","crates/forge-app/src/activate.rs:158: none (Env::get gives None, PATH read as empty)"]}])
# s0-12
add_to("truth of an env atom",
  F("DEAD","conditions-plan","","crates/forge-model/src/eval/atoms.rs:253",["crates/forge-model/src/ports.rs:173","crates/forge-app/src/wiring.rs:349","crates/forge-model/src/eval.rs:212"],
    "EnvSeen::Empty is unreachable: both Machine implementations (ThisMachine, and WithEnvironments which delegates to it) read through Env::get, which turns an empty value into None, so a set-but-empty variable is reported as unset and the 'empty' text of eval.rs:212 is never shown.",
    "atoms.rs:253 `Some(v) if v.is_empty() => EnvSeen::Empty`; ports.rs:174 `self.env.get(var).map(str::to_owned)`; env.rs:97 `.filter(|v| !v.is_empty())`",
    "defect","FOO= (set, empty) and a rule condition `env: {var: FOO}`: the skip reason says FOO is 'unset', never 'empty' (truth is false either way).",
    "value-flow","final/sweep-r0-0:F12"))
# s0-19
add_to("environment snapshot",
  F("DOC","paths-files","","crates/forge-core/src/world/env.rs:3",["crates/forge-core/src/world/debug.rs:10","crates/forge-app/src/activate.rs:158"],
    "env.rs's module doc says every variable Forge reacts to has a typed accessor there; FORGE_DEBUG is read by name in world/debug.rs (absolute_path(\"FORGE_DEBUG\")) and PATH by name in activate.rs.",
    "env.rs:3 `Every variable Forge reacts to has a typed accessor here`; debug.rs:10 `env.absolute_path(\"FORGE_DEBUG\")`",
    "smell","","value-flow","final/sweep-r0-0:F19"))
# s0-25
add_to("place of a server on disk",
  F("DUP","servers","","crates/forge-services/src/server.rs:77",["crates/forge-services/src/serve.rs:84","crates/forge-app/src/servers.rs:117","crates/forge-app/src/types.rs:17","crates/forge-app/src/pack/judge.rs:90","crates/forge-app/src/report/sources/machine.rs:192","crates/forge-app/src/hook/runtime/types.rs:44","crates/forge-services/src/types/running.rs:29"],
    "Place::of takes the Home and the TMPDIR fallback as two arguments; all seven callers pass world.home and world.env.tmpdir() themselves, so where a too-long socket goes is re-supplied at each call instead of read once from the World.",
    "every caller: `Place::of(&world.home, root, &ServerName::Types, &world.env.tmpdir())`",
    "smell","","value-flow","final/sweep-r0-0:F25"))
# s1-36
new({"concept":"poisoned lock policy","definition":"what Forge does with a Mutex poisoned by a panic in another thread","family":"state-cache",
     "implementations":[{"at":"crates/forge-core/src/glob.rs:80","kind":"local"},{"at":"crates/forge-services/src/rpc.rs:127","kind":"local"},
       {"at":"crates/forge-check/src/tools.rs:75","kind":"local"},{"at":"crates/forge-model/src/files.rs:187","kind":"local"},
       {"at":"crates/forge-services/src/types/service/connections.rs:92","kind":"local"},{"at":"crates/forge-core/src/world/proc.rs:262","kind":"local"},
       {"at":"crates/forge-app/src/hook/mod.rs:148","kind":"local"}],
     "owner_now":None,"owner_should":"forge_core (one lock helper with one poison policy)","status":"no-owner",
     "differences":[{"input":"a Mutex poisoned by a panicking thread","answers":["18 sites (model files/facts, check tools/exec, app planning/pipeline/audit, tools provision, services running): PoisonError::into_inner, data used as is","glob.rs:80, connections.rs:92, proc.rs:262, child.rs, pack/test.rs, terminal.rs: lock().ok() / if let Ok, treated as absent or skipped","rpc.rs:127: the waiter of a server answer is not removed, the answer is dropped and the caller waits until its timeout"]}],
     "enforce":"one lock accessor in forge-core decides the poison policy; clippy disallowed-methods on Mutex::lock outside it",
     "sources":[]},
  F("ERR","state-cache","","crates/forge-core/src/glob.rs:80",["crates/forge-services/src/rpc.rs:127","crates/forge-tools/src/versions.rs:93","crates/forge-services/src/types/service/connections.rs:92","crates/forge-check/src/tools.rs:74","crates/forge-model/src/files.rs:187"],
    "A poisoned Mutex is recovered with PoisonError::into_inner at 18 product sites and treated as absent with .ok()/if let Ok at others; nothing owns the choice. In rpc.rs the answer of a server request is dropped when the waiting map is poisoned.",
    "rpc.rs:127 `if let Some(tx) = waiting.lock().ok().and_then(|mut w| w.remove(&id))`; tools.rs:75 `.lock().unwrap_or_else(PoisonError::into_inner)`; glob.rs:80 `compiled.lock().ok().and_then(...)`",
    "smell","","G12","final/sweep-r0-1:F36"))
# s2-23
add_to("lock file opened for a lock",
  F("DUP","state-cache","","crates/forge-app/src/hook/store.rs:182",["crates/forge-services/src/lock.rs:19","crates/forge-tools/src/provision.rs:472","crates/forge-launcher/src/download.rs:76"],
    "Taking the exclusive lock (not only opening its file) is written four times with two waiting policies: the services StartLock polls try_lock until a deadline and gives up with ServiceError::Locked; the session store, the tool cache install and the Forge download call the blocking File::lock with no bound.",
    "store.rs:189 `file.lock().map_err(...)`; lock.rs:31 `Err(TryLockError::WouldBlock) if Instant::now() >= until => return Err(ServiceError::Locked(..))`; provision.rs:472 `lock.lock()`",
    "drift","","G1","final/sweep-r0-2:F23"),
  diffs=[{"input":"another process holds the lock and never releases it","answers":["crates/forge-services/src/lock.rs:19: gives up at its deadline (ServiceError::Locked)","crates/forge-app/src/hook/store.rs:182, crates/forge-tools/src/provision.rs:472, crates/forge-launcher/src/download.rs:76: wait without limit"]}])
# s2-31
new({"concept":"sample-project directories that are no units","definition":"directory names under which a manifest is not a unit (an ecosystem's workspaces skip list)","family":"pack-data",
     "implementations":[{"at":"packs/python/ecosystem.yaml:99","kind":"copy","same_as":["packs/typescript/ecosystem.yaml:56"]},{"at":"packs/typescript/ecosystem.yaml:56","kind":"copy","same_as":["packs/python/ecosystem.yaml:99"]},{"at":"crates/forge-model/src/units.rs:218","kind":"delegate"}],
     "owner_now":None,"owner_should":"one code-pack role of test-data directories that each ecosystem's skip names","status":"multi-differ",
     "differences":[{"input":"a manifest under __fixtures__/demo/","answers":["packs/python/ecosystem.yaml:99: a unit (pyproject.toml there is a project)","packs/typescript/ecosystem.yaml:56: skipped (package.json there is no unit)"]}],
     "enforce":"the shared test-data names live once (a role in packs/code) and ecosystems add only their own (node_modules)","sources":[]},
  F("DUP","pack-data","","packs/python/ecosystem.yaml:99",["packs/typescript/ecosystem.yaml:56","crates/forge-model/src/units.rs:218"],
    "The test-data directory names that hold no units (test, tests, testdata, fixtures) are written in each ecosystem's workspaces skip list; units.rs applies each ecosystem's own list, and the lists already differ (__fixtures__ only for npm).",
    "python: `skip: [test, tests, testdata, fixtures]`; typescript: `skip: [node_modules, test, tests, testdata, fixtures, __fixtures__]`; units.rs:218 `eco.workspace_skip.iter().any(|s| s == seg)`",
    "drift","","G1","final/sweep-r0-2:F31"))
# s2-32
new({"concept":"project facts of a pack case's files","definition":"a test case's files written to a scratch directory and the ProjectFacts gathered over them with a default config","family":"test-harness",
     "implementations":[{"at":"crates/forge-app/src/pack/policy.rs:131","kind":"copy","same_as":["crates/forge-app/src/pack/catalogue.rs:23"]},{"at":"crates/forge-app/src/pack/catalogue.rs:23","kind":"copy","same_as":["crates/forge-app/src/pack/policy.rs:131"]}],
     "owner_now":None,"owner_should":"forge_app::pack (one case-project helper)","status":"multi-differ",
     "differences":[{"input":"a case file that is a script","answers":["crates/forge-app/src/pack/policy.rs:111 write_case: mode 0755","crates/forge-app/src/pack/catalogue.rs:23: default mode"]}],
     "enforce":"one pack-test helper writes a case and gathers its facts","sources":[]},
  F("DUP","test-harness","","crates/forge-app/src/pack/policy.rs:131",["crates/forge-app/src/pack/catalogue.rs:23"],
    "Writing a case's files and gathering ProjectFacts over them (RepoFiles over a WorkTree, ProjectConfig::default) is written in policy cases and in catalogue cases; the policy copy makes every file executable (04.126), the catalogue copy does not.",
    "policy.rs: `write_case(dir, &files)?; RepoFiles::new(paths, Box::new(WorkTree::new(dir))); ProjectFacts::gather(self.catalog, &ProjectConfig::default(), ...)`; catalogue.rs:23 the same three steps with write_files",
    "smell","","G1","final/sweep-r0-2:F32"))
with open('ledger.jsonl','w') as o:
    for r in L: o.write(json.dumps(r,ensure_ascii=False)+'\n')
with open('fresh-r0.jsonl','w') as o:
    for f in fresh: o.write(json.dumps(f,ensure_ascii=False)+'\n')
print(len(L), len(fresh))
