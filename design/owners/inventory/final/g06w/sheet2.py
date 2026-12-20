import pickle,json,sys
recs=pickle.load(open('final/g06w/recs.pkl','rb'))
sel=[]
for c,r in sorted(recs.items()):
    files={a.split(':')[0] for a,v in r['impl'].items() if v['kind'] in ('owner','copy','local','dead')}
    if len(files)>=2: sel.append(c)
a,b=int(sys.argv[1]),int(sys.argv[2])
for i,c in enumerate(sel[a:b],a):
    r=recs[c]
    print(f"### [{i}] {c} -- {r['definition'][:120]}")
    for at,v in r['impl'].items():
        print(f"   {v['kind']:8} {at}  {' || '.join(v['label'])[:170]}")
    for s,m in r['M']:
        print(f"   M {s}: now={m.get('owner_now','')[:100]} | should={m.get('owner_should','')[:120]}")
        for d in m.get('differences',[]): print(f"     diff: {str(d)[:250]}")
    for k,f in r['finds'].items(): print(f"   F {f['code']} {f['severity']} {f['at']} :: {(f['what'] or '')[:140]}")
