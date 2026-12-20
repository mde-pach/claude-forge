import json,glob,collections,re,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
canon={}; cdef={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    canon[p[0].strip()]=(p[1],p[2]); 
    if p[2]=='g04': cdef.setdefault(p[1],p[3])
G=set(cdef)
def cn(c):
    if not isinstance(c,str): return None
    c=c.strip()
    v=canon.get(c)
    if v and v[1]=='g04': return v[0]
    return None
def unknown(c):
    return isinstance(c,str) and c.strip() and c.strip() not in canon
out=collections.defaultdict(lambda: collections.defaultdict(list))
unk=collections.Counter()
def jl(f):
    for i,l in enumerate(open(f),1):
        l=l.strip()
        if not l: continue
        try: yield i,json.loads(l)
        except Exception: pass
for f in sorted(glob.glob('p1/*.jsonl')):
    b=os.path.basename(f).replace('.jsonl','')
    isf=b.endswith('.findings')
    for i,r in jl(f):
        if not isinstance(r,dict): continue
        c=cn(r.get('concept'))
        if unknown(r.get('concept')): unk[(f,r.get('concept'))]+=1
        if not c: continue
        if isf: r['_src']=f'p1/{b}:{i}'; out[c]['findings'].append(r)
        else: r['_src']=f"p1/{b}:{r.get('id')}"; out[c]['rows'].append(r)
for f in sorted(glob.glob('close/*.jsonl')):
    b=os.path.basename(f).replace('.jsonl','')
    kind=b.split('.')[-1]
    for i,r in jl(f):
        if not isinstance(r,dict): continue
        c=cn(r.get('concept'))
        if unknown(r.get('concept')): unk[(f,r.get('concept'))]+=1
        if not c: continue
        r['_src']=f'close/{b}:{i}'
        out[c]['findings' if kind=='findings' else ('rows' if kind=='rows' else 'items')].append(r)
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f)[:3]
    d=json.load(open(f))
    for i,x in enumerate(d['concepts'],1):
        c=cn(x['concept']); 
        if c: x['_src']=f'fam/{g}:C{i}'; out[c]['famc'].append(x)
    for i,x in enumerate(d['multi'],1):
        c=cn(x['concept'])
        if unknown(x['concept']): unk[(f,x['concept'])]+=1
        if c: x['_src']=f'fam/{g}:M{i}'; out[c]['multi'].append(x)
    for i,x in enumerate(d['findings'],1):
        c=cn(x.get('concept'))
        if c: x['_src']=f'fam/{g}:F{i}'; out[c]['findings'].append(x)
        elif not x.get('concept'): out['__nocon__'][g].append(x)
for f in sorted(glob.glob('ver/g*.json')):
    g=os.path.basename(f)[:3]; d=json.load(open(f))
    for i,v in enumerate(d['verdicts'],1):
        v['_src']=f'ver/{g}:V{i}'; out['__verdicts__'][g].append(v)
    for i,m in enumerate(d['missed'],1):
        out['__missed__'][g].append({'text':m,'_src':f'ver/{g}:missed{i}'})
for f in sorted(glob.glob('close/*.ver.json')):
    b=os.path.basename(f).replace('.ver.json',''); d=json.load(open(f))
    for i,v in enumerate(d['verdicts'],1):
        v['_src']=f'close/{b}.ver:V{i}'; out['__cverdicts__'][b].append(v)
    for i,m in enumerate(d.get('missed',[]),1):
        c=cn(m.get('concept')) if isinstance(m,dict) else None
        if isinstance(m,dict) and unknown(m.get('concept')): unk[(f,m.get('concept'))]+=1
        if c: m['_src']=f'close/{b}.ver:missed{i}'; out[c]['findings'].append(m)
for f in sorted(glob.glob('conv/fresh-r*.json')):
    b=os.path.basename(f).replace('.json',''); d=json.load(open(f))
    for i,m in enumerate(d['fresh'],1):
        if m.get('verdict')=='refuted': continue
        c=cn(m.get('concept'))
        if unknown(m.get('concept')): unk[(f,m.get('concept'))]+=1
        if c: m['_src']=f'conv/{b}:{i}'; out[c]['fresh'].append(m)
json.dump(out,open('final/g04w/raw.json','w'),indent=0)
print(len(G), len([c for c in out if not c.startswith('__')]))
print('missing concepts', [c for c in G if c not in out][:20], len([c for c in G if c not in out]))
print('unknown concept names', len(unk)); 
for k,v in list(unk.items())[:15]: print(k)
