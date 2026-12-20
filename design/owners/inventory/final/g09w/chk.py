import json,re,collections
L=[json.loads(l) for l in open('../ledger-g09-code-cli.jsonl')]
VOC=set('DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())
c=collections.Counter()
for r in L:
    st=r['status']
    dups=[f for f in r['findings'] if f['code']=='DUP']
    if st=='single' and dups: c['single+DUP']+=1; print('SINGLE+DUP',r['concept'],[ (f['at'],f['severity']) for f in dups])
    if st=='multi-differ' and not r['differences']: c['md-nodiff']+=1; print('MD-NODIFF',r['concept'])
    for d in r['differences']:
        if not d.get('answers'): print('DIFF-NOANS',r['concept'],d)
    for f in r['findings']:
        if f['code'] not in VOC: print('CODE',r['concept'],f['code'],f['at'])
        if f['severity'] not in ('defect','drift','smell'): print('SEV',r['concept'],f['code'],repr(f['severity']),f['at'])
        if f['severity']=='defect' and not f['input'].strip(): print('NOINPUT',r['concept'],f['code'],f['at'],f['what'][:80])
        if f['code']=='DUP' and not f['others']: print('DUPNOOTHERS',r['concept'],f['at'],f['what'][:100])
        for p in [f['at']]+f['others']:
            if '..' in p.split('/') or p.startswith('./') or p.startswith('/'): print('PATH',p)
    for i in r['implementations']:
        if i['kind'] not in ('owner','delegate','copy','local','glue','dead','test'): print('KIND',r['concept'],i)
print(c)
