import json,sys
L=[json.loads(l) for l in open('../ledger-g07-session.jsonl')]
b=json.load(open('bundles.json'))
sel=sys.argv[1]
for r in L:
    k=r['concept']
    if sel=='todo' and not (r['status'] in('?','no-owner') or r['owner_should']=='?' or r['enforce']=='?' or r['owner_now']=='?'): continue
    if sel=='multi' and not (r['status'].startswith('multi') or b[k]['multi']): continue
    if sel not in('todo','multi','all') and sel!=k: continue
    v=b[k]
    print('##',k,'|',r['status'],'| now',r['owner_now'],'| should',r['owner_should'])
    print('   def:',r['definition'][:160])
    for i in r['implementations']:
        lab=[x for x in v['rows'] if x['at']==i['at']]
        print('   ',i['at'],i['kind'],(lab[0]['label'] if lab else ''),'|',(lab[0]['raw'][:50] if lab else ''))
    if v['spec']: print('   spec:',v['spec'][:8])
    for m,s in v['multi']:
        print('   MULTI',s,'ref' if m.get('_ref') else '', 'now:',m.get('owner_now','')[:100])
        for d in m.get('differences',[]): print('      diff:',str(d)[:300])
    for f in r['findings']: print('   F',f['code'],f['severity'],f['at'],'|',f['what'][:140], '| inp:',(f['input'] or '')[:60])
