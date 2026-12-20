import yaml,glob,json,sys,collections,hashlib
root=sys.argv[1]
files=glob.glob(root+'/packs/**/*.yaml',recursive=True)
docs={}
for f in files:
    try: docs[f[len(root)+1:]]=yaml.safe_load(open(f))
    except Exception as e: print('ERR',f,e)
# collect subtrees (dicts/lists) of size >= N nodes, keyed by canonical json
def size(x):
    if isinstance(x,dict): return 1+sum(size(v) for v in x.values())
    if isinstance(x,list): return 1+sum(size(v) for v in x)
    return 1
def norm(x):
    if isinstance(x,dict): return {str(k):norm(v) for k,v in x.items()}
    if isinstance(x,list): return [norm(v) for v in x]
    return x
def canon(x):
    return json.dumps(norm(x),sort_keys=True,default=str)
occ=collections.defaultdict(list)
def walk(x,path,f):
    if isinstance(x,(dict,list)):
        s=size(x)
        if s>=int(sys.argv[2]):
            occ[canon(x)].append((f,path))
        it=x.items() if isinstance(x,dict) else enumerate(x)
        for k,v in it: walk(v,path+'/'+str(k),f)
for f,d in docs.items(): walk(d,'',f)
rows=[(len(set(a for a,_ in v)),k,v) for k,v in occ.items() if len(set(a for a,_ in v))>=int(sys.argv[3])]
rows.sort(key=lambda r:(-r[0]*len(r[1])))
for n,k,v in rows[:int(sys.argv[4])]:
    print(f'== {n} files, {len(k)} chars: {k[:300]}')
    for a,p in v[:12]: print('   ',a,p)
