import yaml,glob,json,sys,collections
root=sys.argv[1]; MIN=int(sys.argv[2]); NF=int(sys.argv[3])
files=sorted(glob.glob(root+'/packs/**/*.yaml',recursive=True))
def norm(x):
    if isinstance(x,dict): return {str(k):norm(v) for k,v in x.items()}
    if isinstance(x,list): return [norm(v) for v in x]
    return x
def canon(x): return json.dumps(x,sort_keys=True,default=str)
def size(x):
    if isinstance(x,dict): return 1+sum(size(v) for v in x.values())
    if isinstance(x,list): return 1+sum(size(v) for v in x)
    return 1
occ=collections.defaultdict(list); keyof={}
def walk(x,path,f,parent):
    if isinstance(x,(dict,list)):
        k=canon(x); keyof[(f,path)]=k
        if size(x)>=MIN: occ[k].append((f,path,parent))
        it=x.items() if isinstance(x,dict) else enumerate(x)
        for kk,v in it: walk(v,path+'/'+str(kk),f,path)
for f in files:
    d=norm(yaml.safe_load(open(f))); walk(d,'',f[len(root)+1:],None)
out=[]
for k,v in occ.items():
    fs=set(a for a,_,_ in v)
    if len(fs)<NF: continue
    # maximal: skip if all parents share one key that is itself repeated in >=NF files
    pk=set(keyof.get((a,p)) for a,_,p in v if p is not None)
    if len(pk)==1 and None not in pk and all(p is not None for _,_,p in v):
        pkk=pk.pop()
        if len(set(a for a,_,_ in occ.get(pkk,[])))>=NF: continue
    out.append((len(fs),k,v))
out.sort(key=lambda r:-(r[0]*len(r[1])))
for n,k,v in out:
    print(f'== {n} files {len(v)} occ, {len(k)} chars: {k[:260]}')
    for a,p,_ in v[:40]: print('   ',a,p)
