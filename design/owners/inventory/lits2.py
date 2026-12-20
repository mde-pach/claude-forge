import re,sys,os,collections
root=sys.argv[1]; mn=int(sys.argv[2])
pat=re.compile(r'"((?:[^"\\\n]|\\.){%d,14})"'%mn)
occ=collections.defaultdict(list)
for dp,dn,fn in os.walk(os.path.join(root,'crates')):
    if '/tests' in dp or 'forge-tests' in dp: continue
    for f in fn:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f)
        for i,l in enumerate(open(p,encoding='utf8',errors='ignore'),1):
            s=l.strip()
            if s.startswith('//') or 'serde(' in s or 'schemars(' in s or 'strum(' in s or 'error(' in s: continue
            for m in pat.finditer(l):
                occ[m.group(1)].append(p[len(root)+8:]+':'+str(i))
for k,v in sorted(occ.items(), key=lambda kv:-len({x.split('/')[0] for x in kv[1]})):
    crates={x.split('/')[0] for x in v}
    if len(crates)>1:
        print(f"{len(v)}\t{k!r}\t"+' '.join(v[:8]))
