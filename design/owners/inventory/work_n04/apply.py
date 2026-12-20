import json,re,sys,glob,os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
raw=json.load(open('raw2.json'))
rawset=set(raw)
m={}; defs={}; problems=[]
for fn in sorted(glob.glob('map*.txt')):
    cur=None
    for line in open(fn):
        line=line.rstrip('\n')
        if not line.strip(): continue
        if not line.startswith('  '):
            c,_,d=line.partition(' | ')
            cur=c.strip()
            if cur in defs and defs[cur]!=d.strip(): problems.append(('dupcanon',cur))
            defs[cur]=d.strip()
        else:
            r=line[2:]
            key=r if r in rawset else None
            if key is None:
                mm=re.match(r'^\d\d\.\d+ (.*)$',r)
                if mm and mm.group(1) in rawset: key=mm.group(1)
            if key is None and len(r)>60:
                c=[x for x in rawset if x.startswith(r.rstrip()[:100])]
                if len(c)==1: key=c[0]
            if key is None: problems.append(('notraw',fn,r)); continue
            if key in m and m[key]!=cur: problems.append(('twice',key,m[key],cur))
            m[key]=cur
for p in problems: print(p)
un=[k for k in raw if k not in m]
print('mapped',len(m),'unmapped',len(un))
if len(sys.argv)>1:
    lst={l.split('\t')[2]:l.split('\t')[1] for l in open('list.txt').read().splitlines()}
    for k in sorted(un,key=lambda k:lst.get(k,'')): print(lst.get(k,''),'\t',k)

# consistency: a canonical that is also a raw name must map to itself
for c in defs:
    if c in m and m[c]!=c: print('CANON-RAW-CONFLICT',c,'->',m[c])
unused=[c for c in defs if c not in set(m.values())]
print('unused canon',unused)
print('canonicals',len(set(m.values())))
os.makedirs('../final',exist_ok=True)
with open('../final/names-g04-tools.tsv','w') as f:
    for k in sorted(m, key=lambda k:(m[k].lower(),k.lower())):
        assert '\t' not in k and '\n' not in k
        f.write(f"{k}\t{m[k]}\t{defs[m[k]]}\n")
