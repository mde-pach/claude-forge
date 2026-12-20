import json,re,collections
exec(open('multi.py').read())
sel=json.load(open('sel.json')); extra=json.load(open('extra.json'))
rows=sel+extra
allf=json.load(open('allfinds.json'))
fams={'test-harness','tests','test'}
def ours(f): return 'crates/forge-tests/' in f or re.match(r'crates/[^/]+/tests/',f) or 'failure.rs:3' in f or 'python/mod.rs:2' in f
fs=[f for f in allf if f.get('family') in fams]+[f for f in allf if f.get('family') not in fams and ours(f.get('at',''))]
def loc(s):
    m_=re.match(r'([^\s:]+)(?::(\d+))?',s or '')
    return (m_.group(1), int(m_.group(2)) if m_.group(2) else None) if m_ else (s,None)
F=[]
def add(code,at,others,what,evidence,severity,input_):
    F.append(dict(code=code,at=at,others=list(others or []),what=what,evidence=evidence or "",severity=severity or "smell",input=input_ or ""))
for f in fs:
    add(f['code'],f.get('at'),f.get('others'),f.get('what'),f.get('evidence'),f.get('severity'),f.get('input'))
T="crates/forge-tests/tests/forge/"
NEW=[
 ("DUP","crates/forge-guard/tests/guard.rs:251",[T+"s04_rules/policies/guards.rs:42",T+"s04_rules/policies/permissions.rs:77"],"Tests s04_96..s04_115 exist under the same function names in two test binaries (forge-guard's library tests and the behaviour suite): a nextest name filter runs both, and the library copies judge Guard::decide instead of the binary.","fn s04_99_the_guard_follows_what_runs in guard.rs:251 and guards.rs:42 (same for 04.100-04.115, 04.96)","drift","cargo t -E 'test(/s04_99_/)' runs two tests in two binaries; deleting guards.rs:42 leaves the spec item covered only below the binary"),
 ("DUP","crates/forge-tests/src/fixtures.rs:467",["crates/forge-tests/src/session.rs:455"],"Two parsers of the Forge hook wrapper: a command without 'exec ' before 'claude-forge hook' is read by forge_hook_of (Session::dispatch runs it) but dropped by hook_event_of (forge_entries never lists it), so dispatch and the entry table disagree on which entries are Forge's.","command.rfind(\"exec claude-forge hook \") vs command.rfind(\"claude-forge hook \")","defect","settings entry \"sh -c 'claude-forge hook pre-tool'\": Session::dispatch runs it, forge_entries omits it"),
 ("DUP","crates/forge-tests/src/state.rs:16",["crates/forge-core/src/world/home.rs:33"],"The harness repo id hashes display() (lossy for non-UTF-8 paths) where the product hashes the encoded OS bytes; a sandbox under a non-UTF-8 directory gets another repo id than Forge, so every state-path oracle points elsewhere.","sha256_hex(physical.display().to_string()) vs Sha256::digest(path.as_os_str().as_encoded_bytes())","defect","sandbox root containing byte 0xFF: harness repo id differs from Forge's"),
 ("ERR","crates/forge-tests/tests/forge/s08_runs/steps.rs:572",[T+"s08_runs/steps.rs:594",T+"s06_tools/servers.rs:233"],"A pid file that is empty parses to 0 (unwrap_or_default); Pid::from_raw(0) is None so process_alive is false and the 'process stopped' wait passes vacuously.","pid.trim().parse().unwrap_or_default()","defect","action fails before writing $$: s08_38_b, s08_68, s06_126_d pass without checking anything"),
 ("KNOB","crates/forge-packs/src/source.rs:114",["crates/forge-guard/src/guard.rs:150","crates/forge-guard/src/guard.rs:155","crates/forge-guard/src/model.rs:34","crates/forge-core/src/ini.rs:91"],"Public product items whose only callers are the library test targets that INV8 forbids: FileTree::project_from_files, Guard::models, Guard::parse, CommandModels::new, Ini::get. They exist only for tests.","grep callers: crates/forge-cli/tests/refusals.rs, crates/forge-guard/tests/guard.rs, crates/forge-model/tests/conditions.rs, crates/forge-core/tests/core.rs","smell",""),
 ("DUP","crates/forge-tests/src/session.rs:421",["crates/forge-tests/src/session.rs:392",T+"s09_session/start.rs:211",T+"s06_tools/provisioning.rs:459"],"Four ways to run a command 'as the agent's Bash': only agent_bash sources CLAUDE_ENV_FILE and sets CLAUDE_PROJECT_DIR; bash_through, in_shell and s06_102_d's inline copy each leave part out.","bash_through: program(\"/bin/sh\").args([\"-c\", command]).from_agent()","drift","SessionStart exports PATH with a launcher dir: agent_bash finds the tool, bash_through does not"),
]
for n in NEW: add(*n)
# rule tags of rows not covered by a finding at the same place
def covered(code,file,line):
    for f in F:
        p,l=loc(f['at'])
        if f['code']==code and p==file and (l is None or line is None or abs(l-line)<=12): return True
        if f['code']==code and any(loc(o)[0]==file and (loc(o)[1] is None or line is None or abs(loc(o)[1]-line)<=3) for o in f['others']): return True
    return False
for r in rows:
    for c in (r.get('rules') or []):
        if not r.get('file'): continue
        if not covered(c,r['file'],r.get('line')):
            add(c,f"{r['file']}:{r.get('line')}",r.get('same_as'),f"{r['concept']}: {r.get('note','')}".strip(': '),"reader tag on "+(r.get('label') or r['concept']),"smell","")
# dedupe: same code + same file + line within 3
out=[]
rank={'defect':0,'drift':1,'smell':2}
for f in F:
    p,l=loc(f['at'])
    dup_=None
    for g in out:
        q,k=loc(g['at'])
        if g['code']==f['code'] and p==q and ((l is None and k is None) or (l is not None and k is not None and abs(l-k)<=3)):
            dup_=g;break
    if dup_:
        dup_['others']=sorted(set(dup_['others'])|set(f['others'])-{dup_['at']})
        if f['what'] and f['what'] not in dup_['what'] and len(dup_['what'])<1500: dup_['what']+=" | "+f['what']
        if not dup_['input'] and f['input']: dup_['input']=f['input']
        if not dup_['evidence'] and f['evidence']: dup_['evidence']=f['evidence']
        if rank.get(f['severity'],3)<rank.get(dup_['severity'],3): dup_['severity']=f['severity']
    else: out.append(dict(f))
print(len(F),len(out),collections.Counter(f['code'] for f in out),collections.Counter(f['severity'] for f in out))
# concepts
inmulti=set()
for c in M:
    for i in c['implementations']:
        for mm in re.finditer(r'(crates/[^\s:,]+):(\d+)',i): inmulti.add((mm.group(1),int(mm.group(2))))
singles=collections.OrderedDict()
def spec_of(r):
    m_=re.match(r's(\d\d)_(\d+)',r.get('label') or '')
    if m_: return f"test of spec {m_.group(1)}.{int(m_.group(2))}"
    m_=re.match(r'(\d\d)\.(\d+)',r['concept'])
    if m_ and r['kind']=='test': return f"test of spec {m_.group(1)}.{int(m_.group(2))}"
    return None
for r in rows:
    if (r.get('file'),r.get('line')) in inmulti: continue
    key=spec_of(r) or r['concept'].lower()
    singles.setdefault(key,[]).append(f"{r.get('file')}:{r.get('line')} {r.get('label') or ''} ({r.get('kind')})")
concepts=[{"concept":c['concept'],"implementations":c['implementations'],"multi":True} for c in M]
concepts+=[{"concept":k,"implementations":v,"multi":False} for k,v in singles.items()]
res=dict(group="g10-tests",families=["test-harness","tests"],rows_read=len(rows),rows_in_family=len(sel),rows_from_other_families_used=len(extra),
  concepts_total=len(concepts),concepts=concepts,multi=M,findings=out)
json.dump(res,open('../fam/g10-tests.json','w'),indent=1)
ret=dict(group="g10-tests",rows_read=len(rows),concepts_total=len(concepts),multi=M,rule_findings=len(out),
  defects=[f"{f['code']} {f['at']}: {f['what'][:300]} [input: {f['input'][:200]}]" for f in out if f['severity']=='defect'])
json.dump(ret,open('ret.json','w'),indent=1)
# md
L=["# g10-tests: test-harness and tests","",f"Rows read: {len(rows)} ({len(sel)} in the families, {len(extra)} test-file rows filed under other families). Concepts: {len(concepts)} ({len(M)} with more than one implementation or no owner). Findings after merge: {len(out)}.","",
   "## Concepts with more than one implementation","","| Concept | Owner now | Owner should | Implementations | Differences (input -> answers) | Only door |","|---|---|---|---|---|---|"]
esc=lambda s:str(s).replace('|','\\|').replace('\n',' ')
for c in M:
    L.append(f"| {esc(c['concept'])} | {esc(c['owner_now'])} | {esc(c['owner_should'])} | {'<br>'.join(esc(i) for i in c['implementations'])} | {'<br>'.join(esc(d) for d in c['differences'])} | {esc(c['enforce'])} |")
L+=["","## Findings by code",""]
for code in sorted(collections.Counter(f['code'] for f in out)):
    L+=[f"### {code}","","| Severity | At | Others | What | Input |","|---|---|---|---|---|"]
    for f in sorted([f for f in out if f['code']==code],key=lambda f:(rank.get(f['severity'],3),f['at'])):
        L.append(f"| {f['severity']} | {esc(f['at'])} | {esc(', '.join(f['others'][:6]))} | {esc(f['what'][:600])} | {esc(f['input'][:300])} |")
    L.append("")
open('../fam/g10-tests.md','w').write("\n".join(L))
