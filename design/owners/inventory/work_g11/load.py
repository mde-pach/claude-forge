import json,glob,collections,re
def key(p):
    return p.split(':')[0] if p.startswith('packs/') else p
allrows=[]
for f in sorted(glob.glob('p1/*.jsonl')):
    if f.endswith('.findings.jsonl'): continue
    for i,l in enumerate(open(f)):
        try: r=json.loads(l)
        except: continue
        r['_f']=f; r['_i']=i; allrows.append(r)
pd=[r for r in allrows if r.get('family')=='pack-data']
pdfiles=set(r['file'] for r in pd)
pdlocs=set(r['file']+(':%s'%r['line'] if r.get('line') else '') for r in pd)
extra=[]
for r in allrows:
    if r.get('family')=='pack-data': continue
    sa=r.get('same_as') or []
    if any(key(s) in pdfiles or s in pdlocs for s in sa) or r.get('file','').startswith('packs/'):
        extra.append(r)
