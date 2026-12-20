import json,sys,collections
b=json.load(open('bundles.json'))
L={json.loads(l)['concept']:json.loads(l) for l in open('../ledger-g09-code-cli.jsonl')}
sel=sys.argv[1]
for k in sorted(L):
    r=L[k]; v=b[k]
    files=sorted(set(i['at'].split(':')[0] for i in r['implementations'] if i['kind']!='test'))
    multi=bool(v['multi'])
    ism=(multi or len(files)>1 or r['status'] in('?','no-owner','multi-differ') or r['owner_now']=='?')
    if sel=='multi' and not ism: continue
    if sel=='single' and ism: continue
    print('##',k,'|',r['status'],'| on=',r['owner_now'].replace('crates/',''))
    print('  def:',r['definition'][:150])
    byf=collections.defaultdict(list)
    for i in r['implementations']: byf[i['at'].split(':')[0].replace('crates/','')].append(i['at'].split(':')[1]+i['kind'][:2])
    print('  impl:',' ; '.join('%s %s'%(f,','.join(x)) for f,x in byf.items())[:700])
    for m,s in v['multi']:
        print('  M',s,'REF' if m.get('_ref') else '','on:',m.get('owner_now','')[:100],'|| os:',m.get('owner_should','')[:120])
        for d in m.get('differences',[]): print('    diff:',str(d)[:260])
    for f in r['findings']: print('  F',f['code'],f['severity'],f['at'].replace('crates/',''),'|',f['what'][:130], '| IN:' if f['input'] else '', f['input'][:80])
