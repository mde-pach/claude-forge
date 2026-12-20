import json,glob,collections,re
raw=json.load(open('_g11_raw.json'))
ctx=collections.defaultdict(list); notes=collections.defaultdict(list)
for f in glob.glob('../p1/*.jsonl')+glob.glob('../close/*.rows.jsonl')+glob.glob('../close/*.findings.jsonl'):
  for l in open(f):
    try: r=json.loads(l)
    except: continue
    if isinstance(r,dict) and r.get('family')=='pack-data' and r.get('concept'):
      n=r['concept'].strip()
      x=r.get('file') or r.get('at') or ''
      ctx[n].append(x.split(':')[0])
      for k in ('note','what','summary'):
        if r.get(k): notes[n].append(r[k]); break
d=json.load(open('../fam/g11-pack-data.json'))
for c in d['multi']:
  ctx[c['concept']]+= [i.split(' ')[0].split(':')[0] for i in c['implementations']]
for c in d['findings']:
  ctx[c.get('concept','').strip()].append(c.get('at','').split(':')[0])
  notes[c.get('concept','').strip()].append(c.get('what',''))
out={n:{'files':sorted(set(ctx.get(n,[]))),'notes':notes.get(n,[])[:2]} for n in raw}
json.dump(out,open('_g11_ctx.json','w'),indent=0)
