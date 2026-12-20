import os,re,sys
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
crate=sys.argv[1]  # e.g. forge_check
own=sys.argv[2]    # crates/forge-check/
names={}
for d,_,fs in os.walk(root+'/crates'):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(d,f); rel=os.path.relpath(p,root)
        if rel.startswith(own): continue
        t=open(p).read()
        for m in re.finditer(crate+r'::((?:\w+::)*)(\{[^;]*?\}|\w+)',t,re.S):
            body=m.group(2)
            for n in re.findall(r'\w+',body): names.setdefault(n,set()).add(rel)
            for n in m.group(1).split('::'):
                if n: names.setdefault(n,set()).add(rel)
for n in sys.argv[3:]:
    print(n, len(names.get(n,())), sorted(names.get(n,()))[:3])
