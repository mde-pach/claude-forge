import json,re,os,subprocess,collections
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv'; REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
d=json.load(open(INV+'/final/g04w/raw.json'))
ITEM=re.compile(r'^\s*(?:#\[.*\]\s*)?(?:pub(?:\([^)]*\))?\s+)?(?:async\s+|const\s+|unsafe\s+)*(fn|struct|enum|const|static|type|trait|impl|mod)\b\s*([A-Za-z_][A-Za-z0-9_]*)?')
cache={}
def lines(p):
    if p not in cache: cache[p]=open(os.path.join(REPO,p),errors='replace').read().split('\n')
    return cache[p]
def enclosing(p,ln):
    L=lines(p); i=ln-1
    t=L[i].strip()
    if t.startswith('///') or t.startswith('#['):
        j=i
        while j<len(L) and (L[j].strip().startswith('///') or L[j].strip().startswith('#[') or not L[j].strip()): j+=1
        if j<len(L):
            m=ITEM.match(L[j]); 
            if m: return j+1,f"{m.group(1)} {m.group(2) or ''}".strip()
    if t.startswith('//!'): return 1,'module'
    j=i
    while j>=0:
        m=ITEM.match(L[j])
        if m and not L[j].startswith('    '*3): return j+1,f"{m.group(1)} {m.group(2) or ''}".strip()
        j-=1
    return ln,'?'
res={}
for c,v in d.items():
    if c.startswith('__'): continue
    rows=v.get('rows',[])
    code=[r for r in rows if not (r.get('family')=='spec' or ('item' in r and 'file' not in r))]
    items=[r['item'] for r in rows if 'item' in r and 'file' not in r]
    if code or not items: continue
    cites=collections.OrderedDict(); tests=[]
    for it in items:
        pat=re.escape(it)+r'([^0-9]|$)'
        out=subprocess.run(['grep','-rnE',r'(^|[^0-9.])'+re.escape(it)+r'([^0-9]|$)','--include=*.rs','crates'],cwd=REPO,capture_output=True,text=True).stdout
        for l in out.splitlines():
            p,ln,txt=l.split(':',2)
            if '/tests/' in p or p.startswith('crates/forge-tests'): continue
            e,lab=enclosing(p,int(ln))
            cites.setdefault(f"{p}:{e}",lab)
        nn,mm=it.split('.')
        tn=f"s{nn}_{mm}_"
        out=subprocess.run(['grep','-rnE',r'fn '+tn+r'|fn '+tn.rstrip('_')+r'[a-z]_','crates'],cwd=REPO,capture_output=True,text=True).stdout
        for l in out.splitlines():
            p,ln,txt=l.split(':',2); tests.append(f"{p}:{ln}")
    res[c]={'items':items,'cites':cites,'tests':tests}
json.dump(res,open(INV+'/final/g04w/specmap.json','w'),indent=1)
for c,r in res.items():
    print(f"## {c} {r['items']} tests={len(r['tests'])}")
    for a,l in r['cites'].items(): print('   ',a,l)
