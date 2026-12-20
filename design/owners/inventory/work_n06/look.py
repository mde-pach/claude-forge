import json,glob,sys
want=set(sys.argv[1:])
for p in glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.findings.jsonl'):
  for l in open(p):
    try: o=json.loads(l)
    except: continue
    if o.get('concept') in want:
      print('['+o['concept']+']', o.get('file') or o.get('at'), o.get('line',''), o.get('name') or o.get('type') or o.get('fn') or '', o.get('kind',o.get('code','')), (o.get('note') or o.get('what') or o.get('summary') or '')[:200])
d=json.load(open('fam/g06-output.json'))
for c in d['concepts']:
  if c['concept'] in want: print('[FAM '+c['concept']+']', ' || '.join(i[:120] for i in c['implementations']))
