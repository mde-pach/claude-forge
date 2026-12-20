import json,glob,collections
FAM={'spec','docs-ci'}
info=collections.defaultdict(lambda:{'at':set(),'desc':[]})
raw=json.load(open('final/_g12_raw.json'))
def add(r):
    c=r.get('concept')
    if not isinstance(c,str) or c.strip() not in raw: return
    c=c.strip(); i=info[c]
    a=r.get('at') or r.get('file') or r.get('owner_now')
    if a: i['at'].add(str(a)[:80])
    for k in ('note','what','summary','definition','text'):
        if r.get(k) and len(i['desc'])<2: i['desc'].append(str(r[k])[:220])
def rows(f):
    for l in open(f):
        try: yield json.loads(l)
        except: pass
for f in glob.glob('p1/*.jsonl')+glob.glob('close/*.jsonl'):
    for r in rows(f):
        if isinstance(r,dict) and r.get('family') in FAM: add(r)
d=json.load(open('fam/g12-spec-docs.json'))
for k in ('concepts','multi','findings'):
    for r in d[k]: add(r)
for f in glob.glob('ver/*.json')+glob.glob('close/*.ver.json')+glob.glob('conv/fresh-r*.json'):
    try: v=json.load(open(f))
    except: continue
    if isinstance(v,dict):
        for k in ('missed','fresh'):
            for m in v.get(k,[]):
                if isinstance(m,dict) and m.get('family') in FAM: add(m)
out={k:{'at':sorted(info[k]['at'])[:4],'desc':info[k]['desc']} for k in raw}
json.dump(out,open('work_g12n/info.json','w'),indent=0)
print(len(out), sum(1 for k in out if not out[k]['desc']))
items=collections.defaultdict(set); same=collections.defaultdict(set)
for f in glob.glob('p1/*.jsonl'):
    for r in rows(f):
        if isinstance(r,dict) and r.get('family') in FAM and r.get('item') and r.get('concept','').strip() in raw:
            items[r['concept'].strip()].add(r['item']); 
            for s in r.get('same_as') or []: same[r['concept'].strip()].add(s)
with open('work_g12n/list.txt','w') as fo:
    for k in sorted(raw,key=str.lower):
        fo.write(f"{k} || {','.join(sorted(items[k]))} || {';'.join(out[k]['at'][:2])[:90]} || {(out[k]['desc'] or [''])[0][:140]}\n")
json.dump({k:sorted(v) for k,v in items.items()},open('work_g12n/items.json','w'))
json.dump({k:sorted(v) for k,v in same.items()},open('work_g12n/same.json','w'))
