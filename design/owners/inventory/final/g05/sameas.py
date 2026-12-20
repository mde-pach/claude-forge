exec(open('gather.py').read().split("# p1 findings")[0])
import json
L={json.loads(l)['concept']:json.loads(l) for l in open('final/ledger-g05-servers.jsonl')}
bb=json.load(open('final/g05/bundles.json'))
out={}
for k,v in bb.items():
    ats=set(i['at'] for i in L[k]['implementations'])
    for r in v['rows']:
        if r['kind']!='copy': continue
        for s in r['same_as']:
            s=norm(s); s=re.sub(r'^(.*?:\d+).*$',r'\1',s)
            if s in ats: continue
            p=place(s)
            res='%s:%s'%(s.split(':')[0],p[0]) if p else None
            if res in ats: continue
            out.setdefault(k,[]).append((r['at'],s,res,(p[1] if p else None),(cn(p[1]) if p else None)))
for k,l in out.items():
    print('##',k)
    for x in l: print('   ',x)
