import json,glob,collections,re
def clean(s): return re.sub(r'\s+',' ',s).strip() if isinstance(s,str) else s
canon={}; home={}; defs={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    if len(p)<4: continue
    canon[p[0]]=p[1]; home[p[0]]=p[2]; defs.setdefault(p[1],p[3])
mine={r for r in canon if home[r]=='g01'}
mycanon={canon[r] for r in mine}
def C(c):
    c=clean(c)
    if c in canon and home[c]=='g01': return canon[c]
    return None
out=collections.defaultdict(lambda: {'rows':[], 'findings':[], 'fam':[], 'missed':[], 'fresh':[]})
unmatched=collections.Counter()
def rows(f):
    for i,l in enumerate(open(f),1):
        l=l.strip()
        if not l: continue
        try: r=json.loads(l)
        except: continue
        if isinstance(r,dict): yield i,r
for f in sorted(glob.glob('p1/*.jsonl')):
    b=f.split('/')[-1].replace('.jsonl','')
    isf=b.endswith('.findings')
    for i,r in rows(f):
        c=C(r.get('concept'))
        if r.get('concept') and clean(r['concept']) not in canon: unmatched[clean(r['concept'])]+=1
        if not c: continue
        out[c]['findings' if isf else 'rows'].append(dict(r,_src='p1/%s:%d'%(b.replace('.findings',''),i) if not isf else 'p1/%s:%d'%(b,i)))
# close
for f in sorted(glob.glob('close/*.jsonl')):
    b=f.split('/')[-1].replace('.jsonl','')
    for i,r in rows(f):
        if r.get('verdict')=='refuted': continue
        c=C(r.get('concept') or r.get('item'))
        if not c: continue
        kind='findings' if b.endswith('.findings') else ('items' if b.endswith('.items') else 'rows')
        out[c].setdefault(kind,[]).append(dict(r,_src='close/%s:%d'%(b,i)))
# fam
fammap={}
for f in sorted(glob.glob('fam/g*.json')):
    g=f.split('/')[-1][:3]
    d=json.load(open(f))
    for j,m in enumerate(d['multi']):
        c=C(m['concept'])
        if c: out[c]['fam'].append(dict(m,_src='fam/%s:M%d'%(g,j),_grp=g,_idx=j))
    for j,m in enumerate(d['findings']):
        c=C(m.get('concept'))
        if c: out[c]['findings'].append(dict(m,_src='fam/%s:F%d'%(g,j),_grp=g,_idx=j))
    for j,m in enumerate(d['concepts']):
        c=C(m['concept'])
        if c: out[c].setdefault('famc',[]).append(dict(m,_src='fam/%s:C%d'%(g,j)))
for f in sorted(glob.glob('conv/fresh-r*.json')):
    b=f.split('/')[-1][:-5]
    for j,m in enumerate(json.load(open(f))['fresh']):
        if m.get('verdict','confirmed')=='refuted': continue
        c=C(m.get('concept'))
        if c: out[c]['fresh'].append(dict(m,_src='conv/%s:%d'%(b,j)))
for c in mycanon: out[c]
json.dump({'defs':{c:defs[c] for c in mycanon},'data':out,'raw':{c:sorted(r for r in mine if canon[r]==c) for c in mycanon}},open('final/g01w/gathered.json','w'),indent=0)
print(len(mycanon), sum(len(v['rows']) for v in out.values()), sum(len(v['findings']) for v in out.values()), sum(len(v['fam']) for v in out.values()), sum(len(v['fresh']) for v in out.values()))
print('unmatched raw concept names in p1:',len(unmatched)); print(list(unmatched.items())[:10])
