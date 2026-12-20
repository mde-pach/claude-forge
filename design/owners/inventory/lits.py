import re,sys,os,collections
root=sys.argv[1]
pat=re.compile(r'"((?:[^"\\\n]|\\.){15,})"')
occ=collections.defaultdict(list)
for dp,dn,fn in os.walk(os.path.join(root,'crates')):
    for f in fn:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f)
        tst = '/tests/' in p
        for i,l in enumerate(open(p,encoding='utf8',errors='ignore'),1):
            s=l.strip()
            if s.startswith('//'): continue
            for m in pat.finditer(l):
                occ[m.group(1)].append((p[len(root)+8:],i,tst))
for k,v in sorted(occ.items(), key=lambda kv:-len(kv[1])):
    files={x[0] for x in v}
    prod=[x for x in v if not x[2]]
    if len(files)>1 and prod:
        print(f"{len(v)}\t{k!r}")
        for x in v[:12]: print(f"\t{x[0]}:{x[1]}{' T' if x[2] else ''}")
