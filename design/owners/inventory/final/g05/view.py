import json,sys
b=json.load(open('bundles.json'))
def ats(v):
    s={}
    for r in v['rows']: s.setdefault(r['at'],[]).append('%s %s%s'%(r['kind'],r['label'],(' same_as='+','.join(r['same_as'])) if r['same_as'] else ''))
    for i,_ in v['impl']:
        p=i.split(None,1); s.setdefault(p[0],[]).append('F:'+(p[1] if len(p)>1 else ''))
    for m,_ in v['multi']:
        for i in m['implementations']:
            p=i.split(None,1); s.setdefault(p[0],[]).append('M:'+(p[1] if len(p)>1 else ''))
    return s
ks=sorted(b,key=lambda k:-len(ats(b[k])))
sel=sys.argv[1] if len(sys.argv)>1 else 'all'
for n,k in enumerate(ks):
    v=b[k]; a=ats(v)
    if sel=='multi' and len(a)<2: continue
    if sel=='single' and len(a)>=2: continue
    print('#%d ### %s  [%d impl, %d find]  raw=%s'%(n,k,len(a),len(v['findings']),'|'.join(x for x in v['raw'] if x!=k)[:300]))
    print('  def:',v['def'][:200], ' spec:',','.join(v['spec']))
    for at,l in sorted(a.items()): print('   ',at,' ;; '.join(sorted(set(l)))[:260])
    for m,sid in v['multi']:
        print('  MULTI',sid,'REFUTED' if m['_ref'] else '', 'now=',m.get('owner_now','')[:150],'| should=',m.get('owner_should','')[:150])
        for d in m.get('differences',[]): print('     diff:',str(d)[:400])
    for f in v['findings']:
        print('  F[%s] %s %s %s -> %s :: %s'%(f['_src'],f.get('code'),f.get('severity',''),f.get('at'),','.join(f.get('others') or [])[:150],(f.get('what') or '')[:260]))
    for sid,x in v['notes']: print('  N',sid,json.dumps(x)[:300])
