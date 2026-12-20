import json,glob,re,collections,os
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
F={'guard-commands','hooks-session','capabilities'}
locs=collections.defaultdict(list)
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.items.jsonl')+glob.glob('close/*.findings.jsonl')):
    for l in open(f):
        try: r=json.loads(l)
        except: continue
        if isinstance(r,dict) and r.get('family') in F and r.get('concept'):
            if r.get('file') and r.get('line'): locs[r['concept']].append((r['file'],int(r['line'])))
            elif r.get('at'):
                m=re.match(r'([^:\s]+):(\d+)',r['at'])
                if m: locs[r['concept']].append((m.group(1),int(m.group(2))))
fd=json.load(open('fam/g07-session.json'))
for c in fd['concepts']+fd['multi']:
    for imp in c.get('implementations',[]):
        m=re.match(r'([^:\s]+):(\d+)',imp)
        if m: locs[c['concept']].append((m.group(1),int(m.group(2))))
cache={}
def doc(p,n):
    if p not in cache:
        try: cache[p]=open(R+p).read().split('\n')
        except: cache[p]=None
    L=cache[p]
    if not L or n<1 or n>len(L): return ''
    # find item line at or after n-1 within 3 lines, then collect /// above
    i=n-1
    for j in range(i,min(i+3,len(L))):
        if re.search(r'\b(fn|struct|enum|const|static|type|trait|impl|mod)\b',L[j]) or re.match(r'\s*\w+\s*[:(]',L[j]): i=j;break
    k=i-1; out=[]
    while k>=0 and (L[k].strip().startswith('///') or L[k].strip().startswith('#[') ):
        if L[k].strip().startswith('///'): out.insert(0,L[k].strip()[3:].strip())
        k-=1
    if not out:
        # trailing /// on the line or //! module
        m=re.search(r'///\s*(.*)',L[i])
        if m: out=[m.group(1)]
    return ' '.join(out)
res={}
for k,ls in locs.items():
    for p,n in ls:
        d=doc(p,n)
        if d: res[k]=d;break
json.dump(res,open('work_n07/docs.json','w'),indent=0)
print(len(res))
