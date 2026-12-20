import re,sys,collections
files=[l.strip() for l in open(sys.argv[1])]
pat=re.compile(r'"((?:[^"\\\n]|\\.){4,14})"')
occ=collections.defaultdict(list)
for f in files:
    for i,line in enumerate(open(f).read().split('\n'),1):
        s=line.strip()
        if s.startswith('//') or s.startswith('#['): continue
        for m in pat.finditer(line):
            k=m.group(1)
            if re.search(r'[./_-]',k) and not re.search(r'[{} ]',k):
                occ[k].append(f"{f}:{i}")
for k,v in sorted(occ.items(), key=lambda kv:-len(set(x.rsplit(':',1)[0] for x in kv[1]))):
    fs=sorted(set(x.rsplit(':',1)[0].replace('crates/','') for x in v))
    if len(fs)>1:
        print(len(v),len(fs),repr(k), ' | '.join(fs))
