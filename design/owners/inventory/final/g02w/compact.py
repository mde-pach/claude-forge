import json,sys,re,os
r=json.load(open('raw.json')); d=json.load(open('defs.json'))
lo,hi=int(sys.argv[1]),int(sys.argv[2])
def loc(x):
    f=x.get('file') or x.get('item') or ''
    if x.get('line') and not re.search(r':\d+$',f): f='%s:%s'%(f,x['line'])
    return f
def nat(a):
    a=(a or '').strip()
    m=re.match(r'^([^\s:]+)(?::(\d+))?',a)
    return (os.path.normpath(m.group(1)) if m and '/' in m.group(1) else (m.group(1) if m else a), m.group(2) if m else None)
for i,(c,v) in enumerate(r.items()):
    if not(lo<=i<hi): continue
    print('#### %d %s :: %s'%(i,c,d.get(c,'')))
    seen=set()
    for x in v['rows']:
        k=(loc(x),x.get('kind'))
        if k in seen: continue
        seen.add(k)
        print('  R %s [%s] %s| %s'%(loc(x),x.get('kind'),('~%s '%','.join(x['same_as'])) if x.get('same_as') else '', (x.get('note') or '')[:160]))
    impls=set()
    for x in v['fam']:
        if x['_kind']=='concepts':
            for s in x.get('implementations') or []:
                if not any(s.split(' ')[0]==k[0] for k in seen): impls.add(s)
    for s in sorted(impls): print('  I',s[:160])
    for x in v['fam']:
        if x['_kind']=='multi':
            vv=';'.join('%s:%s'%(y['verdict'],(y.get('why') or y.get('evidence') or '')[:150]) for y in x.get('_ver',[]))
            print('  M %s now=%s | should=%s\n     impl=%s\n     diff=%s\n     V=%s'%(x['_src'],str(x.get('owner_now'))[:150],str(x.get('owner_should'))[:150],str(x.get('implementations'))[:500],str(x.get('differences'))[:500],vv[:300]))
    F={}
    allf=[(x,'fam') for x in v['fam'] if x['_kind']=='findings']+[(x,'p') for x in v['findings']]+[(x,'fresh') for x in v['fresh']]+[(x,'missed') for x in v['missed']]
    for x,t in allf:
        at=x.get('at') or ('%s:%s'%(x.get('file'),x.get('line')) if x.get('file') else '')
        code=x.get('code','DUP' if t=='fresh' else '?')
        k=(code,nat(at))
        vv=[y['verdict'] for y in x.get('_ver',[])]
        e=F.setdefault(k,{'x':x,'src':[],'v':[]}); e['src'].append(x['_src']); e['v']+=vv
        if len(str(x.get('what') or x.get('summary') or ''))>len(str(e['x'].get('what') or e['x'].get('summary') or '')): e['x']=x
    for (code,_),e in F.items():
        x=e['x']; at=x.get('at') or '%s:%s'%(x.get('file'),x.get('line'))
        print('  F %s %s at=%s oth=%s %s V=%s\n     what=%s\n     in=%s'%(code,x.get('severity'),at,x.get('others') or x.get('same_as') or x.get('implementations'),e['src'],e['v'],(x.get('what') or x.get('summary') or '')[:350],str(x.get('input',''))[:200]))
    for x in v['ver']: print('  VER',json.dumps(x)[:400])
