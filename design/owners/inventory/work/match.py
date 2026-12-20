import json,glob,re,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
REF=re.compile(r'((?:crates|packs|tests|spec|docs|bench|scripts|xtask)/[\w./-]+?\.(?:rs|yaml|yml|md|toml|py|sh|json))(?::(\d+))?')
def refs(t):
    out=set()
    for m in REF.finditer(t):
        out.add((m.group(1), int(m.group(2)) if m.group(2) else None))
    return out
inv=[]
for f in sorted(glob.glob(B+'fam/g*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:3]
    for m in d.get('multi',[]):
        t=json.dumps(m); inv.append((g+':M',m.get('concept',''),t,refs(t)))
    for m in d.get('findings',[]):
        t=json.dumps(m); inv.append((g+':F:'+m.get('code',''),m.get('concept','') or m.get('what','')[:80],t,refs(t)))
for f in sorted(glob.glob(B+'ver/g*.json')):
    d=json.load(open(f)); g='v'+f.split('/')[-1][:3]
    for m in d.get('verdicts',[]):
        t=json.dumps(m); inv.append((g+':V',m.get('claim','')[:90],t,refs(t)))
    for m in d.get('missed',[]):
        t=json.dumps(m); inv.append((g+':X',(m if isinstance(m,str) else json.dumps(m))[:90],t,refs(t)))
for f in sorted(glob.glob(B+'conv/fresh-*.json')):
    d=json.load(open(f))
    for m in d.get('fresh',[]):
        t=json.dumps(m); inv.append(('fresh',m.get('concept',''),t,refs(t)))
print(len(inv),file=sys.stderr)
def score(cr,ir):
    s=0
    for (f,l) in cr:
        for (g,k) in ir:
            if f==g or f.endswith(g) or g.endswith(f):
                if l and k and abs(l-k)<=4: s+=3; break
                elif not l or not k: s+=0.5;break
                else: s+=0.3;break
    return s
for fn in sorted(glob.glob(B+'conv/r0-*.json')):
    d=json.load(open(fn)); tag=fn[-6]
    for i,c in enumerate(d['candidates']):
        ct=' '.join(c['implementations'])
        cr=refs(ct)
        res=sorted(((score(cr,ir),k,n) for k,n,t,ir in inv),reverse=True)[:5]
        print(f"\n### [{tag}.{i}] {c['concept']}  ({c['severity']})")
        for s,k,n in res:
            if s>=1: print(f"   {s:.1f} {k} :: {n[:110]}")
