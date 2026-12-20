import json,glob,sys
FAM={'packs-loading-model','apply-writing'}
q=[a.lower() for a in sys.argv[1:]]
def jl(f):
    for l in open(f):
        try: yield json.loads(l)
        except: pass
d=json.load(open('../fam/g08-packs-apply.json'))
for e in d['concepts']:
    if e['concept'].lower() in q: print('FAM',e['concept'],'::',' || '.join(e['implementations'])[:400])
for f in glob.glob('../p1/*.jsonl')+glob.glob('../close/*.jsonl'):
    for r in jl(f):
        if r.get('family') in FAM and (r.get('concept') or '').lower() in q:
            print('ROW',r.get('concept'),'::',r.get('at') or r.get('file'),r.get('name') or r.get('item') or '', (r.get('what') or r.get('summary') or r.get('decides') or r.get('note') or '')[:200])
