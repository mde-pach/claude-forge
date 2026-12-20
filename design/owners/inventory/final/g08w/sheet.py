import json,sys
b=json.load(open('bundles.json'))
L={json.loads(l)['concept']:json.loads(l) for l in open('../ledger-g08-packs-apply.jsonl')}
sel=sys.argv[1] if len(sys.argv)>1 else 'all'
for k in sorted(L):
    r=L[k]; v=b[k]
    files=set(i['at'].split(':')[0] for i in r['implementations'] if i['kind']!='test')
    multi=bool(v['multi'])
    if sel=='multi' and not (multi or len(files)>1 or r['status'] in('?','no-owner') or r['owner_now']=='?'): continue
    if sel=='single' and (multi or len(files)>1 or r['status'] in('?','no-owner') or r['owner_now']=='?'): continue
    print('##',k,'|',r['status'],'| on=',r['owner_now'],'| os=',r['owner_should'])
    print('  def:',r['definition'][:200])
    print('  impl:',' '.join('%s[%s]'%(i['at'].replace('crates/',''),i['kind'][:3]) for i in r['implementations'])[:900])
    for m,s in v['multi']:
        print('  M',s,'ref' if m.get('_ref') else '','on:',m.get('owner_now','')[:150],'|| os:',m.get('owner_should','')[:150])
        for d in m.get('differences',[]): print('    diff:',str(d)[:300])
        print('    enf:',str(m.get('enforce',''))[:200])
    for f in r['findings']: print('  F',f['code'],f['severity'],f['at'].replace('crates/',''),'|',f['what'][:160])
