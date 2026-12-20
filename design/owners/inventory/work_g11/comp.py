exec(open('work_g11/load.py').read())
rs=pd+extra
def loc(r): return r['file']+(':%s'%r['line'] if r.get('line') else '')
par={}
def find(x):
    while par.setdefault(x,x)!=x:
        par[x]=par[par[x]]; x=par[x]
    return x
def norm(s):
    if s.startswith('packs/'): return s.split(':')[0]
    return s
for r in rs:
    a=norm(loc(r))
    for s in r.get('same_as') or []:
        par[find(a)]=find(norm(s))
comps=collections.defaultdict(list)
for r in rs:
    if r.get('same_as') or find(norm(loc(r)))!=norm(loc(r)):
        comps[find(norm(loc(r)))].append(r)
# also nodes mentioned only in same_as
members=collections.defaultdict(set)
for x in list(par): members[find(x)].add(x)
