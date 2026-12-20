import json,glob,collections,re,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
canon={}; defs={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    if len(p)!=4: continue
    if p[2]=='g02': canon[p[0]]=p[1]; defs[p[1]]=p[3]
def C(n):
    if not isinstance(n,str): return None
    return canon.get(re.sub(r'\s+',' ',n).strip())
codes=json.load(open('close/codes-map.json'))
out=collections.defaultdict(lambda:{'rows':[],'fam':[],'findings':[],'ver':[],'missed':[],'fresh':[]})
def norm(p):
    if not p: return p
    p=os.path.normpath(p) if '..' in p else p
    return p
# p1 + close rows
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.items.jsonl')):
    if f.endswith('.findings.jsonl'): continue
    tag=f.replace('.jsonl','').replace('.rows','').replace('.items','')
    for i,l in enumerate(open(f),1):
        try: r=json.loads(l)
        except: continue
        if not isinstance(r,dict): continue
        c=C(r.get('concept'))
        if c:
            r['_src']='%s:%d'%(tag,i); out[c]['rows'].append(r)
# findings
for f in sorted(glob.glob('p1/*.findings.jsonl')+glob.glob('close/*.findings.jsonl')):
    tag=f.replace('.findings.jsonl','')
    for i,l in enumerate(open(f),1):
        try: r=json.loads(l)
        except: continue
        if not isinstance(r,dict): continue
        if r.get('verdict')=='refuted': continue
        c=C(r.get('concept'))
        if c:
            r['_src']='%s-f%d'%(tag,i); out[c]['findings'].append(r)
# fam
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f).split('-')[0]
    d=json.load(open(f))
    for k,key in (('concepts','C'),('multi','M'),('findings','F')):
        for i,x in enumerate(d.get(k,[])):
            c=C(x.get('concept'))
            if c:
                x=dict(x); x['_src']='fam/%s:%s%d'%(g,key,i); x['_kind']=k
                out[c]['fam'].append(x)
# ver missed dicts in close
for f in sorted(glob.glob('close/*.ver.json')):
    d=json.load(open(f))
    for i,m in enumerate(d.get('missed',[])):
        if isinstance(m,dict):
            c=C(m.get('concept'))
            if c: m=dict(m); m['_src']='%s:missed%d'%(f.replace('.ver.json',''),i); out[c]['missed'].append(m)
for f in sorted(glob.glob('conv/fresh-r*.json')):
    d=json.load(open(f))
    for i,m in enumerate(d.get('fresh',[])):
        if m.get('verdict','confirmed')=='refuted': continue
        c=C(m.get('concept'))
        if c: m=dict(m); m['_src']='%s:%d'%(f.replace('.json',''),i); out[c]['fresh'].append(m)
allc=sorted(set(canon.values()))
print(len(allc),'canon;',sum(1 for c in allc if c in out),'with data')
for c in allc:
    if c not in out: print('NODATA',c)
json.dump({c:out[c] for c in allc},open('final/g02w/raw.json','w'),indent=0)
json.dump(defs,open('final/g02w/defs.json','w'),indent=0)
cnt=collections.Counter()
for c in allc:
    for k,v in out[c].items(): cnt[k]+=len(v)
print(cnt)
# attach verdicts
vers={}
for f in sorted(glob.glob('ver/g*.json')):
    g=os.path.basename(f).split('-')[0]
    d=json.load(open(f))
    for i,v in enumerate(d['verdicts']):
        cl=v['claim']
        m=re.match(r'^(M|F)(\d+)\b',cl) or re.match(r'^(finding|multi)\s*[\[#]\s*(\d+)',cl)
        if m:
            k={'finding':'F','multi':'M'}.get(m.group(1),m.group(1))
            vers.setdefault('fam/%s:%s%s'%(g,k,m.group(2)),[]).append(dict(v,_src='ver/%s:%d'%(g,i)))
        m=re.match(r'^concept:?\s*(.*)$',cl)
        if m:
            c=C(m.group(1).split(':')[0])
            if c: out[c]['ver'].append(dict(v,_src='ver/%s:%d'%(g,i)))
nv=0
for c in allc:
    for x in out[c]['fam']:
        x['_ver']=vers.get(x['_src'],[]); nv+=len(x['_ver'])
print('verdicts attached',nv, sum(len(out[c]['ver']) for c in allc))
json.dump({c:out[c] for c in allc},open('final/g02w/raw.json','w'),indent=0)
