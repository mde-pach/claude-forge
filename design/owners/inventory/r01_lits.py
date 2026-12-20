import re,sys,collections
files=[l.strip() for l in open(sys.argv[1])]
pat=re.compile(r'"((?:[^"\\\n]|\\.){15,})"')
occ=collections.defaultdict(list)
for f in files:
    src=open(f).read()
    # cut test modules
    for i,line in enumerate(src.split('\n'),1):
        s=line.strip()
        if s.startswith('//'): continue
        for m in pat.finditer(line):
            occ[m.group(1)].append(f"{f}:{i}")
for k,v in sorted(occ.items(), key=lambda kv:-len(kv[1])):
    fs=set(x.rsplit(':',1)[0] for x in v)
    if len(v)>1:
        print(len(v),len(fs),repr(k)[:120]); 
        for x in v: print('    ',x)
