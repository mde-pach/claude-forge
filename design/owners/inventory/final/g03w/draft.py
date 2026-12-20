import json,re,collections
exec(open('collect.py').read().split('def look')[0].split('G=')[0])  # norm,canon funcs
D=json.load(open('final/g03w/raw.json')); out=D['out']
def np(p):
    p=(p or '').replace('/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/','')
    parts=[]
    for seg in p.split('/'):
        if seg=='..' and parts: parts.pop()
        elif seg=='.': continue
        else: parts.append(seg)
    return '/'.join(parts)
KINDS={'owner','delegate','copy','local','glue','dead','test'}
def kmap(k):
    k=(k or '').lower().strip()
    if k in KINDS: return k
    for x in KINDS:
        if x in k: return x
    if k in ('spec','doc','data','pack','type','const','wire','model','decl'): return 'owner' if k!='spec' else 'local'
    return 'local'
drafts={}
for c in D['mine']:
    o=out[c]; impls={}; srcs=set(); raws=set(); fams=collections.Counter(); notes=[]
    for r in o['rows']:
        raws.add(r['_raw']); srcs.add(r['_src']); fams[r.get('family')]+=1
        if r.get('topic'):
            at='spec/'+r['item']; k='spec'
        else:
            at=np(r.get('file'))+(':%s'%r['line'] if r.get('line') else '')
            k=kmap(r.get('kind'))
        lab=r.get('label') or r.get('type') or r.get('id') or ''
        impls.setdefault(at,{'at':at,'kinds':set(),'labels':set(),'notes':[],'same_as':set()})
        impls[at]['kinds'].add(k if not r.get('topic') else 'spec'); impls[at]['labels'].add(str(lab)); 
        if r.get('note'): impls[at]['notes'].append(r['note'][:300])
        for s in r.get('same_as') or []: impls[at]['same_as'].add(np(s) if isinstance(s,str) else json.dumps(s))
    for r in o['fam']:
        raws.add(r['_raw']); srcs.add(r['_src'])
        for x in r.get('rows',[])+[{'at':i} if isinstance(i,str) else i for i in r.get('implementations',[])]:
            at=x.get('at') if isinstance(x,dict) else x
            if not at: continue
            m=re.match(r'(\S+?:\d+)',np(at)) or re.match(r'(\S+)',np(at))
            a=m.group(1)
            impls.setdefault(a,{'at':a,'kinds':set(),'labels':set(),'notes':[],'same_as':set()})
            if isinstance(x,dict) and x.get('kind'): impls[a]['kinds'].add(kmap(x['kind']))
            if isinstance(x,dict) and x.get('note'): impls[a]['notes'].append(x['note'][:300])
            if isinstance(x,dict) and x.get('label'): impls[a]['labels'].add(x['label'])
    for r in o['multi']:
        raws.add(r['_raw']); srcs.add(r['_src'])
        for x in r.get('implementations',[]):
            s=x if isinstance(x,str) else json.dumps(x)
            m=re.match(r'(\S+?:\d+)',np(s))
            if not m: continue
            a=m.group(1)
            impls.setdefault(a,{'at':a,'kinds':set(),'labels':set(),'notes':[],'same_as':set()})
            km=re.search(r'\((owner|delegate|copy|local|glue|dead|test)',s)
            if km: impls[a]['kinds'].add(km.group(1))
            impls[a]['notes'].append('[multi] '+s[:300])
    for r in o['finds']: srcs.add(r['_src'])
    for r in o['fresh']: srcs.add(r['_src'])
    drafts[c]={'concept':c,'raws':sorted(raws),'impls':impls,'srcs':sorted(srcs),'fams':fams,'multi':o['multi'],'finds':o['finds'],'fresh':o['fresh'],'def':D['defs'].get(c,'')}
def ser(x):
    if isinstance(x,set): return sorted(x)
    if isinstance(x,collections.Counter): return dict(x)
    raise TypeError
json.dump(drafts,open('final/g03w/drafts.json','w'),default=ser,indent=0)
st=collections.Counter()
for c,d in drafts.items():
    code=[i for i in d['impls'] if not i.startswith('spec/')]
    files=set(i.split(':')[0] for i in code)
    st[(min(len(code),4),bool(d['multi']))]+=1
print(sorted(st.items()))
