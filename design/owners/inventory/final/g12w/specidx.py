import os,re,json,collections
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
src=collections.defaultdict(list); tests=collections.defaultdict(list)
cit=re.compile(r'(?<![\d.])(0[1-9]|1[0-2])\.(\d{1,3})(?![\d])')
tfn=re.compile(r'fn s(\d\d)_(\d+)[a-z]?_')
for root,ds,fs in os.walk(R+'/crates'):
    if '/target' in root: continue
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(root,f); rel=os.path.relpath(p,R)
        istest='/tests/' in rel or rel.startswith('crates/forge-tests/')
        try: L=open(p).read().split('\n')
        except: continue
        intest=False
        for i,l in enumerate(L,1):
            if '#[cfg(test)]' in l: intest=True
            m=tfn.search(l)
            if m: tests['%s.%d'%(m.group(1),int(m.group(2)))].append('%s:%d'%(rel,i))
            if istest or intest: continue
            if '//' not in l and '"' not in l: continue
            for m in cit.finditer(l):
                # require it be in a comment or string
                pre=l[:m.start()]
                if '//' in pre or '"' in pre:
                    src['%s.%d'%(m.group(1),int(m.group(2)))].append('%s:%d'%(rel,i))
json.dump({'src':src,'tests':tests},open(os.path.dirname(os.path.abspath(__file__))+'/specidx.json','w'))
print(len(src),len(tests))
