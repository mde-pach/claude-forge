import json,sys,re
sys.path.insert(0,'.')
from load import load,FAM,loc
from multi import M
rows,finds=load()
G={'paths-files','state-cache','git-change-turn'}
def ingroup(r):
    if r.get('family') in G: return True
    if r.get('family')=='spec' and any(g in str(r.get('topic','')) for g in G): return True
    return False
sel=[r for r in rows if ingroup(r)]
selloc={loc(r) for r in sel}
# cross-family rows whose same_as points into selected rows, or whose concept is an alias of a multi concept
alias={}
for c in M:
    for a in c['aliases']+[c['concept']]: alias[a.lower()]=c['concept']
ext=[r for r in rows if not ingroup(r) and (
      (r.get('same_as') and any(str(r['same_as']).split(':')[0] in s for s in selloc)) or
      str(r.get('concept','')).lower() in alias)]
used=sel+ext
# concepts: cluster by concept name, mapped through aliases
concepts={}
for r in used:
    n=str(r.get('concept') or r.get('summary') or '').strip()
    key=alias.get(n.lower(), n)
    c=concepts.setdefault(key,{'concept':key,'rows':[], 'kinds':set(),'families':set()})
    c['rows'].append(f"{r['_src']}:{r['_i']} {loc(r)} [{r.get('kind','')}]")
    c['kinds'].add(r.get('kind','')); c['families'].add(r.get('family',''))
multinames={c['concept'] for c in M}
conc=[]
for k,c in sorted(concepts.items()):
    conc.append({'concept':k,'multi':k in multinames,'kinds':sorted(x for x in c['kinds'] if x),
                 'families':sorted(c['families']),'rows':c['rows']})
for c in M:
    if c['concept'] not in concepts:
        conc.append({'concept':c['concept'],'multi':True,'kinds':[],'families':[],'rows':[]})
# findings
XREL=set("d28.findings.jsonl:33 d28.findings.jsonl:36 d28.findings.jsonl:45 d28.findings.jsonl:104 h17.findings.jsonl:14 h17.findings.jsonl:31 h17.findings.jsonl:33 p00.findings.jsonl:26 p00.findings.jsonl:34 p02.findings.jsonl:52 p05.findings.jsonl:60 p06.findings.jsonl:14 p07.findings.jsonl:9 p07.findings.jsonl:11 p07.findings.jsonl:12 p07.findings.jsonl:17 p07.findings.jsonl:18 p07.findings.jsonl:31 p08.findings.jsonl:31 p10.findings.jsonl:33 p11.findings.jsonl:4 p11.findings.jsonl:8 p14.findings.jsonl:46 p15.findings.jsonl:23 p16.findings.jsonl:22 p16.findings.jsonl:46 p16.findings.jsonl:71 p16.findings.jsonl:112 p16.findings.jsonl:113 p16.findings.jsonl:114 p16.findings.jsonl:115 s27.findings.jsonl:24 s27.findings.jsonl:45 s27.findings.jsonl:47 s27.findings.jsonl:48 t18.findings.jsonl:41 t20.findings.jsonl:4 t20.findings.jsonl:16 t20.findings.jsonl:18 t20.findings.jsonl:45 t21.findings.jsonl:9 t21.findings.jsonl:10".split())
gf=[f for f in finds if f.get('family') in G or (f.get('family')=='spec' and any(g in str(f.get('topic','')) for g in G)) or f"{f['_src']}:{f['_i']}" in XREL]
merged={}
for f in gf:
    at=f.get('at') or f"{f.get('file')}:{f.get('line')}"
    k=(f.get('code'),at,f.get('concept') if at.startswith(('ARCHITECTURE','spec')) else '')
    e=merged.get(k)
    ev=f.get('evidence') or ''
    if isinstance(ev,(list,dict)): ev=json.dumps(ev)
    oth=f.get('same_as') or f.get('others') or ''
    if isinstance(oth,list): oth=oth
    elif oth: oth=[str(oth)]
    else: oth=[]
    if e is None:
        merged[k]={'code':f.get('code'),'at':at,'others':list(oth),'what':f.get('what') or f.get('summary',''),'evidence':ev,
                   'severity':f.get('severity',''),'input':f.get('input',''),'concept':f.get('concept',''),
                   'sources':[f"{f['_src']}:{f['_i']}"]}
    else:
        for o in oth:
            if o not in e['others']: e['others'].append(o)
        w=f.get('what') or f.get('summary')
        if w and w not in e['what']: e['what']+=' | '+w
        if ev and ev not in e['evidence']: e['evidence']+=' | '+ev
        sev=['smell','drift','defect']
        rk=lambda x: sev.index(x) if x in sev else 0
        if rk(f.get('severity')) > rk(e['severity']): e['severity']=f['severity']
        if f.get('input') and not e['input']: e['input']=f['input']
        e['sources'].append(f"{f['_src']}:{f['_i']}")
FL=sorted(merged.values(), key=lambda x:(x['code'] or '',x['at']))
multi=[{k:v for k,v in c.items() if k!='aliases'} for c in M]
out={'group':'g01-paths-state','rows_read':len(used),'rows_in_group':len(sel),'rows_cross_family':len(ext),
     'concepts_total':len(conc),'concepts':conc,'multi':multi,'findings':FL}
json.dump(out,open('../fam/g01-paths-state.json','w'),indent=1,ensure_ascii=False)
from collections import Counter
cc=Counter(f['code'] for f in FL)
md=['# g01-paths-state: paths-files, state-cache, git-change-turn','',
 f"Rows read: {len(used)} ({len(sel)} in the group incl. spec rows, {len(ext)} from other families by same_as or concept). Concepts: {len(conc)}; with more than one implementation or no owner: {len(M)}. Rule findings after dedupe by (code, place): {len(FL)} ({', '.join(f'{k} {v}' for k,v in cc.most_common())}).",'',
 '## Concepts with more than one implementation','','| # | Concept | Owner now | Owner should | Implementations | Differences (input -> answers) | Enforce |','|---|---|---|---|---|---|---|']
esc=lambda s:str(s).replace('|','\\|').replace('\n',' ')
for i,c in enumerate(M,1):
    md.append(f"| {i} | {esc(c['concept'])} | {esc(c['owner_now'])} | {esc(c['owner_should'])} | {'<br>'.join(esc(x) for x in c['implementations'])} | {'<br>'.join(esc(x) for x in c['differences'])} | {esc(c['enforce'])} |")
md+=['','## Findings by code','']
for code,_ in sorted(cc.items()):
    md+=[f'### {code} ({cc[code]})','','| At | Severity | What | Others | Input |','|---|---|---|---|---|']
    for f in FL:
        if f['code']==code:
            md.append(f"| {esc(f['at'])} | {f['severity']} | {esc(f['what'])} | {esc(', '.join(map(str,f['others'])))} | {esc(f['input'])} |")
    md.append('')
open('../fam/g01-paths-state.md','w').write('\n'.join(md))
print(len(sel),len(ext),len(used),len(conc),len(M),len(FL),cc)
print(sum(1 for f in FL if f['severity']=='defect'))

# merge-level additions and severity raises from the code read (input given)
EXTRA=[
 ('DUP','crates/forge-app/src/exec.rs:51','forge exec takes the cwd relative to the git toplevel by strip_prefix with no physical form: a cwd reached through a symlink falls to "" (root unit).','cwd /tmp/r/pkg on macOS, toplevel /private/tmp/r','unit "" instead of "pkg"; capability reach_dir gives "pkg"'),
 ('DUP','crates/forge-tools/src/launch.rs:136','identities matches a kept_by glob with Dialect::FILES (hidden names skipped) and has its own wildcard test without "{".','kept_by "{environment.packages}/.*.pth" or "cfg/*.{yml,yaml}"','no identity ever changes, the launch is kept stale; serve.rs/environments.rs match hidden names'),
 ('DUP','crates/forge-tools/src/served.rs:153','At-or-under is decided in 15 places with three answers for dir "" and two for path == dir; no owner in forge-core relpath.','dir "pkg", path "pkg"','place/cache/discard/launch/exec -> under; served/propose/steps/units/facts/parts/keys -> not under; Units::of_path("pkg") = root unit while Launches::unit_of("pkg") = "pkg"'),
 ('DUP','crates/forge-check/src/catalogue.rs:67','dir_of copy (also model files.rs:231 dirname, desired/tools.rs:109) differs from relpath::dir_of on a trailing slash.','"a/b/"','relpath::dir_of -> "a"; the copies -> "a/b"'),
 ('DUP','crates/forge-model/src/files.rs:220','join copies differ from relpath::join on "", "./" and absolute parts.','("", "./uv.lock"); ("pkg", ""); ("pkg", "/abs")','relpath -> "uv.lock", "pkg", "pkg/abs"; model join -> "./uv.lock", "pkg", "pkg//abs"; UnitData::repo_path -> "./uv.lock", "pkg/", "/abs"'),
 ('DUP','crates/forge-check/src/functions/mod.rs:109','Moments::base answers None for an unchanged file and does not trim a leading "/" (base_copy does); Coverage::text_at_base and Call::before answer the current text.','engine function asks base("a.py") for an unchanged a.py','functions -> None (reads as created); Coverage/Call -> its text'),
 ('DUP','crates/forge-app/src/hook/snapshot.rs:19','left_out keeps .forge/ and nested .claude/ that is_forges_own excludes from every change (03.52/08.5/09.57).','uncommitted .forge/rules/x.yaml','copied into the turn base and the tree hash; never part of a change'),
 ('DUP','crates/forge-packs/build.rs:71','build.rs walk skips symlinked files that source::read_dir follows.','packs/python/rules/x.yaml as a symlink','left out of the binary, read from .forge/'),
 ('DUP','crates/forge-launcher/src/pin.rs:89','read_pin requires forge as the first key; forge-apply reads any key order.','forge.lock with claude_code_min before forge','launcher: NoPin; apply: pinned'),
 ('DUP','crates/forge-app/src/hook/runtime/effects.rs:25','Four append-lines implementations with different modes, directory handling and write atomicity.','verdicts log on a fresh state root','created 0644 (umask) while the capability log is 0600; batch lines interleave across hooks'),
 ('DUP','crates/forge-capabilities/src/store.rs:117','Private modes redeclared; parents of the selector directory made with the umask.','fresh state root, consent stored first','<state>/user 0755, only the leaf 0700'),
 ('DUP','crates/forge-ecosystems/src/docker/socket.rs:44','Home directory read from the HOME variable instead of Env::home_dir (absolute only).','HOME=relative/dir','docker config under relative/dir/.docker; home_dir -> None'),
 ('DUP','crates/forge-tools/src/ops.rs:153','Copies::text replaces on UTF-8 text; fs::copy_replacing on bytes.','a non-UTF-8 config file','not neutralised by Copies::text'),
]
have={(f['code'],f['at']) for f in FL}
for code,at,what,inp,ans in EXTRA:
    if (code,at) in have:
        for f in FL:
            if (f['code'],f['at'])==(code,at):
                f['severity']='defect'; f['input']=f['input'] or inp
                if ans not in f['evidence']: f['evidence']=(f['evidence']+' | ' if f['evidence'] else '')+'merge: '+ans
    else:
        FL.append({'code':code,'at':at,'others':[],'what':what,'evidence':'merge (code read): '+ans,'severity':'defect','input':inp,'concept':'','sources':['g01-merge']})
RAISE={'crates/forge-app/src/hook/decide/events.rs:169':'Edit file_path "~/notes.md"','crates/forge-check/src/exec/shell.rs:134':'shell action printing "$PWD/src/a.py:3: bad"',
 'crates/forge-core/src/glob.rs:168':'environment default_dir "{.venv,venv}"','crates/forge-ecosystems/src/python/modules.rs:61':'file:///a%FFb','crates/forge-guard/src/line/mod.rs:224':'cd "$HOME/$P"',
 'crates/forge-model/src/inputs.rs:23':'catalogue/fact when glob matching a new file','crates/forge-tools/src/read/mod.rs:240':'repository under /tmp on macOS, tool prints /private/tmp/r/a.py',
 'crates/forge-app/src/apply/ask.rs:40':'non-executable claude earlier on PATH','crates/forge-packs/src/model/files.rs:98':'matching ["*.py","!test_*.py"]',
 'crates/forge-check/src/exec/action/tool.rs:95':'rule a/b in unit c vs rule a in unit b/c','crates/forge-apply/src/desired/norms.rs:21':'pack github child actions vs pack github-actions',
 'crates/forge-app/src/hook/scope.rs:107':'forge.yaml only in /r/sub, cwd /r/sub','crates/forge-app/src/project.rs:55':'forge.yaml only in /r/sub, cwd /r/sub',
 'crates/forge-tools/src/launch.rs:126':'executable replaced within one second, same size','crates/forge-app/src/activate.rs:51':'activation holds a directory (bin)'}
for f in FL:
    if f['at'] in RAISE:
        f['severity']='defect'; f['input']=f['input'] or RAISE[f['at']]
FL.sort(key=lambda x:(x['code'] or '',x['at']))
out['findings']=FL
json.dump(out,open('../fam/g01-paths-state.json','w'),indent=1,ensure_ascii=False)
cc=Counter(f['code'] for f in FL)
md=md[:md.index('## Findings by code')]
md[2]=f"Rows read: {len(used)} ({len(sel)} in the group incl. spec rows, {len(ext)} from other families by same_as or concept). Concepts: {len(conc)}; with more than one implementation or no owner: {len(M)}. Rule findings after dedupe by (code, place): {len(FL)} ({', '.join(f'{k} {v}' for k,v in cc.most_common())})."
md+=['## Findings by code','']
for code in sorted(cc):
    md+=[f'### {code} ({cc[code]})','','| At | Severity | What | Others | Input |','|---|---|---|---|---|']
    for f in FL:
        if f['code']==code:
            md.append(f"| {esc(f['at'])} | {f['severity']} | {esc(f['what'])} | {esc(', '.join(map(str,f['others'])))} | {esc(f['input'])} |")
    md.append('')
open('../fam/g01-paths-state.md','w').write('\n'.join(md))
print('final',len(FL),sum(1 for f in FL if f['severity']=='defect'))
