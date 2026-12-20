import os,re,sys
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/crates'
files=[]
for d,_,fs in os.walk(root):
    if '/target' in d: continue
    for f in fs:
        if f.endswith('.rs'): files.append(os.path.join(d,f))
texts={f:open(f).read() for f in files}
excl=sys.argv[1]
for pat in sys.argv[2:]:
    r=re.compile(pat)
    hits={}
    for f,t in texts.items():
        if f.endswith(excl): continue
        for m in r.finditer(t):
            hits.setdefault(m.group(0),set()).add(os.path.relpath(f,root)+':'+str(t.count('\n',0,m.start())+1))
    print('==',pat)
    for k,v in sorted(hits.items()): print('  ',k,len(v),sorted(v)[:3])
