import json,re
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
F=[json.loads(l) for l in open('c08-api.findings.jsonl')]
vis=[f for f in F if f['code'] in('VIS','DEAD')]
txt=' '.join(f['what'] for f in vis)
miss=[]
for it in items:
    if it['verdict'] in ('unused','unused-reexport','own-tests-only'):
        path=it['item'].split(' (')[0]; crate=path.split('::')[0]; rest='::'.join(path.split('::')[1:])
        cands=[f for f in vis if crate.replace('_','-') in f['concept'] or True]
        found=any(re.search(r'(^|[ :,])'+re.escape(rest)+r'([ ,.(]|$)',f['what']) and crate.replace('_','-') in f['concept'] for f in vis)
        if not found: miss.append((it['item'],it['verdict']))
print(len(miss))
for m in miss: print(m)
