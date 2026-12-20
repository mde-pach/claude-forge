import json,glob,collections,sys
sys.path.insert(0,'.')
exec(open('_g11_item.py').read().split('def looks_item')[0])  # item_of
rowitem=collections.defaultdict(set); rowsrc=collections.defaultdict(set)
for f in glob.glob('../p1/*.jsonl')+glob.glob('../close/*.rows.jsonl'):
  if f.endswith('.findings.jsonl'): continue
  for l in open(f):
    try: r=json.loads(l)
    except: continue
    if isinstance(r,dict) and r.get('family')=='pack-data' and r.get('concept'):
      n=r['concept'].strip(); fi=(r.get('file') or '').split(':')[0]
      it=item_of(fi)
      rowitem[n].add(it if it else ('other',fi)); rowsrc[n].add(f.split('/')[-1])
raw=json.load(open('_g11_raw.json'))
out={}
for n in raw:
  out[n]={'rowitems':sorted([list(x) for x in rowitem.get(n,[])]), 'src':sorted(raw[n]), 'rowfiles':sorted(rowsrc.get(n,[]))}
json.dump(out,open('_g11_rowitems.json','w'),indent=0)
c=collections.Counter()
for n,v in out.items():
  ri=v['rowitems']; c[(len(ri), ri[0][0] if ri else None)]+=1
print(c)
