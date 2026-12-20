import json,re,collections,glob
exec(open('work_g11/comp.py').read())
C=[]
def c(concept, owner_now, owner_should, impls, diffs, enforce):
    C.append(dict(concept=concept, owner_now=owner_now, owner_should=owner_should, implementations=impls, differences=diffs, enforce=enforce))
P='packs/';T='packs/typescript/';Y='packs/python/'
for f in ['work_g11/clusters%d.py'%i for i in (1,2,3,4)]:
    src=open(f).read()
    src=re.sub(r"^(P|T|Y|C)\s*=.*$","",src,flags=re.M)
    src=re.sub(r"^def c\(.*?\n    C\.append.*?\n","",src,flags=re.S|re.M)
    exec(src)
def ipath(s):
    s=s.split(' ')[0]
    m=re.match(r'^(.*?\.(yaml|rs|ts|cjs|md))(:([\d,\-]+))?',s)
    return (m.group(1), m.group(4)) if m else (s,None)
cl_of=collections.defaultdict(set)
for i,k in enumerate(C):
    for s in k['implementations']:
        p,l=ipath(s)
        cl_of[p].add(i)
def rowkey(r):
    return r['file']
matched=0; unmatched=[]
for r in rs:
    f=r['file']
    if f in cl_of: matched+=1; r['_cl']=cl_of[f]
    else: unmatched.append(r)
