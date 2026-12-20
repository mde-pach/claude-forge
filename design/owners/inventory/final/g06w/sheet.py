import pickle,json,sys
recs=pickle.load(open('final/g06w/recs.pkl','rb'))
out=[]
for c in sorted(recs):
    r=recs[c]
    ans=[a for a,v in r['impl'].items() if v['kind'] not in ('test','glue','delegate')]
    if len(ans)<2: continue
    out.append(f"### {c}  -- {r['definition'][:150]}")
    for a,v in r['impl'].items():
        out.append(f"   {v['kind']:8} {a}  {' || '.join(v['label'])[:260]}")
    for s,m in r['M']:
        out.append(f"   M {s}: now={m.get('owner_now','')[:120]} should={m.get('owner_should','')[:150]}")
        for d in m.get('differences',[]): out.append(f"     diff: {str(d)[:300]}")
    for k,f in r['finds'].items(): out.append(f"   F {f['code']} {f['severity']} {f['at']} :: {(f['what'] or '')[:160]}")
    for n in r['notes']: out.append(f"   note {n}")
open('final/g06w/sheet.txt','w').write('\n'.join(out))
print(len([l for l in out if l.startswith('###')]))
