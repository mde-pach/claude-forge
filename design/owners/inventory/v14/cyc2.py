import os,re
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/crates/'
def modpath(rel):
    parts=rel[:-3].split('/')
    if parts[-1] in('mod','lib','main'): parts=parts[:-1]
    return parts
for crate in sorted(os.listdir(R)):
    src=R+crate+'/src'
    if not os.path.isdir(src): continue
    files={}
    for dp,_,fs in os.walk(src):
        for f in fs:
            if f.endswith('.rs'):
                rel=os.path.relpath(os.path.join(dp,f),src); files[rel]=modpath(rel)
    allmods={tuple(m) for m in files.values()}
    edges=set()
    for rel,mp in files.items():
        isdirmod=rel.endswith('mod.rs') or rel in('lib.rs','main.rs')
        lines=[l for l in open(src+'/'+rel) if not l.strip().startswith('//')]
        txt=''.join(lines)
        txt=re.sub(r'#\[cfg\(test\)\]\s*mod tests\s*\{.*',' ',txt,flags=re.S)
        for m in re.finditer(r'\b((?:crate|super)(?:::\w+)+)',txt):
            segs=m.group(1).split('::')
            if segs[0]=='crate': base=[]; rest=segs[1:]
            else:
                base=list(mp) if isdirmod else list(mp[:-1])
                i=0
                while i<len(segs) and segs[i]=='super':
                    if i>0: base=base[:-1]
                    i+=1
                rest=segs[i:]
            target=base[:]
            for s in rest:
                if tuple(target+[s]) in allmods: target.append(s)
                else: break
            # also braces
            tgts=[target]
            if m.end()<len(txt) and txt[m.end():m.end()+3]=='::{':
                j=txt.index('}',m.end()); 
                for n in re.findall(r'(?:\{|,)\s*(\w+)',txt[m.end()+2:j+1]):
                    if tuple(target+[n]) in allmods: tgts.append(target+[n])
            for t in tgts:
                # common parent
                k=0
                while k<len(t) and k<len(mp) and t[k]==mp[k]: k+=1
                if k<len(t) and k<len(mp):
                    edges.add((tuple(mp[:k]),mp[k],t[k]))
    by={}
    for p,a,b in edges: by.setdefault(p,set()).add((a,b))
    out=[]
    for p,es in by.items():
        adj={}
        for a,b in es: adj.setdefault(a,set()).add(b)
        def reach(a):
            s=set();st=[a]
            while st:
                x=st.pop()
                for y in adj.get(x,()):
                    if y not in s:s.add(y);st.append(y)
            return s
        nodes={a for a,b in es}|{b for a,b in es}
        Rr={n:reach(n) for n in nodes}
        comps={frozenset([n]+[u for u in Rr[n] if n in Rr[u]]) for n in nodes}
        for c in comps:
            if len(c)>1: out.append(('::'.join(p) or '(root)',sorted(c)))
    print(crate,sorted(out))
