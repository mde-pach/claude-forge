import json,sys
r=json.load(open('raw.json')); d=json.load(open('defs.json'))
lo,hi=int(sys.argv[1]),int(sys.argv[2])
def loc(x):
    f=x.get('file') or x.get('item') or ''
    if x.get('line') and ':' not in f: f='%s:%s'%(f,x['line'])
    return f
for i,(c,v) in enumerate(r.items()):
    if not(lo<=i<hi): continue
    print('#### %d %s  ::  %s'%(i,c,d.get(c,'')))
    for x in v['rows']:
        print('  R %s [%s] (%s) %s%s | %s'%(loc(x),x.get('kind'),x['_src'],('same_as=%s '%x['same_as']) if x.get('same_as') else '', x['concept'][:50] if x['concept']!=c else '', (x.get('note') or '')[:220]))
    for x in v['fam']:
        vv=';'.join('%s:%s'%(y['verdict'],(y.get('why') or y.get('evidence') or '')[:200]) for y in x.get('_ver',[]))
        if x['_kind']=='multi':
            print('  M %s %s\n     now=%s\n     should=%s\n     impl=%s\n     diff=%s\n     V=%s'%(x['_src'],x['concept'] if x['concept']!=c else '',x.get('owner_now'),x.get('owner_should'),x.get('implementations'),str(x.get('differences'))[:600],vv[:500]))
        elif x['_kind']=='findings':
            print('  F %s %s %s %s at=%s others=%s\n     what=%s\n     ev=%s\n     input=%s\n     V=%s'%(x['_src'],x.get('code'),x.get('severity'),'BYLOC' if x.get('_byloc') else '',x.get('at'),x.get('others'),x.get('what','')[:400],str(x.get('evidence',''))[:200],str(x.get('input',''))[:200],vv[:300]))
        else:
            print('  C %s %s'%(x['_src'],x.get('implementations')))
    for x in v['findings']:
        print('  P %s %s %s at=%s others=%s\n     what=%s\n     ev=%s\n     input=%s'%(x['_src'],x.get('code'),x.get('severity'),x.get('at') or '%s:%s'%(x.get('file'),x.get('line')),x.get('others') or x.get('same_as'),(x.get('what') or x.get('summary') or '')[:400],str(x.get('evidence',''))[:200],str(x.get('input',''))[:200]))
    for k in ('fresh','missed','ver'):
        for x in v[k]: print('  %s %s %s'%(k.upper(),x['_src'],json.dumps(x)[:900]))
