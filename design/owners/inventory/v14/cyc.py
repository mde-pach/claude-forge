import os,re,sys,itertools
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/crates/'
for crate in sorted(os.listdir(R)):
    src=R+crate+'/src'
    if not os.path.isdir(src): continue
    tops=set()
    for e in os.listdir(src):
        if e.endswith('.rs') and e not in('lib.rs','main.rs'): tops.add(e[:-3])
        elif os.path.isdir(src+'/'+e): tops.add(e)
    edges=set()
    for dp,_,fs in os.walk(src):
        for f in fs:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f); rel=os.path.relpath(p,src)
            first=rel.split('/')[0]; first=first[:-3] if first.endswith('.rs') else first
            if first in('lib','main'): continue
            txt=open(p).read()
            # strip test mods crude: ignore
            refs=set(re.findall(r'crate::(\w+)',txt))
            for g in re.findall(r'use crate::\{([^}]*)\}',txt,re.S):
                refs|=set(re.findall(r'(?:^|,)\s*(\w+)',g))
            if '/' not in rel:
                refs|=set(re.findall(r'super::(\w+)',txt)) if False else set()
            for r in refs:
                if r in tops and r!=first: edges.add((first,r))
    # SCC via simple reachability
    adj={}
    for a,b in edges: adj.setdefault(a,set()).add(b)
    def reach(a):
        s=set();st=[a]
        while st:
            x=st.pop()
            for y in adj.get(x,()):
                if y not in s: s.add(y);st.append(y)
        return s
    R2={t:reach(t) for t in tops}
    comps=set()
    for t in tops:
        c=frozenset([t]+[u for u in R2[t] if t in R2[u]])
        if len(c)>1: comps.add(c)
    print(crate,[sorted(c) for c in comps])
