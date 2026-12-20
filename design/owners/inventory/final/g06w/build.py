import json,glob,collections,re,os
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
os.chdir(INV)
exec(open('final/g06w/collect.py').read().split("out={'rows'")[0])
raw=json.load(open('final/g06w/raw.json'))
codesmap=json.load(open('close/codes-map.json'))
VOCAB=set('DUP DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())|{f'INV{i}' for i in range(1,9)}|{f'DR{i}' for i in range(1,17)}
KINDS=['owner','delegate','copy','local','glue','dead','test']
# ---- global index of row starts (for same_as resolution)
rowstart=set()
for f in glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl'):
    if 'findings' in f: continue
    for i,r in jl(f):
        if r.get('file') and r.get('line'): rowstart.add(f"{norm(r['file'])}:{r['line']}")
_src={}
def srclines(p):
    if p not in _src:
        try: _src[p]=open(os.path.join(REPO,p)).read().split('\n')
        except Exception: _src[p]=None
    return _src[p]
HDR=re.compile(r'^\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+|const\s+(?=fn)|unsafe\s+)*(fn|struct|enum|const|static|type|trait|impl|mod|macro_rules!)\b\s*([A-Za-z_0-9!<>]*)')
def enclosing(p,ln):
    L=srclines(p)
    if not L or ln<1 or ln>len(L): return None
    stack=[]; depth=0
    for i,line in enumerate(L[:ln],1):
        s=re.sub(r'"(\\.|[^"\\])*"','""',line); s=re.sub(r"'(\\.|[^'\\])'","''",s); s=s.split('//')[0]
        m=HDR.match(line)
        if m: stack.append((m.group(1),i,depth,m.group(2)))
        if i==ln: break
        depth+=s.count('{')-s.count('}')
        while stack and depth<=stack[-1][2] and i>stack[-1][1] and ('}' in s or ';' in s):
            stack.pop()
    # innermost header whose depth < current depth or header at ln
    return stack[-1] if stack else None
def resolve(at):
    """normalise path:line; lines in no function resolve to the item they name"""
    if not at: return at,None
    at=norm(at.strip())
    m=re.match(r'^([^\s:]+):(\d+)',at)
    if not m: return at,None
    p,ln=m.group(1),int(m.group(2))
    if not p.startswith(('crates/','packs/','spec/','docs/','tests/','scripts/','design/','.github/','schemas/','fixtures/','npm/','python/','install.sh','Cargo','clippy','ARCHITECTURE','README')):
        # short path like 'check.rs:118' : leave
        return f"{p}:{ln}",None
    key=f"{p}:{ln}"
    if key in rowstart or not p.endswith('.rs'): return key,None
    e=enclosing(p,ln)
    if e is None: return key,None
    kind,hl,_,name=e
    if kind=='fn' or kind=='impl' or kind=='mod': return key,None
    if hl!=ln: return f"{p}:{hl}",f"{key} resolved to {kind} {name} at {p}:{hl}"
    return key,None
def kind_of(s):
    m=re.search(r'\((\w+)',s)
    if m and m.group(1).lower() in KINDS: return m.group(1).lower()
    for k in KINDS:
        if re.search(r'\b'+k+r'\b',s.lower()): return k
    return None
def parse_impl(s):
    if not isinstance(s,str): s=json.dumps(s)
    m=re.match(r'^\s*([\w./\-]+\.[a-z]+):(\d+)',s)
    if not m: return None
    return f"{m.group(1)}:{m.group(2)}", kind_of(s[m.end():])
# ---- refuted / adjusted
DROP_SRC={'fam/g06:F5','fam/g06:F58','fam/g06:F69','fam/g06:F105','fam/g06:F101','fam/g06:F78'}
DROP_DIFF_M={'fam/g06:M5','fam/g06:M12','fam/g06:M41','fam/g06:M58','fam/g06:M59','fam/g06:M61','fam/g06:M65','fam/g06:M71','fam/g06:M73','fam/g06:M25'}
DROP_IMPL={('exit code of a run status','crates/forge-app/src/hook/turn.rs:302'),('summary of what a process printed','crates/forge-check/src/exec/action/check.rs:15'),('name a capability is used by','crates/forge-app/src/apply/tour.rs:147')}
famF=json.load(open('fam/g06-output.json'))['findings']
DROP_KEY={(famF[int(s.split('F')[1])]['code'],norm(famF[int(s.split('F')[1])]['at'])) for s in DROP_SRC}
def fcode(c):
    c=(c or '').strip().upper()
    c=codesmap.get(c,c)
    return c
def mkfind(code,family,concept,at,others,what,evidence,severity,inp,gap,src):
    code=fcode(code)
    a,_=resolve(at) if at else (at,None)
    return {"code":code,"family":family,"concept":concept,"at":a,"others":[resolve(o)[0] for o in (others or []) if o],
            "what":what,"evidence":evidence,"severity":(severity or 'smell').lower(),"input":inp or "","verdict":"confirmed","gap":gap or "G2","_src":[src]}
# manual placement of fam/g06 findings without concept
FAMF_PLACE={107:'heading and list as text',108:'summary of what a process printed',109:'progress states',110:'tour step of a setup',
 111:'text given after an edit adds a catalogue entry',113:"a rule's findings in the full report",114:'report as text',115:'exit of an error',
 116:'pretty JSON text',118:'run result as the session reads it',119:'why a rule was not enforced',120:'status line segment',121:'Stop gave-up note text',
 122:'report entries about an item',123:'report entries about an item',124:'report as JSON',125:'report as text',126:'catalogue entry line',127:'capabilities section',
 128:'enforcement line',129:'items not applicable here and why',130:'report as text',131:'setup waiting for packages',132:'text of a skipped rule run',
 133:'candidate for an action past its timeout',134:'list shortened with a count of the rest',136:'template with named values filled',137:'duration in words',
 138:"note of base: branch jobs compared with the run's base",140:'docs-mentions message',141:'launcher name as findings name it',142:'how notes name the type service',
 143:'text of a unit',145:'text cut to a character cap'}
HANDOFF={112:'g04 forge check command',117:'g01 notes file of a level',135:'g02 text of a JSON value',139:'g01 line appended to a log file'}
# ver/g06 missed strings
VMISSED={0:('name of a run status in the check report','DEAD','smell','crates/forge-check/src/policy.rs:160',[]),
 1:('notes without repeats','DUP','drift','crates/forge-app/src/hook/notes.rs:32',['crates/forge-core/src/output.rs:313','crates/forge-core/src/output.rs:337']),
 2:('text of a skipped rule run','DUP','drift','crates/forge-check/src/run/base.rs:69',['crates/forge-check/src/run/judge.rs:237']),
 3:('summary of what a process printed','DRIFT','drift','crates/forge-tools/src/audit.rs:63',['spec/06-tools.md:632']),
 4:('program name in output text','DUP','drift','crates/forge-app/src/self_update.rs:78',['crates/forge-app/src/self_update.rs:89','crates/forge-apply/src/desired/commit.rs:12','crates/forge-apply/src/desired/commit.rs:18','crates/forge-apply/src/desired/mod.rs:119','crates/forge-apply/src/diff/blocks.rs:10']),
 5:('whether a name occurs as a whole word','DUP','drift','crates/forge-ecosystems/src/lsp.rs:264',['crates/forge-check/src/related.rs:45','crates/forge-extensions/src/support/text.rs:6']),
 6:('list of names for a person (a, b and c)','DUP','smell','crates/forge-app/src/catalogue.rs:151',[]),
 7:('name a capability is used by','DUP','smell','crates/forge-app/src/report/text.rs:176',['crates/forge-app/src/report/sources/machine.rs:44']),
 8:('terminal escape sequences removed','ERR','smell','crates/forge-tools/src/output.rs:12',[])}
recs={}
def R(c):
    if c not in recs:
        recs[c]={"concept":c,"definition":gdef.get(c,""),"fams":collections.Counter(),"impl":collections.OrderedDict(),"notes":[],
                 "M":[],"finds":collections.OrderedDict(),"sources":[],"spec":[]}
    return recs[c]
def addimpl(r,at,kind,src,why=None,label=''):
    a,res=resolve(at)
    if res: r['notes'].append(res)
    if (r['concept'],a) in DROP_IMPL: return
    cur=r['impl'].get(a)
    if cur is None: r['impl'][a]={'kind':kind or 'local','src':[src],'label':[label] if label else []}
    else:
        cur['src'].append(src)
        if label and label not in cur['label']: cur['label'].append(label)
        # owner-ish row kinds win over C-string kinds
        if src.startswith(('p1/','close/')) and kind: cur['kind']=kind
def addfind(r,f):
    if (f['code'],f['at']) in DROP_KEY: return
    if f['code'] not in VOCAB: f['what']=f"[{f['code']}] "+f['what']; f['code']='DUP' if 'DUP' in f['code'] else 'DOC'
    k=(f['code'],f['at'])
    cur=r['finds'].get(k)
    if cur is None: r['finds'][k]=f
    else:
        cur['_src']+=f['_src']
        for o in f['others']:
            if o not in cur['others']: cur['others'].append(o)
        if not cur.get('input') and f.get('input'): cur['input']=f['input']
        sev={'defect':0,'drift':1,'smell':2}
        if sev.get(f['severity'],3)<sev.get(cur['severity'],3): cur['severity']=f['severity']; cur['input']=f.get('input') or cur['input']
for c in sorted({c for v in raw.values() for c in v}):
    r=R(c)
    for row in raw['rows'].get(c,[]):
        r['sources'].append(row['_src'])
        if row.get('family'): r['fams'][row['family'] if row['family']!='spec' else row.get('topic','spec')]+=1
        if not row.get('file'):
            r['spec'].append(row.get('item')); continue
        at=f"{row['file']}:{row.get('line')}"
        k=row.get('kind')
        addimpl(r,at,k,row['_src'],label=f"{row.get('label')} [{row.get('concept')}] {row.get('note','')[:150]}")
        for sa in []:
            pi=parse_impl(sa) if isinstance(sa,str) else None
            if pi:
                addimpl(r,pi[0],'owner' if k=='copy' else ('copy' if k=='owner' else 'copy'),row['_src']+' same_as')
    for f in raw['finds'].get(c,[]):
        r['fams'][f.get('family')]+=1
        r['sources'].append(f['_src'])
        addfind(r,mkfind(f.get('code'),f.get('family'),c,f.get('at') or (f"{f.get('file')}:{f.get('line')}" if f.get('file') else ''),f.get('others'),f.get('what') or f.get('summary'),f.get('evidence'),f.get('severity'),f.get('input'),f.get('gap'),f['_src']))
    for t,s,x in raw['fam'].get(c,[]):
        if t in('C','M'):
            r['sources'].append(s)
            for im in x.get('implementations',[]) or []:
                pi=parse_impl(im)
                if pi: addimpl(r,pi[0],pi[1],s,label=im[:200])
                elif isinstance(im,str) and im.startswith('spec '): r['spec'].append(im[5:])
            if t=='M':
                r['M'].append((s,x))
        if t=='F':
            i=int(s.split('F')[1])
            if s in DROP_SRC: continue
            r['sources'].append(s)
            addfind(r,mkfind(x.get('code'),x.get('family') or 'notes-text-output',c,x.get('at'),x.get('others'),x.get('what'),x.get('evidence'),x.get('severity'),x.get('input'),'G2',s))
    for s,x in raw['fresh'].get(c,[]):
        r['sources'].append(s)
        ims=[parse_impl(i) for i in x.get('implementations',[])]; ims=[i for i in ims if i]
        for i,im in zip(ims,x.get('implementations',[])): addimpl(r,i[0],i[1],s,label=im[:200])
        code=re.match(r'^([A-Z0-9]+)',x['what']).group(1) if re.match(r'^([A-Z0-9]+)',x['what']) else 'DUP'
        if code=='DEFECT': code='DUP'
        addfind(r,mkfind(code,'notes-text-output',c,ims[0][0] if ims else '',[i[0] for i in ims[1:]],x['what'],x.get('evidence'),x.get('severity'),'' ,'G1',s))
    for s,x in raw['missed'].get(c,[]):
        r['sources'].append(s)
        addfind(r,mkfind(x.get('code'),x.get('family'),c,x.get('at'),x.get('others'),x.get('what'),x.get('evidence'),x.get('severity'),x.get('input'),x.get('gap'),s))
# fam/g06 placed findings
for i,c in FAMF_PLACE.items():
    x=famF[i]; r=R(c); s=f'fam/g06:F{i}'
    r['sources'].append(s)
    addfind(r,mkfind(x['code'],'notes-text-output',c,x['at'],x.get('others'),x['what'],x.get('evidence'),x.get('severity'),x.get('input'),'G2',s))
vm=json.load(open('ver/g06-output.json'))['missed']
for i,(c,code,sev,at,oth) in VMISSED.items():
    r=R(c); s=f'ver/g06:missed{i}'
    r['sources'].append(s)
    ev=re.findall(r'`[^`]+`',vm[i])
    addfind(r,mkfind(code,'notes-text-output',c,at,oth,vm[i],' '.join(ev) or vm[i][:200],sev,'','G2',s))
recs.pop('terminal escape sequences removed',None); HANDOFF['ver/g06:missed8']='g04 terminal escape sequences removed'
json.dump({'HANDOFF':HANDOFF},open('final/g06w/handoff.json','w'))
import pickle; pickle.dump(recs,open('final/g06w/recs.pkl','wb'))
print(len(recs))
